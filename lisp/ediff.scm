;;; ediff.scm --- comparing two buffers side by side -*- scheme -*-

;; Emacs の ediff.el のうち, 2 つのバッファの比較. 操作は下の "*Ediff Control Panel*" で行う.
;; 起動のときに読む (core/src/scheme/loadup.rs).

(define ediff--buffers '()
  "The names of the two buffers being compared.")

(define ediff--differences '()
  "A list of (FIRST1 COUNT1 FIRST2 COUNT2): the lines of each difference, counted from 1.")

(define ediff--current -1
  "The index of the selected difference.")

(define ediff--after 0
  "The index of the difference that follows the point of comparison while none is selected.")

(define (ediff--range first last kind)
  "Return (LINE COUNT) for the range FIRST to LAST of a diff line of KIND, on the side that has no lines."
  (let ((start (string->number first)))
    (if kind
        (list (+ start 1) 0)
        (list start (+ 1 (- (if last (string->number last) start) start))))))

(define (ediff--parse line)
  "Return the difference that the LINE of the output of diff stands for, or #f."
  (if (string-match "^\\([0-9]+\\)\\(,\\([0-9]+\\)\\)?\\([acd]\\)\\([0-9]+\\)\\(,\\([0-9]+\\)\\)?$" line)
      (let ((kind (match-string 4 line))
            (first1 (match-string 1 line)) (last1 (match-string 3 line))
            (first2 (match-string 5 line)) (last2 (match-string 7 line)))
        (append (ediff--range first1 last1 (equal? kind "a"))
                (ediff--range first2 last2 (equal? kind "d"))))
      #f))

(define (ediff--text name)
  "Return the contents of the buffer NAME."
  (with-current-buffer name (buffer-string)))

(define (ediff--compute)
  "Find the differences between the two buffers."
  (let ((temp (make-temp-file "ediff-")))
    (write-file-string temp (ediff--text (car ediff--buffers)))
    (let ((output (cadr (call-shell-command (string-append "diff " (shell-quote-argument temp) " -")
                                            (ediff--text (cadr ediff--buffers)) #f))))
      (delete-file temp)
      (set! ediff--differences
            (filter (lambda (d) d) (map ediff--parse (split-string output "\n")))))))

(define (ediff--goto name line)
  "Show the line LINE of the buffer NAME at point in its window."
  (let ((window (get-buffer-window name)))
    (when window
      (let ((control (selected-window)))
        (select-window window)
        (goto-char (point-min))
        (forward-line (- line 1))
        (recenter)
        (select-window control)))))

(define (ediff--select index)
  "Select the difference of INDEX and show it in both buffers."
  (if (or (< index 0) (>= index (length ediff--differences)))
      (message "No more differences")
      (let ((difference (list-ref ediff--differences index)))
        (set! ediff--current index)
        (ediff--goto (car ediff--buffers) (car difference))
        (ediff--goto (cadr ediff--buffers) (caddr difference))
        (message "Difference %s of %s" (+ index 1) (length ediff--differences)))))

(define-command (ediff-next-difference)
  "Show the next difference."
  (ediff--select (if (< ediff--current 0) ediff--after (+ ediff--current 1))))

(define-command (ediff-previous-difference)
  "Show the previous difference."
  (ediff--select (- (if (< ediff--current 0) ediff--after ediff--current) 1)))

(define (ediff--region-of line count)
  "Return (START END) of the COUNT lines from the line LINE of the current buffer."
  (save-excursion
    (goto-char (point-min))
    (forward-line (- line 1))
    (let ((start (point)))
      (forward-line count)
      (list start (point)))))

(define (ediff--copy from)
  "Copy the current difference from the buffer of index FROM to the other one."
  (when (< ediff--current 0) (error "No difference selected"))
  (let* ((difference (list-ref ediff--differences ediff--current))
         (a (list (car difference) (cadr difference)))
         (b (list (caddr difference) (list-ref difference 3)))
         (source (if (= from 0) a b))
         (target (if (= from 0) b a))
         (text (with-current-buffer (list-ref ediff--buffers from)
                 (let ((region (apply ediff--region-of source)))
                   (buffer-substring (car region) (cadr region))))))
    (with-current-buffer (list-ref ediff--buffers (- 1 from))
      (let ((region (apply ediff--region-of target)))
        (save-excursion
          (delete-region (car region) (cadr region))
          (goto-char (car region))
          (insert text))))
    (ediff--compute)
    ;; the copied difference is gone: none is selected until n or p
    (set! ediff--after ediff--current)
    (set! ediff--current -1)
    (message "Difference copied")))

(define-command (ediff-copy-A-to-B)
  "Copy the current difference of the first buffer to the second one."
  (ediff--copy 0))

(define-command (ediff-copy-B-to-A)
  "Copy the current difference of the second buffer to the first one."
  (ediff--copy 1))

(define-command (ediff-quit)
  "End the comparison and close the control panel."
  (delete-window (selected-window))
  (kill-buffer "*Ediff Control Panel*"))

(define-command (ediff-buffers . args)
  "Compare the buffers A and B side by side.  ARGS is optionally A and B."
  (let* ((a (if (pair? args) (car args) (read-string "Buffer A to compare: ")))
         (b (if (pair? args) (cadr args) (read-string "Buffer B to compare: "))))
    (unless (and (get-buffer a) (get-buffer b)) (error "No such buffer"))
    (set! ediff--buffers (list a b))
    (set! ediff--current -1)
    (set! ediff--after 0)
    (ediff--compute)
    (delete-other-windows)
    (split-window 'below)
    (window-resize (selected-window) (- (window-total-height (selected-window)) 4) #f)
    (split-window 'right)
    (switch-to-buffer a)
    (other-window 1)
    (switch-to-buffer b)
    (other-window 1)
    (switch-to-buffer "*Ediff Control Panel*")
    (erase-buffer)
    (insert "n: next  p: previous  a: copy A to B  b: copy B to A  q: quit\n")
    (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
              '(("n" ediff-next-difference) ("p" ediff-previous-difference)
                ("a" ediff-copy-A-to-B) ("b" ediff-copy-B-to-A) ("q" ediff-quit)))
    (message "%s differences" (length ediff--differences))))

(define-command (ediff-files . args)
  "Compare the files A and B side by side.  ARGS is optionally A and B."
  (let* ((a (if (pair? args) (car args) (read-file-name "File A to compare: ")))
         (b (if (pair? args) (cadr args) (read-file-name "File B to compare: "))))
    (ediff-buffers (find-file-noselect (expand-file-name a)) (find-file-noselect (expand-file-name b)))))

(define-command (ediff . args)
  "Compare two files side by side.  ARGS is optionally the files."
  (apply ediff-files args))

(define-command (ediff-revision)
  "Compare the current file with its last committed version."
  (let* ((file (or (buffer-file-name) (error "Buffer is not associated with a file")))
         (name (buffer-name))
         (old (string-append (file-name-nondirectory file) ".~HEAD~"))
         (text (vc--revision-text file "HEAD")))
    (get-buffer-create old)
    (with-current-buffer old
      ;; `C-x v ~' leaves the buffer read-only
      (set-buffer-read-only #f)
      (erase-buffer)
      (insert text))
    (ediff-buffers old name)))

(provide 'ediff)

;;; ediff.scm ends here

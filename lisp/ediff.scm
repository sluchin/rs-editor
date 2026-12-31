;;; ediff.scm --- comparing two buffers side by side -*- scheme -*-

;; Emacs の ediff.el のうち, 2 つか 3 つのバッファの比較と, 2 つのマージ. 操作は下の "*Ediff Control Panel*" で行う.
;; 3 つの比較と, 祖先のあるマージは, `diff3` を使う.
;; 起動のときに読む (core/src/scheme/loadup.rs).

(define ediff--buffers '()
  "The names of the buffers being compared: A, B and, if there is a third one, C (the merge buffer when merging).")

(define ediff--differences '()
  "The differences, each a list with the range (FIRST COUNT) of lines of each of `ediff--buffers'.")

(define ediff--current -1
  "The index of the selected difference.")

(define ediff--after 0
  "The index of the difference that follows the point of comparison while none is selected.")

(define ediff--merging #f
  "Non-#f while merging: the third buffer is made from the other two.")

(define ediff--names '("A" "B" "C")
  "The names of the buffers in the messages and the control panel.")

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
        (list (ediff--range first1 last1 (equal? kind "a"))
              (ediff--range first2 last2 (equal? kind "d"))))
      #f))

(define (ediff--parse3 output)
  "Return the differences in the OUTPUT of diff3, each as (WHICH RANGE1 RANGE2 RANGE3).
WHICH is the number of the file that differs from the other two, or \"\" when all differ."
  (let loop ((lines (split-string output "\n")) (which #f) (ranges '()) (found '()))
    (define (finish)
      (if which (cons (cons which (reverse ranges)) found) found))
    (cond ((null? lines) (reverse (finish)))
          ((string-match "^====\\([123]?\\)$" (car lines))
           (loop (cdr lines) (match-string 1 (car lines)) '() (finish)))
          ((string-match "^[123]:\\([0-9]+\\)\\(,\\([0-9]+\\)\\)?\\([ac]\\)$" (car lines))
           (let ((line (car lines)))
             (loop (cdr lines) which
                   (cons (ediff--range (match-string 1 line) (match-string 3 line)
                                       (equal? (match-string 4 line) "a"))
                         ranges)
                   found)))
          (else (loop (cdr lines) which ranges found)))))

(define (ediff--text name)
  "Return the contents of the buffer NAME."
  (with-current-buffer name (buffer-string)))

(define (ediff--run program names)
  "Return the output of PROGRAM (diff or diff3) on the contents of the buffers NAMES."
  (let ((files (map (lambda (name)
                      (let ((temp (make-temp-file "ediff-")))
                        (write-file-string temp (ediff--text name))
                        temp))
                    names)))
    (let ((output (cadr (call-shell-command
                         (string-append program " " (string-join (map shell-quote-argument files) " "))
                         #f #f))))
      (for-each delete-file files)
      output)))

(define (ediff--compute)
  "Find the differences between the buffers."
  (set! ediff--differences
        (if (= (length ediff--buffers) 2)
            (filter (lambda (d) d) (map ediff--parse (split-string (ediff--run "diff" ediff--buffers) "\n")))
            (map cdr (ediff--parse3 (ediff--run "diff3" ediff--buffers))))))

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

(define (ediff--paint)
  "Color the differences in the buffers, and the selected one more strongly."
  (let loop ((names ediff--buffers) (n 0))
    (unless (null? names)
      (with-current-buffer (car names)
        (let each ((rest ediff--differences) (i 0) (ranges '()))
          (if (null? rest)
              (set-range-faces (reverse ranges))
              (let* ((region (apply ediff--region-of (list-ref (car rest) n)))
                     (face (cond ((= i ediff--current) "ediff-current")
                                 ((= n 0) "diff-removed")
                                 (else "diff-added"))))
                (each (cdr rest) (+ i 1)
                      (cons (list (car region) (cadr region) face) ranges))))))
      (loop (cdr names) (+ n 1)))))

(define (ediff--unpaint)
  "Remove the colors of the differences from the buffers that are left."
  (for-each (lambda (name)
              (when (get-buffer name)
                (with-current-buffer name (set-range-faces '()))))
            ediff--buffers))

(define (ediff--begin buffers)
  "Make BUFFERS the ones being compared, without the colors of a comparison that was not ended."
  (ediff--unpaint)
  (set! ediff--buffers buffers))

(define (ediff--panel-killed)
  "Remove the colors when the control panel is killed.  For use on `kill-buffer-hook'."
  (when (equal? (buffer-name) "*Ediff Control Panel*")
    (ediff--unpaint)))

(add-hook 'kill-buffer-hook 'ediff--panel-killed)

(define (ediff--select index)
  "Select the difference of INDEX and show it in the buffers."
  (if (or (< index 0) (>= index (length ediff--differences)))
      (message "No more differences")
      (begin
        (set! ediff--current index)
        (for-each (lambda (name range) (ediff--goto name (car range)))
                  ediff--buffers (list-ref ediff--differences index))
        (ediff--paint)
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

(define (ediff--lines name range)
  "Return the text of the RANGE (FIRST COUNT) of lines of the buffer NAME."
  (with-current-buffer name
    (let ((region (apply ediff--region-of range)))
      (buffer-substring (car region) (cadr region)))))

(define (ediff--replace name range text)
  "Replace the RANGE (FIRST COUNT) of lines of the buffer NAME with TEXT."
  (with-current-buffer name
    (let ((region (apply ediff--region-of range)))
      (save-excursion
        (delete-region (car region) (cadr region))
        (goto-char (car region))
        (insert text)))))

(define (ediff--line-count text)
  "Return the number of lines of TEXT, each ended by a newline."
  (- (length (split-string text "\n")) 1))

(define (ediff--shift index text)
  "Note that the merge buffer now has TEXT at the difference of INDEX."
  (let* ((old (caddr (list-ref ediff--differences index)))
         (count (ediff--line-count text))
         (delta (- count (cadr old))))
    (set! ediff--differences
          (let loop ((rest ediff--differences) (i 0) (done '()))
            (if (null? rest)
                (reverse done)
                (let* ((a (car (car rest)))
                       (b (cadr (car rest)))
                       (c (caddr (car rest)))
                       (new (cond ((= i index) (list (car c) count))
                                  ((> i index) (list (+ (car c) delta) (cadr c)))
                                  (else c))))
                  (loop (cdr rest) (+ i 1) (cons (list a b new) done))))))))

(define (ediff--copy from to)
  "Copy the current difference from the buffer of index FROM to the one of index TO."
  (when (< ediff--current 0) (error "No difference selected"))
  (let* ((difference (list-ref ediff--differences ediff--current))
         (text (ediff--lines (list-ref ediff--buffers from) (list-ref difference from))))
    (ediff--replace (list-ref ediff--buffers to) (list-ref difference to) text)
    (if ediff--merging
        (begin
          (ediff--shift ediff--current text)
          (message "Difference %s copied to the merge buffer" (list-ref ediff--names from)))
        (begin
          (ediff--compute)
          ;; the copied difference is gone: none is selected until n or p
          (set! ediff--after ediff--current)
          (set! ediff--current -1)
          (message "Difference copied"))))
  (ediff--paint))

(define-command (ediff-copy-A-to-B)
  "Copy the current difference of the first buffer to the second one."
  (ediff--copy 0 1))

(define-command (ediff-copy-B-to-A)
  "Copy the current difference of the second buffer to the first one."
  (ediff--copy 1 0))

(define-command (ediff-copy-A-to-C)
  "Copy the current difference of the first buffer to the third one."
  (ediff--copy 0 2))

(define-command (ediff-copy-B-to-C)
  "Copy the current difference of the second buffer to the third one."
  (ediff--copy 1 2))

(define-command (ediff-copy-C-to-A)
  "Copy the current difference of the third buffer to the first one."
  (ediff--copy 2 0))

(define-command (ediff-copy-C-to-B)
  "Copy the current difference of the third buffer to the second one."
  (ediff--copy 2 1))

(define-command (ediff-quit)
  "End the comparison and close the control panel.  After merging, show the merge buffer."
  (when (y-or-n-p "Quit this Ediff session? ")
    (let ((merged (and ediff--merging (caddr ediff--buffers))))
      (delete-window (selected-window))
      (kill-buffer "*Ediff Control Panel*")
      (when merged
        (delete-other-windows)
        (switch-to-buffer merged)))))

(define (ediff--setup buffers merging help keys)
  "Show BUFFERS side by side over the control panel, with HELP in it and the KEYS bound.
MERGING is non-#f when the third buffer is the merge buffer."
  (ediff--begin buffers)
  (set! ediff--merging merging)
  (set! ediff--current -1)
  (set! ediff--after 0)
  (delete-other-windows)
  (split-window 'below)
  (window-resize (selected-window) (- (window-total-height (selected-window)) 4) #f)
  (for-each (lambda (name)
              (split-window 'right)
              (switch-to-buffer name)
              (other-window 1))
            (reverse (cdr (reverse buffers))))
  (switch-to-buffer (car (reverse buffers)))
  (balance-windows)
  (other-window 1)
  (switch-to-buffer "*Ediff Control Panel*")
  (erase-buffer)
  (insert help "\n")
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            (append '(("n" ediff-next-difference) ("p" ediff-previous-difference) ("q" ediff-quit))
                    keys))
  (ediff--paint)
  (message "%s differences" (length ediff--differences)))

(define (ediff--check names)
  "Signal an error unless all the buffers NAMES exist."
  (for-each (lambda (name) (unless (get-buffer name) (error "No such buffer"))) names))

(define (ediff--read-buffers args prompts)
  "Return ARGS, or read a buffer name for each of PROMPTS."
  (let ((names (if (pair? args) args (map read-string prompts))))
    (ediff--check names)
    names))

(define (ediff--read-files args prompts)
  "Return the buffers visiting the files ARGS, or those read for each of PROMPTS."
  (map (lambda (file) (find-file-noselect (expand-file-name file)))
       (if (pair? args) args (map read-file-name prompts))))

(define-command (ediff-buffers . args)
  "Compare the buffers A and B side by side.  ARGS is optionally A and B."
  (ediff--begin (ediff--read-buffers args '("Buffer A to compare: " "Buffer B to compare: ")))
  (ediff--compute)
  (ediff--setup ediff--buffers #f "n: next  p: previous  a: copy A to B  b: copy B to A  q: quit"
                '(("a" ediff-copy-A-to-B) ("b" ediff-copy-B-to-A))))

(define-command (ediff-buffers3 . args)
  "Compare the buffers A, B and C side by side.  ARGS is optionally A, B and C."
  (ediff--begin (ediff--read-buffers args '("Buffer A to compare: " "Buffer B to compare: "
                                            "Buffer C to compare: ")))
  (ediff--compute)
  (ediff--setup ediff--buffers #f
                "n: next  p: previous  ab ac ba bc ca cb: copy from one buffer to another  q: quit"
                '(("a b" ediff-copy-A-to-B) ("a c" ediff-copy-A-to-C) ("b a" ediff-copy-B-to-A)
                  ("b c" ediff-copy-B-to-C) ("c a" ediff-copy-C-to-A) ("c b" ediff-copy-C-to-B))))

(define-command (ediff-files . args)
  "Compare the files A and B side by side.  ARGS is optionally A and B."
  (apply ediff-buffers (ediff--read-files args '("File A to compare: " "File B to compare: "))))

(define-command (ediff-files3 . args)
  "Compare the files A, B and C side by side.  ARGS is optionally A, B and C."
  (apply ediff-buffers3 (ediff--read-files args '("File A to compare: " "File B to compare: "
                                                  "File C to compare: "))))

(define (ediff--combined a b)
  "Return the text of a conflict between the texts A and B."
  (string-append "<<<<<<< variant A\n" a ">>>>>>> variant B\n" b "======= end\n"))

(define (ediff--plan a b ancestor)
  "Return the differences between the buffers A and B, each as (RANGE-A RANGE-B TAKE).
TAKE is a, b or both: what goes into the merge buffer.  With the buffer ANCESTOR, a change made
on one side only is taken from that side."
  (if (not ancestor)
      (map (lambda (d) (list (car d) (cadr d) 'both))
           (filter (lambda (d) d) (map ediff--parse (split-string (ediff--run "diff" (list a b)) "\n"))))
      (map (lambda (d)
             (let ((which (car d)))
               (list (cadr d) (list-ref d 3)
                     (cond ((equal? which "3") 'b)
                           ((or (equal? which "1") (equal? which "2")) 'a)
                           (else 'both)))))
           (ediff--parse3 (ediff--run "diff3" (list a ancestor b))))))

(define (ediff--merge a b ancestor)
  "Merge the buffers A and B into *ediff-merge*, using the buffer ANCESTOR if it is not #f."
  (let ((merge "*ediff-merge*"))
    (get-buffer-create merge)
    (with-current-buffer merge
      (set-buffer-read-only #f)
      (erase-buffer))
    (let loop ((plan (ediff--plan a b ancestor)) (line-a 1) (line-c 1) (differences '()))
      (if (null? plan)
          (begin
            (let ((rest (with-current-buffer a
                          (buffer-substring (car (ediff--region-of line-a 0)) (point-max)))))
              (with-current-buffer merge (goto-char (point-max)) (insert rest)))
            (set! ediff--differences (reverse differences)))
          (let* ((difference (car plan))
                 (range-a (car difference))
                 (range-b (cadr difference))
                 (take (caddr difference))
                 (same (ediff--lines a (list line-a (- (car range-a) line-a))))
                 (text (cond ((eq? take 'a) (ediff--lines a range-a))
                             ((eq? take 'b) (ediff--lines b range-b))
                             (else (ediff--combined (ediff--lines a range-a) (ediff--lines b range-b)))))
                 (start (+ line-c (ediff--line-count same)))
                 (count (ediff--line-count text)))
            (with-current-buffer merge (goto-char (point-max)) (insert same text))
            (loop (cdr plan) (+ (car range-a) (cadr range-a)) (+ start count)
                  (cons (list range-a range-b (list start count)) differences)))))
    (with-current-buffer merge (goto-char (point-min)))
    (ediff--setup (list a b merge) #t
                  "n: next  p: previous  a: take A  b: take B  q: quit and show the merge buffer"
                  '(("a" ediff-copy-A-to-C) ("b" ediff-copy-B-to-C)))))

(define-command (ediff-merge-buffers . args)
  "Merge the buffers A and B into a new buffer.  Each difference holds both texts until one is taken.
ARGS is optionally A and B."
  (let ((names (ediff--read-buffers args '("Buffer A to merge: " "Buffer B to merge: "))))
    (ediff--merge (car names) (cadr names) #f)))

(define-command (ediff-merge-buffers-with-ancestor . args)
  "Merge the buffers A and B, which both come from ANCESTOR, into a new buffer.
A change made on one side only is taken from that side.  ARGS is optionally A, B and ANCESTOR."
  (let ((names (ediff--read-buffers args '("Buffer A to merge: " "Buffer B to merge: " "Ancestor buffer: "))))
    (ediff--merge (car names) (cadr names) (caddr names))))

(define-command (ediff-merge-files . args)
  "Merge the files A and B, as `ediff-merge-buffers' does.  ARGS is optionally A and B."
  (apply ediff-merge-buffers (ediff--read-files args '("File A to merge: " "File B to merge: "))))

(define-command (ediff-merge-files-with-ancestor . args)
  "Merge the files A and B with their ANCESTOR, as `ediff-merge-buffers-with-ancestor' does.
ARGS is optionally A, B and ANCESTOR."
  (apply ediff-merge-buffers-with-ancestor
         (ediff--read-files args '("File A to merge: " "File B to merge: " "Ancestor file: "))))

(define-command (ediff-merge . args)
  "Merge two files.  ARGS is optionally the files."
  (apply ediff-merge-files args))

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

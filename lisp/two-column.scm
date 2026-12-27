;;; two-column.scm --- editing two columns side by side -*- scheme -*-

;; Emacs の two-column.el に当たるもの (C-x 6). 起動のときに読む (core/src/scheme/loadup.rs).

(define 2C-window-width 40
  "The width of the first column.")

(define 2C-separator ""
  "A string inserted between the two columns when merging.  `2C-split' sets it.")

(define 2C--pairs '()
  "A list of (BUFFER OTHER) for the associated buffers.")

(define (2C--newlines count)
  "Return a string of COUNT newlines."
  (if (> count 0) (string-append "\n" (2C--newlines (- count 1))) ""))

(define (2C--other-of name)
  "Return the buffer associated with the buffer NAME, or #f."
  (let ((pair (assoc name 2C--pairs)))
    (if (and pair (get-buffer (cadr pair))) (cadr pair) #f)))

(define (2C--other)
  "Return the buffer associated with the current one, or signal an error."
  (or (2C--other-of (buffer-name)) (error "You must first set two-column minor mode")))

(define (2C--forget name)
  "Remove the associations of the buffer NAME."
  (set! 2C--pairs
        (filter (lambda (pair) (not (or (equal? (car pair) name) (equal? (cadr pair) name))))
                2C--pairs)))

(define (2C--associate one other)
  "Associate the buffers ONE and OTHER."
  (2C--forget one)
  (2C--forget other)
  (set! 2C--pairs (cons (list one other) (cons (list other one) 2C--pairs))))

(define-command (2C-two-columns . args)
  "Split the selected window side by side to edit two columns.
The first time, a new buffer is associated with the current one.
ARGS is optionally the buffer to associate."
  (let* ((name (buffer-name))
         (other (cond ((pair? args) (car args))
                      ((2C--other-of name) (2C--other-of name))
                      (else (string-append "2C/" name)))))
    (get-buffer-create other)
    (2C--associate name other)
    (split-window 'right)
    (window-resize (selected-window) (- 2C-window-width (window-total-width (selected-window))) #t)
    (other-window 1)
    (switch-to-buffer other)
    (other-window -1)
    #f))

(define-command (2C-associate-buffer . args)
  "Associate another buffer with the current one and show the two columns.
ARGS is optionally the buffer."
  (2C-two-columns (if (pair? args) (car args) (read-string "Associate buffer: "))))

(define-command (2C-associated-buffer)
  "Switch to the associated buffer at the same line."
  (let ((other (2C--other))
        (line (line-number-at-pos)))
    (switch-to-buffer other)
    (goto-char (point-min))
    (forward-line (- line 1))
    #f))

(define-command (2C-dissociate)
  "Turn off two-column editing.  The associated buffer is killed if it is empty."
  (let ((name (buffer-name))
        (other (2C--other)))
    (2C--forget name)
    (when (with-current-buffer other
            (and (not (buffer-modified-p other)) (= (point-min) (point-max))))
      (kill-buffer other))
    #f))

(define (2C--preceding count)
  "Return the COUNT characters before point, or #f if there are not so many on the line."
  (and (>= (- (point) (line-beginning-position)) count)
       (buffer-substring (- (point) count) (point))))

(define-command (2C-split . args)
  "Split a two-column text at point into two buffers.
Only the lines that have the same ARG characters before the column of point are split.
ARGS is optionally ARG (default 1)."
  (let* ((arg (simple--arg args))
         (column (current-column))
         (chars (or (2C--preceding arg) (error "Not enough characters before point")))
         (width (save-excursion
                  (let ((end (point)))
                    (backward-char arg)
                    (skip-chars-forward " \t" end)
                    (set! 2C-separator (buffer-substring (point) end))
                    (current-column))))
         (skipped (- (line-number-at-pos) 1)))
    (set! 2C-window-width width)
    (2C-two-columns)
    (let ((other (2C--other))
          (moved '()))
      (save-excursion
        (let loop ((empty skipped))
          (let ((split (and (= (current-column) column) (equal? (2C--preceding arg) chars))))
            (when split
              (backward-char arg)
              (skip-chars-backward " \t" (line-beginning-position))
              (delete-region (point) (+ (point) (- column (current-column))))
              (set! moved (cons (string-append (2C--newlines empty)
                                               (buffer-substring (point) (line-end-position))
                                               "\n")
                                moved))
              (delete-region (point) (line-end-position)))
            (when (zero? (forward-line 1))
              (unless (eobp)
                (move-to-column column)
                (loop (if split 0 (+ empty 1))))))))
      (with-current-buffer other
        (erase-buffer)
        (for-each insert (reverse moved)))
      #f)))

(define-command (2C-merge)
  "Merge the associated buffer into the current one, at the column `2C-window-width'."
  (let* ((other (2C--other))
         (lines (split-string (with-current-buffer other (buffer-string)) "\n")))
    (save-excursion
      (goto-char (point-min))
      (let loop ((lines lines))
        (when (pair? lines)
          (unless (equal? (car lines) "")
            (end-of-line)
            (indent-to 2C-window-width)
            (insert 2C-separator (car lines)))
          (when (pair? (cdr lines))
            (unless (zero? (forward-line 1))
              (end-of-line)
              (insert "\n"))
            (loop (cdr lines))))))
    #f))

(define-command (2C-newline . args)
  "Insert newlines in both columns at the same line.
ARGS is optionally the number of newlines."
  (let ((count (simple--arg args))
        (other (2C--other))
        (line (line-number-at-pos)))
    (insert (2C--newlines count))
    (with-current-buffer other
      (save-excursion
        (goto-char (point-min))
        (when (and (zero? (forward-line (- line 1))) (not (eobp)))
          (end-of-line)
          (insert (2C--newlines count)))))
    #f))

(global-set-key "C-x 6 2" '2C-two-columns)
(global-set-key "C-x 6 b" '2C-associate-buffer)
(global-set-key "C-x 6 s" '2C-split)
(global-set-key "C-x 6 o" '2C-associated-buffer)
(global-set-key "C-x 6 d" '2C-dissociate)
(global-set-key "C-x 6 1" '2C-merge)
(global-set-key "C-x 6 RET" '2C-newline)

(provide 'two-column)

;;; two-column.scm ends here

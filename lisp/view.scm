;;; view.scm --- peruse a file or a buffer without changing it -*- scheme -*-

;; Emacs の view.el に当たるもの. view-mode は, バッファを読み込み専用にして, SPC で送り, DEL で戻し, q で抜ける.

(define view--keys
  '(("SPC" scroll-up-command) ("S-SPC" scroll-down-command) ("DEL" scroll-down-command)
    ("C-v" scroll-up-command) ("RET" view-scroll-line-forward) ("y" view-scroll-line-backward)
    ("<" beginning-of-buffer) (">" end-of-buffer) ("g" view-goto-line) ("%" view-goto-percent)
    ("C-j" view-scroll-line-forward) ("s" isearch-forward) ("r" isearch-backward) ("m" point-to-register) ("'" jump-to-register)
    ("h" describe-mode) ("H" describe-mode) ("?" describe-mode) ("=" what-line)
    ("." set-mark-command) ("@" view-back-to-mark) ("x" exchange-point-and-mark)
    ("d" view-scroll-half-page-forward) ("u" view-scroll-half-page-backward)
    ("o" view-scroll-to-buffer-end) ("c" view-leave) ("C" view-kill-and-leave) ("E" view-exit-and-edit)
    ("0" digit-argument) ("1" digit-argument) ("2" digit-argument) ("3" digit-argument) ("4" digit-argument)
    ("5" digit-argument) ("6" digit-argument) ("7" digit-argument) ("8" digit-argument) ("9" digit-argument)
    ("-" negative-argument)
    ("/" view-search-regexp-forward) ("\\" view-search-regexp-backward)
    ("n" view-search-last-regexp-forward) ("p" view-search-last-regexp-backward)
    ("q" view-quit) ("e" view-exit) ("C-c C-c" view-exit)))

(define view--state '()
  "List of (BUFFER-NAME RETURN-BUFFER KILL-ON-QUIT WAS-READ-ONLY KEYS) of the buffers in View mode.
RETURN-BUFFER is the name of the buffer to go back to when the view ends, or #f.
KEYS are the local bindings that View mode hides, as (KEY COMMAND).")

(define view--regexp #f)

(define (view--entry) (assoc (buffer-name) view--state))

(define (view--forget)
  (let ((name (buffer-name)))
    (set! view--state (filter (lambda (e) (not (equal? (car e) name))) view--state))))

(define (view--on return kill)
  "Turn View mode on.  RETURN and KILL say what the end of the view does (see `view--state')."
  ;; viewing again keeps what the first time saved
  (let* ((old (view--entry))
         (read-only (if old (list-ref old 3) (buffer-read-only)))
         (keys (if old
                   (list-ref old 4)
                   (map (lambda (binding) (list (car binding) (local-key-binding (car binding)))) view--keys)))
         (kill (or kill (and old (caddr old)))))
    (view--forget)
    (set! view--state (cons (list (buffer-name) return kill read-only keys) view--state)))
  (set-buffer-read-only #t)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) view--keys))

(define (view--off)
  "Turn View mode off, and put back the local keys and the read-only state."
  (let ((entry (view--entry)))
    (when entry
      (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) (list-ref entry 4))
      (set-buffer-read-only (list-ref entry 3)))
    (view--forget)))

(define-command (view-mode . args)
  "Toggle View mode, a minor mode for viewing text but not editing it.
SPC and DEL scroll, RET and y move by lines, < and > go to the ends, g goes to a line,
/ and \\ search, n and p repeat the search, q quits and e exits (keeping the buffer).
ARGS is optionally the argument that turns the mode on or off."
  (let* ((on (if (null? args) (not (view--entry)) (and (car args) #t))))
    (if on
        (unless (view--entry) (view--on #f #f))
        (when (view--entry) (view--off)))
    on))

(define-command (view-buffer . args)
  "Switch to BUFFER, enter View mode, and go back to this buffer when the view ends.
ARGS is optionally the buffer name."
  (let ((return (buffer-name))
        (name (window--default-buffer-name args "View buffer")))
    (switch-to-buffer name)
    (view--on return #f)
    #f))

(define-command (view-file . args)
  "View FILE in View mode, and go back to the current buffer when the view ends.
The buffer is killed at the end if the file was not being visited before.
ARGS is optionally the file name."
  (let* ((file (if (null? args) (read-file-name "View file: ") (car args)))
         (return (buffer-name))
         (existing (and (find-buffer-visiting file) #t)))
    (find-file file)
    (view--on return (not existing))
    #f))

(define-command (what-line)
  "Print the line number of point."
  (message "Line %d" (line-number-at-pos))
  #f)

(define-command (view-goto-line . args)
  "Go to the line of the numeric argument (the first line without one).
ARGS is optionally the line number."
  (goto-line (if (pair? args) (car args) (prefix-numeric-value (current-prefix-arg))))
  #f)

(define-command (view-goto-percent . args)
  "Go to the percent of the buffer given by the numeric argument (the end without one).
ARGS is optionally the number."
  (let* ((percent (cond ((pair? args) (car args)) ((current-prefix-arg) (prefix-numeric-value (current-prefix-arg))) (else 100)))
         (size (- (point-max) (point-min))))
    (goto-char (+ (point-min) (if (> size 80000) (* (quotient size 100) percent) (quotient (* size percent) 100))))
    (goto-char (line-beginning-position)))
  #f)

(define-command (view-back-to-mark)
  "Return to the mark and pop it, like Emacs's `View-back-to-mark'."
  (when (mark) (goto-char (mark)))
  #f)

(define-command (view-scroll-line-forward . args)
  "Scroll forward by one line, or by the number of lines of the numeric argument.
ARGS is optionally the number."
  (scroll-up (if (pair? args) (car args) (prefix-numeric-value (current-prefix-arg))))
  #f)

(define-command (view-scroll-line-backward . args)
  "Scroll backward by one line, or by the number of lines of the numeric argument.
ARGS is optionally the number."
  (scroll-down (if (pair? args) (car args) (prefix-numeric-value (current-prefix-arg))))
  #f)

(define-command (view-scroll-half-page-forward)
  "Scroll forward by half a window."
  (scroll-up (max 1 (quotient (window-body-height) 2)))
  #f)

(define-command (view-scroll-half-page-backward)
  "Scroll backward by half a window."
  (scroll-down (max 1 (quotient (window-body-height) 2)))
  #f)

(define-command (view-scroll-to-buffer-end)
  "Go to the last line of the buffer."
  (goto-char (point-max))
  (forward-line -1)
  #f)

(define-command (view-leave)
  "Quit View mode and stay in the buffer."
  (view-quit)
  #f)

(define-command (view-kill-and-leave)
  "Quit View mode and kill the buffer."
  (let ((name (buffer-name)))
    (view-exit)
    (kill-buffer name))
  #f)

(define-command (view-exit-and-edit)
  "Exit View mode and make the buffer editable."
  (view-exit)
  (set-buffer-read-only #f)
  #f)

(define-command (view-exit)
  "Exit View mode, but stay in the current buffer."
  (if (view--entry) (view--off))
  #f)

(define-command (view-quit)
  "Quit View mode: kill the buffer if it was made for the view, and go back to the buffer that was current before."
  (let ((entry (view--entry)))
    (if (not entry)
        (quit-window)
        (let ((name (car entry)) (return (cadr entry)) (kill (caddr entry)))
          (view--off)
          (if (and return (get-buffer return))
              (switch-to-buffer return)
              (quit-window))
          (if (and kill (get-buffer name)) (kill-buffer name)))))
  #f)

(define (view--search regexp forward)
  "Search for REGEXP from point; when there is no match, leave point where it is and say so.
FORWARD is true to search forward."
  (set! view--regexp regexp)
  (let ((saved (point)))
    (when (and forward (not (eobp))) (forward-char 1))
    (if (if forward (re-search-forward regexp #f #t) (re-search-backward regexp #f #t))
        (goto-char (match-beginning 0))
        (begin
          (goto-char saved)
          (message "Can’t find occurrence %d of %s" 1 regexp)))))

(define-command (view-search-regexp-forward . args)
  "Search forward for the REGEXP that is read.
ARGS is optionally the regexp."
  (view--search (if (pair? args) (car args) (read-string "Search forward (regexp): ")) #t)
  #f)

(define-command (view-search-regexp-backward . args)
  "Search backward for the REGEXP that is read.
ARGS is optionally the regexp."
  (view--search (if (pair? args) (car args) (read-string "Search backward (regexp): ")) #f)
  #f)

(define-command (view-search-last-regexp-forward)
  "Search forward for the last regexp."
  (unless view--regexp (error "No previous View-mode search"))
  (view--search view--regexp #t)
  #f)

(define-command (view-search-last-regexp-backward)
  "Search backward for the last regexp."
  (unless view--regexp (error "No previous View-mode search"))
  (view--search view--regexp #f)
  #f)

(provide 'view)

;;; view.scm ends here

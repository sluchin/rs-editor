;;; view.scm --- peruse a file or a buffer without changing it -*- scheme -*-

;; Emacs の view.el に当たるもの. view-mode は, バッファを読み込み専用にして, SPC で送り, DEL で戻し, q で抜ける.
;; Emacs と違い, 検索の `s` `r`, ブックマークの `m` `'`, `h` (ヘルプ) などは無い.

(define view--keys
  '(("SPC" scroll-up-command) ("S-SPC" scroll-down-command) ("DEL" scroll-down-command)
    ("C-v" scroll-up-command) ("RET" next-line) ("y" previous-line)
    ("<" beginning-of-buffer) (">" end-of-buffer) ("g" goto-line)
    ("/" view-search-regexp-forward) ("\\" view-search-regexp-backward)
    ("n" view-search-last-regexp-forward) ("p" view-search-last-regexp-backward)
    ("q" view-quit) ("e" view-exit) ("C-c C-c" view-exit)))

(define view--state '()
  "List of (BUFFER-NAME RETURN-BUFFER KILL-ON-QUIT WAS-READ-ONLY) of the buffers in View mode.
RETURN-BUFFER is the name of the buffer to go back to when the view ends, or #f.")

(define view--regexp #f)

(define (view--entry) (assoc (buffer-name) view--state))

(define (view--forget)
  (let ((name (buffer-name)))
    (set! view--state (filter (lambda (e) (not (equal? (car e) name))) view--state))))

(define (view--on return kill)
  (set! view--state (cons (list (buffer-name) return kill (buffer-read-only)) (filter (lambda (e) (not (equal? (car e) (buffer-name)))) view--state)))
  (set-buffer-read-only #t)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) view--keys))

(define (view--off)
  (for-each (lambda (binding) (local-set-key (car binding) #f)) view--keys)
  (let ((entry (view--entry)))
    (when entry (set-buffer-read-only (list-ref entry 3)))
    (view--forget)))

(define-command (view-mode . args)
  "Toggle View mode, a minor mode for viewing text but not editing it.
SPC and DEL scroll, RET and y move by lines, < and > go to the ends, g goes to a line,
/ and \\ search, n and p repeat the search, q quits and e exits (keeping the buffer)."
  (let* ((on (if (null? args) (not (view--entry)) (and (car args) #t))))
    (if on
        (unless (view--entry) (view--on #f #f))
        (when (view--entry) (view--off)))
    on))

(define-command (view-buffer . args)
  "Switch to BUFFER, enter View mode, and go back to this buffer when the view ends."
  (let ((return (buffer-name))
        (name (window--default-buffer-name args "View buffer")))
    (switch-to-buffer name)
    (view--on return #f)
    #f))

(define-command (view-file . args)
  "View FILE in View mode, and go back to the current buffer when the view ends.
The buffer is killed at the end if the file was not being visited before."
  (let* ((file (if (null? args) (read-file-name "View file: ") (car args)))
         (return (buffer-name))
         (existing (and (find-buffer-visiting file) #t)))
    (find-file file)
    (view--on return (not existing))
    #f))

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
  "Search for REGEXP from point; when there is no match, leave point where it is and say so."
  (set! view--regexp regexp)
  (let ((saved (point)))
    (when (and forward (not (eobp))) (forward-char 1))
    (if (if forward (re-search-forward regexp #f #t) (re-search-backward regexp #f #t))
        (goto-char (match-beginning 0))
        (begin
          (goto-char saved)
          (message "Can’t find occurrence %d of %s" 1 regexp)))))

(define-command (view-search-regexp-forward . args)
  "Search forward for the REGEXP that is read."
  (view--search (if (pair? args) (car args) (read-string "Search forward (regexp): ")) #t)
  #f)

(define-command (view-search-regexp-backward . args)
  "Search backward for the REGEXP that is read."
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

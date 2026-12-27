;;; lookup.scm --- find the file, the function, the manual page and the symbol at point -*- scheme -*-

;; Emacs の ffap.el, which-func.el, man.el, info-look.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).

;;; ffap

(define ffap--characters "-a-zA-Z0-9_./~+@#%=:$?&"
  "The characters of a file name or a URL at point, as `skip-chars-forward' takes them.")

(define (ffap--string-at-point)
  "Return the file name or URL around point, without the punctuation after it."
  (let* ((start (save-excursion (skip-chars-backward ffap--characters) (point)))
         (end (save-excursion (skip-chars-forward ffap--characters) (point))))
    (let loop ((text (buffer-substring start end)))
      (if (string-match-p "[.:?&]\\'" text)
          (loop (substring text 0 (- (string-length text) 1)))
          text))))

(define (ffap--parse text)
  "Return (FILE LINE) of TEXT like \"main.c:12:3\"; LINE is #f without one."
  (if (string-match "^\\(.*?\\):\\([0-9]+\\)\\(:[0-9]+\\)?$" text)
      (let ((file (match-string 1 text))
            (line (match-string 2 text)))
        (list file (string->number line)))
      (list text #f)))

(define (ffap--url-p text)
  "Return #t if TEXT is a URL."
  (and (string-match-p "^\\(https?\\|ftp\\)://\\|^mailto:" text) #t))

(define (ffap--read prompt args)
  "Return the first of ARGS, or read with PROMPT a name that starts as the one at point."
  (if (pair? args)
      (car args)
      (let* ((text (ffap--string-at-point))
             (name (if (ffap--url-p text) text (car (ffap--parse text)))))
        (cond ((equal? name "") (read-file-name prompt))
              ((ffap--url-p name) (read-file-name prompt name))
              (else (read-file-name prompt (expand-file-name name)))))))

(define-command (find-file-at-point . args)
  "Open the file or the URL at point, after asking with it as the default.
ARGS is optionally the name."
  (let ((name (ffap--read "Find file or URL: " args)))
    (if (ffap--url-p name)
        (browse-url name)
        (find-file name))))

(define-command (find-file-at-point-goto-line)
  "Open the file named at point and go to the line written after it, like \"main.c:12\"."
  (let* ((parsed (ffap--parse (ffap--string-at-point)))
         (file (car parsed)))
    (unless (file-exists? (expand-file-name file)) (user-error "No such file: %s" file))
    (find-file file)
    (when (cadr parsed)
      (goto-char (point-min))
      (forward-line (- (cadr parsed) 1)))))

(define-command (dired-at-point . args)
  "Open Dired on the directory at point, or on the directory of the file at point.
ARGS is optionally the name."
  (let ((name (expand-file-name (ffap--read "Dired: " args))))
    (dired (if (file-directory? name) name (or (file-name-directory name) ".")))))

;;; which-function-mode

(define which-function-mode--on #f
  "True while `which-function-mode' is on.")

(define which-function-limit 3000
  "The number of lines before point in which `which-function-mode' looks for the definition.")

(define (which-function)
  "Return the name of the definition that point is in, or #f."
  (let ((expression (imenu--expression)))
    (and expression
         (save-excursion
           (let loop ((count 0))
             (let ((line (buffer-substring (line-beginning-position) (line-end-position))))
               (cond ((string-match (car expression) line) (match-string (cadr expression) line))
                     ((and (< count which-function-limit) (= (forward-line -1) 0)) (loop (+ count 1)))
                     (else #f))))))))

(define which-function--place #f
  "The buffer and the line that `which-function--update' looked at last.")

(define (which-function--update)
  "Show the current function in the mode line.
The definition is looked for again only when point moves to another line, or is on a definition."
  (let ((place (list (buffer-name) (line-beginning-position)))
        (expression (imenu--expression)))
    (unless (and (equal? place which-function--place)
                 (not (and expression
                           (string-match-p (car expression)
                                           (buffer-substring (line-beginning-position) (line-end-position))))))
      (set! which-function--place place)
      (let ((name (which-function)))
        (set-mode-line-info (if name (string-append "[" name "]") ""))))))

(define-command (which-function-mode . args)
  "Toggle Which Function mode: show the name of the current definition in the mode line.
With a positive argument, turn it on; with zero or a negative one, turn it off.
ARGS is optionally the argument that turns the mode on or off."
  (let* ((mode (simple--mode-arg args))
         (on (if (eq? mode 'toggle) (not which-function-mode--on) (= mode 1))))
    (set! which-function-mode--on on)
    (set! which-function--place #f)
    (if on
        (begin (add-hook 'post-command-hook 'which-function--update) (which-function--update))
        (begin (remove-hook 'post-command-hook 'which-function--update)
               (for-each (lambda (buffer) (with-current-buffer buffer (set-mode-line-info "")))
                         (buffer-list))))
    on))

;;; man

(define manual-program "man"
  "The program that `man' runs.")

(define (man--show name command directory)
  "Run the shell COMMAND in DIRECTORY and show its output in the buffer *Man NAME*."
  (let ((result (call-shell-command command #f directory)))
    (unless (= (car result) 0) (error "%s" (string-trim (cadr result))))
    (dired-aux--show-output (string-append "*Man " name "*") (cadr result))))

(define (man--arguments topic)
  "Return the arguments of `man' for TOPIC, like \"printf(3)\" or \"3 printf\"."
  (if (string-match "^\\(.*\\)(\\([^)]+\\))$" topic)
      (let ((name (match-string 1 topic))
            (section (match-string 2 topic)))
        (list section name))
      (split-string topic " ")))

(define (lookup--word args prompt)
  "Return the first of ARGS, or read with PROMPT, the symbol at point by default."
  (if (pair? args)
      (car args)
      (let* ((start (save-excursion (skip-syntax-backward "w_") (point)))
             (end (save-excursion (skip-syntax-forward "w_") (point)))
             (word (buffer-substring start end))
             (answer (read-string (if (equal? word "")
                                      (string-append prompt ": ")
                                      (format "%s (default %s): " prompt word)))))
        (if (equal? answer "") word answer))))

(define-command (man . args)
  "Show the manual page of TOPIC.
ARGS is optionally the topic."
  (let ((topic (lookup--word args "Manual entry")))
    (when (equal? topic "") (user-error "No man args given"))
    (man--show topic
               (string-append "MANWIDTH=80 MANPAGER=cat " manual-program " "
                              (string-join (map shell-quote-argument (man--arguments topic)) " ") " 2>&1")
               #f)))

(define-command (woman . args)
  "Show the manual page of TOPIC, like `man'.
ARGS is optionally the topic."
  (apply man args))

;;; Info

(define info-lookup-manuals
  '(("c-mode" "libc") ("c++-mode" "libc") ("scheme-mode" "guile") ("awk-mode" "gawk") ("makefile-mode" "make"))
  "List of (MODE-NAME MANUAL) for `info-lookup-symbol'; the other modes use the Emacs Lisp manual.")

(define-command (info-lookup-symbol . args)
  "Go to the description of SYMBOL in the manual of the language of the buffer.
ARGS is optionally the symbol."
  (let ((name (lookup--word args "Describe symbol"))
        (entry (assoc (symbol->string (major-mode-name)) info-lookup-manuals)))
    (info--goto-index-entry name (if entry (cadr entry) "elisp"))))

(define info-program "info"
  "The program that `info-apropos' runs.")

(define-command (info-apropos . args)
  "List the index entries of all the manuals that match STRING.
ARGS is optionally the string."
  (let* ((string (lookup--word args "Index apropos"))
         (result (call-shell-command (string-append info-program " --apropos=" (shell-quote-argument string)
                                                    " 2>&1")
                                     #f #f)))
    (unless (= (car result) 0) (error "%s" (string-trim (cadr result))))
    (dired-aux--show-output "*info apropos*" (cadr result))))

(define common-lisp-hyperspec-url "http://l1sp.org/cl/"
  "The address that `hyperspec-lookup' puts the name of the symbol after.")

(define-command (hyperspec-lookup . args)
  "Show the page of SYMBOL of the Common Lisp HyperSpec in the web browser.
ARGS is optionally the symbol."
  (browse-url (string-append common-lisp-hyperspec-url (lookup--word args "Look up symbol in HyperSpec"))))

(provide 'lookup)

;;; lookup.scm ends here

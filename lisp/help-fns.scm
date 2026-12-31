;;; help-fns.scm --- describe functions and variables -*- scheme -*-

;; Emacs の help-fns.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; docstring は, help-language の言語の翻訳 (po/*.po) があれば翻訳を出す.

(define (help-language-from-locale locale)
  "Return the language of LOCALE, such as \"ja\" for \"ja_JP.UTF-8\".
Return \"en\" if LOCALE is #f, empty, \"C\" or \"POSIX\"."
  (let ((language (if (string? locale)
                      (car (split-string (car (split-string locale ".")) "_"))
                      "")))
    (if (member language '("" "C" "POSIX")) "en" language)))

(define (help-locale-from-environment)
  "Return the locale of the environment, as POSIX decides it: the first non-empty of LC_ALL, LC_MESSAGES and LANG.
Return #f if none is set."
  (let loop ((names '("LC_ALL" "LC_MESSAGES" "LANG")))
    (if (null? names)
        #f
        (let ((value (getenv (car names))))
          (if (and (string? value) (not (equal? value "")))
              value
              (loop (cdr names)))))))

(define help-language (help-language-from-locale (help-locale-from-environment))
  "Language of the docstrings shown in *Help*, such as \"ja\".
If there is no translation in this language, or it is \"en\", show the original docstring.
The default is taken from the environment variable LANG.")

(define message-language "en"
  "Language of the messages (`message', `error' and `user-error') shown in the echo area, such as \"ja\".
If there is no translation in this language, or it is \"en\", show the original message.
The default is \"en\"; to get the translated messages, set it in the init file, for example to the value of `help-language'.")

(define (help-file-name-nondirectory file)
  "Return FILE without its directory."
  (let loop ((parts (split-string file "/")))
    (if (null? (cdr parts)) (car parts) (loop (cdr parts)))))

(define (help-function-names)
  "Return the names of all functions and commands, sorted.
They are the functions defined in Lisp or Rust, and the commands written in TypeScript."
  (let ((names (editor-command-names)))
    (mapatoms (lambda (symbol)
                (when (fboundp symbol)
                  (set! names (cons (symbol->string symbol) names)))))
    (sort (help-unique names) string<?)))

(define (help-unique items)
  "Return ITEMS without duplicates, keeping the first ones."
  (let loop ((items items) (seen '()))
    (cond ((null? items) (reverse seen))
          ((member (car items) seen) (loop (cdr items) seen))
          (else (loop (cdr items) (cons (car items) seen))))))

(define (help-lisp-function-p function)
  "Return true if FUNCTION is defined in Lisp."
  (and (fboundp function) (list? (help-function-arglist function))))

(define (help-arglist-string function)
  "Return the argument list of the Lisp function FUNCTION as a string.
For example, \"(find-file &rest ARGS)\"."
  (format "(%s)"
          (string-join
           (cons (symbol->string function)
                 (map (lambda (arg)
                        (let ((name (symbol->string arg)))
                          (if (equal? name "&rest") name (string-upcase name))))
                      (help-function-arglist function)))
           " ")))

(define (help-function-kind function)
  "Return the first line of the help of FUNCTION.
Such a line is \"find-file is an interactive Lisp function in `files.scm'.\""
  (let ((lisp (help-lisp-function-p function))
        (command (or (commandp function)
                     (member (symbol->string function) (editor-command-names))))
        (file (symbol-file function)))
    (format "%s is %s%s."
            function
            (cond ((and lisp command) "an interactive Lisp function")
                  (lisp "a Lisp function")
                  (command "an interactive built-in command")
                  ((fboundp function) "a built-in function")
                  (else "not defined as a function"))
            (if file (format " in `%s'" (help-file-name-nondirectory file)) ""))))

(define (help-function-text function)
  "Return the text of the help of FUNCTION (a symbol)."
  (let ((keys (where-is-internal function))
        (doc (and (fboundp function)
                  ;; 英語の元の文 (help--raw) でも, キーの書き方は置き換える
                  (let ((text (documentation function help--raw)))
                    (if help--raw (substitute-command-keys text) text)))))
    (string-append
     (help-function-kind function)
     "\n\n"
     (if (null? keys) "" (format "It is bound to %s.\n\n" (string-join keys ", ")))
     (if (help-lisp-function-p function)
         (string-append (help-arglist-string function) "\n\n")
         "")
     (or doc "Not documented.")
     "\n")))

(define help--raw #f
  "True while *Help* shows the documentation as it is written (English), not translated.")

(define help--source #f
  "A function of no arguments that makes the text now shown in *Help* again, or #f.")

(define help--history '()
  "The texts shown in *Help* before the current one, the latest first.")

(define help--forward '()
  "The texts that `help-go-back' went back from, the nearest first.")

(define help--current #f
  "The text now shown in *Help*, or #f.")

(define help--link-regexp "`([^' \t\n]+)'"
  "Regexp (Rust syntax) that matches a name quoted as `NAME' in a help text; group 1 is the name.")

(define help--link-search-regexp "`\\([^' \t\n]+\\)'"
  "Like `help--link-regexp', in the syntax of `re-search-forward'.")

(define (help--link-p name)
  "Return true if the text NAME names a function or a variable that has help."
  (let ((symbol (string->symbol name)))
    (or (fboundp symbol) (boundp symbol))))

(define (help--link-names text)
  "Return the distinct names in TEXT that are quoted as `NAME' and have help, in order."
  (let loop ((from 0) (names '()))
    (let ((m (regexp-match-positions help--link-regexp text from)))
      (if (not m)
          (reverse names)
          (let ((name (substring text (car (cadr m)) (cadr (cadr m)))))
            (loop (cadr (car m))
                  (if (and (help--link-p name) (not (member name names)))
                      (cons name names)
                      names)))))))

(define (help--regexp-quote name)
  "Return NAME as a regexp (Rust syntax) that matches only NAME."
  (let loop ((i 0) (quoted ""))
    (if (>= i (string-length name))
        quoted
        (let ((c (substring name i (+ i 1))))
          (loop (+ i 1)
                (string-append quoted
                               (if (member c '("\\" "." "+" "*" "?" "(" ")" "|" "[" "]" "{" "}" "^" "$"))
                                   (string-append "\\" c)
                                   c)))))))

(define (help--highlight-links text)
  "Draw the links of TEXT (the names that have help) in the face `help-link'."
  (unhighlight-regexp #t)
  (let ((names (help--link-names text)))
    (unless (null? names)
      (highlight-regexp
       (string-append "`(" (string-join (map help--regexp-quote names) "|") ")'")
       "help-link" 1 #t))))

(define (help--put text)
  "Put TEXT in the *Help* buffer, and bind the keys of the buffer."
  (let ((buffer (buffer-name)))
    (switch-to-buffer "*Help*")
    (set-buffer-read-only #f)
    (delete-region (point-min) (point-max))
    (insert text)
    (goto-char (point-min))
    (set-buffer-modified-p #f)
    (set-buffer-read-only #t)
    (help--highlight-links text)
    (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
              '(("q" quit-window) ("l" help-go-back) ("r" help-go-forward)
                ("RET" help-follow) ("TAB" help-next-link) ("S-TAB" help-previous-link)
                ("n" help-next-link) ("p" help-previous-link)
                ("e" help-toggle-original) ("SPC" scroll-up-command) ("DEL" scroll-down-command)
                ("<" beginning-of-buffer) (">" end-of-buffer)))
    (switch-to-buffer buffer)
    ;; *Help* のウィンドウでリンクをたどったときは, そのウィンドウのまま
    (unless (equal? buffer "*Help*") (display-buffer "*Help*" 1))))

(define (help-show text . source)
  "Show TEXT in the *Help* buffer, in another window.
The text before it is remembered, so that `help-go-back' can show it again.
SOURCE, if given, is a function of no arguments that makes TEXT again; `help-toggle-original' uses it."
  (set! help--raw #f)
  (set! help--source (and (pair? source) (car source)))
  (when (and help--current (not (equal? help--current text)))
    (set! help--history (cons help--current help--history)))
  (set! help--forward '())
  (set! help--current text)
  (help--put text))

(define (help-show-source source)
  "Show the text that the function SOURCE makes in *Help*, translated; `help-toggle-original' can show the original."
  (set! help--raw #f)
  (help-show (source) source))

(define-command (help-toggle-original . args)
  "Show the documentation in *Help* as it is written (English), or translated again.
ARGS is ignored."
  (unless help--source
    (error "No original text for this help"))
  (set! help--raw (not help--raw))
  (set! help--current (help--source))
  (help--put help--current)
  (message (if help--raw "Showing the original text" "Showing the translated text"))
  #f)

(define-command (help-go-back . args)
  "Go back to the previous help text in the *Help* buffer.
ARGS is ignored."
  (set! help--source #f)
  (when (null? help--history)
    (error "No previous help"))
  (set! help--forward (cons help--current help--forward))
  (set! help--current (car help--history))
  (set! help--history (cdr help--history))
  (help--put help--current)
  #f)

(define-command (help-go-forward . args)
  "Go forward to the help text that `help-go-back' went back from.
ARGS is ignored."
  (set! help--source #f)
  (when (null? help--forward)
    (error "No next help"))
  (set! help--history (cons help--current help--history))
  (set! help--current (car help--forward))
  (set! help--forward (cdr help--forward))
  (help--put help--current)
  #f)

(define (help--name-at-point)
  "Return the name at point: the `NAME' quoted on the line, or else the symbol under point, or #f."
  (let* ((pos (point))
         (start (line-beginning-position))
         (end (line-end-position))
         (line (buffer-substring start end))
         (column (- pos start)))
    (let loop ((from 0))
      (let ((m (regexp-match-positions help--link-regexp line from)))
        (cond ((not m) (help--symbol-at line column))
              ((and (<= (car (car m)) column) (< column (cadr (car m))))
               (let ((g (cadr m))) (substring line (car g) (cadr g))))
              (else (loop (cadr (car m)))))))))

(define (help--symbol-at line column)
  "Return the run of symbol characters of LINE that covers COLUMN, or #f."
  (let* ((symbol-char? (lambda (c) (not (member c '(" " "\t" "(" ")" "\"" "'" "`" "," ";" ".")))))
         (n (string-length line)))
    (if (or (>= column n) (not (symbol-char? (substring line column (+ column 1)))))
        #f
        (let* ((b (let back ((i column))
                    (if (and (> i 0) (symbol-char? (substring line (- i 1) i))) (back (- i 1)) i)))
               (e (let fwd ((i column))
                    (if (and (< i n) (symbol-char? (substring line i (+ i 1)))) (fwd (+ i 1)) i))))
          (substring line b e)))))

(define-command (help-follow . args)
  "Show the help of the function or variable named at point in the *Help* buffer.
ARGS is ignored."
  (let ((name (help--name-at-point)))
    (cond ((not name) (error "No symbol here"))
          ((fboundp (string->symbol name)) (describe-function (string->symbol name)))
          ((boundp (string->symbol name)) (describe-variable (string->symbol name)))
          (else (error "No help for %s" name)))
    #f))

(define-command (help-next-link . args)
  "Move point to the next link (a quoted name that has help) in the *Help* buffer.
ARGS is ignored."
  (let ((start (point)))
    (let loop ()
      (if (re-search-forward help--link-search-regexp #f #t)
          (if (help--link-p (match-string 1))
              (goto-char (match-beginning 1))
              (loop))
          (begin (goto-char start) (error "No more links"))))
    #f))

(define-command (help-previous-link . args)
  "Move point to the previous link in the *Help* buffer.
ARGS is ignored."
  (let ((start (point)))
    (let loop ()
      (if (re-search-backward help--link-search-regexp #f #t)
          (if (help--link-p (match-string 1))
              (goto-char (match-beginning 1))
              (loop))
          (begin (goto-char start) (error "No more links"))))
    #f))

(define-command (describe-function . args)
  "Display the full documentation of FUNCTION (a symbol).
Interactively, read FUNCTION in the minibuffer with completion.
ARGS is optionally the function name."
  (let ((function (if (null? args)
                      (help--read-symbol "Describe function" (help-function-names) fboundp)
                      (car args))))
    (help-show-source (lambda () (help-function-text function)))))

(global-set-key "C-h f" 'describe-function)

(provide 'help-fns)

;;; help-fns.scm ends here

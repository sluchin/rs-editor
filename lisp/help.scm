;;; help.scm --- help commands -*- scheme -*-

;; Emacs の help.el と help-fns.el の残りに当たるもの (`describe-key`, `describe-variable`, `where-is` など).
;; `describe-function` は help-fns.scm. キーの割り当て (`key-binding`, `all-key-bindings`) と最近のキー (`recent-keys`) は,
;; 画面 (Tauri とターミナルのアプリ) が受け持つ (`recent-keys` は, Tauri では最近押したキー 300 個).

(define (help--variable-names)
  "Return the names of all variables, sorted."
  (let ((names '()))
    (mapatoms (lambda (symbol)
                (if (and (boundp symbol) (not (fboundp symbol)))
                    (set! names (cons (symbol->string symbol) names)))))
    (sort names string<?)))

(define (help--command-names)
  "Return the names of all commands, sorted."
  (filter (lambda (name) (commandp (string->symbol name))) (help-function-names)))

(define help--symbol-delimiters '(" " "\t" "\n" "(" ")" "[" "]" "\"" "'" "`" "," ";")
  "The characters (as strings) that end a symbol.")

(define (help--symbol-at-point)
  "Return the symbol at or next to point, or #f."
  (let* ((text (buffer-string))
         (size (string-length text))
         (symbol-char? (lambda (i)
                         (and (>= i 0) (< i size)
                              (not (member (substring text i (+ i 1)) help--symbol-delimiters)))))
         (at (- (point) 1)))
    (if (and (not (symbol-char? at)) (symbol-char? (- at 1)))
        (set! at (- at 1)))
    (if (not (symbol-char? at))
        #f
        (let loop ((start at))
          (if (symbol-char? (- start 1))
              (loop (- start 1))
              (let scan ((end at))
                (if (symbol-char? (+ end 1))
                    (scan (+ end 1))
                    (string->symbol (substring text start (+ end 1))))))))))

(define (help--read-symbol prompt names valid?)
  "Read a symbol with PROMPT (without the colon), completing in NAMES.
The default is the symbol at point, if (VALID? symbol) is true for it.
Like Emacs, the prompt shows the default: \"Describe function (default car): \"."
  (let* ((at (help--symbol-at-point))
         (default (and at (valid? at) (symbol->string at))))
    (string->symbol
     (completing-read (if default (format "%s (default %s): " prompt default) (format "%s: " prompt))
                      names #f #t #f #f default))))

(define (help--command-p symbol)
  "Return true if SYMBOL names a command, in Lisp or built in."
  (or (commandp symbol) (member (symbol->string symbol) (editor-command-names))))

(define (help-variable-text variable)
  "Return the text of the help of VARIABLE (a symbol)."
  (let ((file (symbol-file variable))
        (doc (documentation-property variable 'variable-documentation help--raw)))
    (string-append
     (format "%s is a variable%s.\n\n" variable
             (if file (format " defined in `%s'" (help-file-name-nondirectory file)) ""))
     (format "Its value is %S.\n\n" (symbol-value variable))
     (or doc "Not documented.")
     "\n")))

(define-command (describe-variable . args)
  "Display the full documentation of VARIABLE (a symbol).
Interactively, read VARIABLE in the minibuffer with completion.
ARGS is optionally the variable name."
  (let ((variable (if (null? args)
                      (help--read-symbol "Describe variable" (help--variable-names) boundp)
                      (car args))))
    (if (not (boundp variable))
        (error "%s is void as a variable" variable))
    (help-show-source (lambda () (help-variable-text variable)))
    #f))

(define (help--first-line text)
  "Return the first line of TEXT, or \"Not documented.\" if TEXT is #f."
  (if text (car (split-string text "\n")) "Not documented."))

(define (help--apropos-text title names)
  "Return the text of an apropos result with TITLE, listing NAMES (symbols)."
  (string-append
   title "\n\n"
   (if (null? names)
       "No matches.\n"
       (apply string-append
              (map (lambda (name)
                     (let ((keys (where-is-internal name)))
                       (format "%s%s\n  %s\n" name
                               (if (null? keys) "" (format " (%s)" (string-join keys ", ")))
                               (help--first-line (and (fboundp name) (documentation name))))))
                   names)))))

(define (help--read-pattern prompt args)
  "Return the pattern given in ARGS, or read one with PROMPT."
  (if (null? args) (read-string prompt) (car args)))

(define-command (apropos-command . args)
  "Show the commands whose names contain PATTERN, with their keys and the first line of the documentation.
Interactively, read PATTERN in the minibuffer.
ARGS is optionally the pattern."
  (let* ((pattern (help--read-pattern "Apropos command: " args))
         (names (filter (lambda (name) (string-search pattern name))
                        (help--command-names))))
    (help-show (help--apropos-text (format "Commands matching \"%s\":" pattern)
                                   (map string->symbol names)))
    #f))

(define-command (apropos-documentation . args)
  "Show the functions and commands whose documentation contains PATTERN.
Interactively, read PATTERN in the minibuffer.
ARGS is optionally the pattern."
  (let* ((pattern (help--read-pattern "Apropos documentation: " args))
         (names (filter (lambda (name)
                          (let ((doc (and (fboundp (string->symbol name))
                                          (documentation (string->symbol name)))))
                            (and doc (string-search pattern doc))))
                        (help-function-names))))
    (help-show (help--apropos-text (format "Documentation matching \"%s\":" pattern)
                                   (map string->symbol names)))
    #f))

(define-command (describe-mode . args)
  "Display the documentation of the major mode of the current buffer.
ARGS is ignored."
  (let* ((mode major-mode)
         (doc (and (fboundp mode) (documentation mode))))
    (help-show (string-append (format "Major mode: %s\n\n" mode)
                              (or doc "Not documented.")
                              "\n"))
    #f))

(define-command (describe-command . args)
  "Display the full documentation of COMMAND (a symbol).
Interactively, read COMMAND in the minibuffer with completion.
ARGS is optionally the command."
  (let ((command (if (null? args)
                     (help--read-symbol "Describe command" (help--command-names) help--command-p)
                     (car args))))
    (help-show-source (lambda () (help-function-text command)))
    #f))

(define-command (describe-symbol . args)
  "Display the full documentation of SYMBOL.
Show the function and the variable of that name, if there are any.
Interactively, read SYMBOL in the minibuffer with completion.
ARGS is optionally the symbol."
  (let* ((symbol (if (null? args)
                     (help--read-symbol "Describe symbol"
                                        (sort (help-unique (append (help-function-names)
                                                                   (help--variable-names)))
                                              string<?)
                                        (lambda (symbol) (or (fboundp symbol) (boundp symbol))))
                     (car args)))
         (function (fboundp symbol))
         (variable (and (boundp symbol) (not function))))
    (cond ((and (not function) (not variable))
           (error "I don't know anything about %s" symbol))
          (else
           (let ((text (lambda ()
                         (string-append (if function (help-function-text symbol) "")
                                        (if (and function variable) "\n" "")
                                        (if variable (help-variable-text symbol) "")))))
             (help-show-source text))))
    #f))

(define (help--key-name key)
  "Return the name of KEY, as `read-key' returned it, in the notation of key bindings."
  (cond ((equal? key " ") "SPC")
        ((equal? key "Enter") "RET")
        ((equal? key "Backspace") "DEL")
        ((equal? key "Delete") "<delete>")
        ((equal? key "Escape") "ESC")
        (else key)))

(define (help--read-key-sequence prompt)
  "Read keys with PROMPT until they make a complete key sequence; return it as a string such as \"C-x C-f\"."
  (let loop ((keys '()))
    (let* ((keys (append keys (list (help--key-name (read-key
                                                     (if (null? keys)
                                                         prompt
                                                         (format "%s %s" prompt (string-join keys ""))))))))
           (joined (string-join keys " "))
           (binding (key-binding joined)))
      ;; `C-c` は, 割り当てが無くても接頭キー (Emacs の `mode-specific-map`)
      (if (or (eq? binding #t) (and (equal? joined "C-c") (not (string? binding))))
          (loop keys)
          joined))))

(define (help--key-command keys)
  "Return the name of the command KEYS (a string such as \"C-x C-f\") runs, or #f."
  (let ((binding (key-binding keys)))
    (and (string? binding) binding)))

(define-command (describe-key . args)
  "Display documentation of the function invoked by KEY.
Interactively, read the key sequence after the prompt.
ARGS is optionally the key sequence."
  (let* ((keys (if (null? args) (help--read-key-sequence "Describe key: ") (car args)))
         (command (help--key-command keys)))
    (if command
        (help-show (string-append (format "%s runs the command %s (found in global-map)\n\n" keys command)
                                  (help-function-text (string->symbol command))))
        (help-show (format "%s is undefined\n" keys)))
    #f))

(define-command (describe-key-briefly . args)
  "Print the name of the function KEY invokes.  KEY is a string such as \"C-x C-f\".
Interactively, read the key sequence after the prompt.
ARGS is optionally the key sequence."
  (let* ((keys (if (null? args) (help--read-key-sequence "Describe key briefly: ") (car args)))
         (command (help--key-command keys)))
    (if command
        (message "%s runs the command %s (found in global-map)" keys command)
        (message "%s is undefined" keys))
    #f))

(define-command (where-is . args)
  "Print message listing the key sequences that invoke the command DEFINITION.
Interactively, read the command name in the minibuffer with completion.
ARGS is optionally the command."
  (let* ((command (if (null? args)
                      (help--read-symbol "Where is command" (help--command-names) help--command-p)
                      (car args)))
         (keys (where-is-internal command)))
    (if (null? keys)
        (message "%s is not on any key" command)
        (message "%s is on %s" command (string-join keys ", ")))
    #f))

(define-command (describe-bindings . args)
  "Display a buffer showing a list of all defined keys, and their definitions.
ARGS is ignored."
  (help-show
   (string-append
    "Global Bindings:\n\n"
    (format "%-24s%s\n" "Key" "Binding")
    (format "%-24s%s\n" "---" "-------")
    (apply string-append
           (map (lambda (binding) (format "%-24s%s\n" (car binding) (cadr binding)))
                (sort (all-key-bindings)
                      (lambda (a b) (string<? (car a) (car b))))))))
  #f)

(define-command (view-lossage . args)
  "Display the last 300 input keystrokes.
ARGS is ignored."
  (help-show (string-append "Recent input:\n\n"
                            (help--wrap (string-join (recent-keys) " ") 70)
                            "\n"))
  #f)

(define (help--wrap text width)
  "Return TEXT with its lines broken between words so that none is longer than WIDTH."
  (let loop ((words (split-string text " ")) (line "") (out ""))
    (cond ((null? words) (string-append out line))
          ((and (> (string-length line) 0)
                (> (+ (string-length line) 1 (string-length (car words))) width))
           (loop words "" (string-append out line "\n")))
          (else (loop (cdr words)
                      (if (equal? line "") (car words) (string-append line " " (car words)))
                      out)))))

(define-command (view-echo-area-messages . args)
  "View the log of recent echo-area messages: the `*Messages*' buffer.
The buffer is shown in another window.  A screen that does not write the messages
into the buffer by itself gets the log of `message' here.
ARGS is ignored."
  (let ((log (message-log)))
    (with-current-buffer (get-buffer-create "*Messages*")
      (when (= (point-min) (point-max))
        (set-buffer-read-only #f)
        (insert (apply string-append (map (lambda (line) (string-append line "\n")) log)))
        (goto-char (point-max))
        (set-buffer-modified-p #f)
        (set-buffer-read-only #t))))
  (display-buffer "*Messages*")
  #f)

(define help--for-help-text
  "You have typed C-h, the help character.  Type a Help option:
(Type q to exit the Help command.)

b           Display all key bindings.
c KEYS      Display the command name run by the given key sequence.
e           Show the *Messages* buffer.
f           Display documentation of the given function.
i           Read the manuals with Info.
k KEYS      Display the full documentation for the key sequence.
l           Show last 300 input keystrokes (lossage).
o           Display the documentation of the given symbol.
r           Display the Emacs manual in Info mode.
s           Display contents of current syntax table, plus explanations.
v           Display the given variable's documentation and value.
w COMMAND   Display which keystrokes invoke the given command.
x COMMAND   Display the given command's documentation.
q           Quit this help.
C-a         Information about rseditor.
C-q         Toggle the short help of the common help commands.
")

(define (help--for-help-read windows)
  "Read a Help option and run it.  `q' quits and restores the window configuration WINDOWS."
  (let loop ()
    (let ((key (help--key-name (read-key "Type a Help option (q to quit): " #t))))
      (cond ((member key '("q" "C-g" "c-g")) (set-window-configuration windows))
            ((member key '("SPC" "C-v")) (scroll-other-window) (loop))
            ((member key '("DEL" "M-v")) (scroll-other-window '-) (loop))
            (else
             (let ((command (key-binding (string-append "C-h " key))))
               (set-window-configuration windows)
               (if (string? command)
                   (call-interactively (string->symbol command))
                   (message "C-h %s is undefined" key))))))))

(define-command (help-for-help . args)
  "You have typed \\[help-for-help], the help character.  Type a Help option.
The options are listed in the *Help* buffer.  Called from a key, read one:
`q' quits, SPC and DEL scroll, and the other keys run the help command on C-h.
ARGS is ignored."
  (let ((windows (current-window-configuration)))
    (help-show help--for-help-text)
    (when simple--interactive
      (help--for-help-read windows)))
  #f)

(define-command (about-rseditor . args)
  "Show the name, the version, the license and the repository of rseditor.
ARGS is ignored."
  (help-show
   (format "rseditor %s\n\nAn Emacs-like editor with an embedded Scheme interpreter.\n\nLicense: GPL-3.0-or-later\nRepository: https://github.com/sluchin/rs-editor\n"
           rseditor-version))
  #f)

(define-command (help-quit . args)
  "Just exit from the help command's prompt.
ARGS is ignored."
  #f)

(define-command (help-quick-toggle . args)
  "Toggle the display of the short help of the common help commands.
ARGS is ignored."
  (if (get-buffer "*Quick Help*")
      (begin (delete-windows-on "*Quick Help*") (kill-buffer "*Quick Help*"))
      (begin
        (with-current-buffer (get-buffer-create "*Quick Help*")
          (insert help--for-help-text)
          (goto-char (point-min))
          (set-buffer-modified-p #f))
        (display-buffer "*Quick Help*")))
  #f)

(define-command (search-forward-help-for-help . args)
  "Search forward in the help for help text.
ARGS is ignored."
  (help-for-help)
  (let loop ((windows (window-screen-list)))
    (cond ((null? windows) #f)
          ((equal? (window-buffer (car windows)) "*Help*") (select-window (car windows)))
          (else (loop (cdr windows)))))
  (isearch-forward)
  #f)

(define (help--syntax-description class)
  "Return the description of the syntax class character CLASS."
  (cond ((equal? class "w") "word")
        ((equal? class "_") "symbol")
        ((equal? class " ") "whitespace")
        ((equal? class ".") "punctuation")
        ((equal? class "(") "open")
        ((equal? class ")") "close")
        ((equal? class "\"") "string")
        ((equal? class "'") "expression prefix")
        ((equal? class "\\") "escape")
        ((equal? class "<") "comment start")
        ((equal? class ">") "comment end")
        (else class)))

(define (help--char-string code)
  "Return CODE as a string, control characters as ^X."
  (cond ((< code 32) (format "^%s" (char-to-string (+ code 64))))
        ((= code 127) "^?")
        (else (char-to-string code))))

(define (help--syntax-run start end class)
  "Return the line that says the characters START to END have the syntax CLASS."
  (format "%-12s%s\n"
          (if (= start end)
              (help--char-string start)
              (format "%s .. %s" (help--char-string start) (help--char-string end)))
          (help--syntax-description class)))

(define (help--syntax-text)
  "Return the text of the syntax table of the current buffer, for the ASCII characters."
  (let loop ((code 0) (start 0) (class #f) (out ""))
    (let ((now (if (< code 128) (char-syntax (char-to-string code)) #f)))
      (cond ((and (< code 128) (equal? now class))
             (loop (+ code 1) start class out))
            (else
             (let ((out (if class
                            (string-append out (help--syntax-run start (- code 1) class))
                            out)))
               (if (< code 128)
                   (loop (+ code 1) code now out)
                   out)))))))

(define-command (describe-syntax . args)
  "Describe the syntax specifications in the syntax table of the current buffer.
The ASCII characters are listed in runs that have the same syntax.
ARGS is ignored."
  (help-show (string-append "The syntax table of the current buffer:\n\n" (help--syntax-text)))
  #f)

(provide 'help)

;;; help.scm ends here

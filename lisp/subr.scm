;;; subr.scm --- basic Lisp subroutines -*- scheme -*-

;; Emacs の subr.el に当たるもの. 起動のときに, 始めに読む (core/src/scheme/loadup.rs).

(define noninteractive #f
  "Non-nil means this editor is running in batch mode (--batch), without a screen or a keyboard.")

(define (y-or-n-p prompt)
  "Ask the user a y or n question, and return #t if the answer is y.
PROMPT is followed by \"(y or n) \". y or SPC means yes, and n or DEL means no.
Other keys ask again."
  (let* ((prompt (translate-message prompt))
         (suffix (translate-message "(y or n) ")))
    (let loop ((ask (string-append prompt suffix)))
      (let ((key (read-key ask)))
        (cond ((member key '("y" " ")) #t)
              ((member key '("n" "Backspace" "Delete")) #f)
              (else (loop (string-append (translate-message "Please answer y or n.  ") prompt suffix))))))))

(define minibuffer-default-prompt-format " (default %s)"
  "Format string used to show the default value in a prompt.")

(define (read-number prompt . args)
  "Read a number in the minibuffer with PROMPT, and return it.
DEFAULT (the first of ARGS) is returned for an empty input, and shown in PROMPT.  It can be a list:
its first element is that value, and M-n shows its non-#f elements.  HIST (the second) is the history.
An input that is not a number asks again."
  (let* ((prompt (translate-message prompt))
         (default (if (pair? args) (car args) #f))
         (default1 (if (pair? default) (car default) default))
         (hist (if (and (pair? args) (pair? (cdr args)) (cadr args)) (cadr args) 'read-number-history))
         (shown (format (translate-message minibuffer-default-prompt-format) (if default1 default1 "")))
         (prompt (cond ((not default1) prompt)
                       ((string-match "\\(\\):[ \t]*\\'" prompt)
                        (string-append (substring prompt 0 (match-beginning 1)) shown
                                       (substring prompt (match-beginning 1) (string-length prompt))))
                       (else (string-append (substring prompt 0 (string-match "[ \t]*\\'" prompt)) shown))))
         (defaults (cond ((pair? default) (map number->string (filter (lambda (n) n) default)))
                         (default (list (number->string default)))
                         (else '()))))
    (let loop ()
      (let* ((input (read-string prompt #f hist defaults))
             (n (if (equal? input "") default1 (string->number input))))
        (if (number? n)
            n
            (begin
              (message "Please enter a number.")
              (loop)))))))

(define (yes-or-no-p prompt)
  "Ask the user a yes or no question, and return #t if the answer is yes.
PROMPT is followed by \"(yes or no) \". The answer must be typed in full, and ended with RET.
Other answers ask again."
  (let* ((prompt (translate-message prompt))
         (suffix (translate-message "(yes or no) ")))
    (let loop ((ask (string-append prompt suffix)))
      (let ((answer (string-trim (read-string ask))))
        (cond ((equal? answer "yes") #t)
              ((equal? answer "no") #f)
              (noninteractive
               ;; バッチモードは, ベルと知らせで促し, 同じプロンプトで聞き直す (Emacs と同じ)
               (ding)
               (message "Please answer yes or no.")
               (loop ask))
              (else (loop (string-append (translate-message "Please answer yes or no.  ") prompt suffix))))))))

(define (file-name-directory filename)
  "Return the directory part of FILENAME, up to and including the last /.
Return #f if FILENAME has no /."
  (let loop ((i (- (string-length filename) 1)))
    (cond ((< i 0) #f)
          ((equal? (substring filename i (+ i 1)) "/") (substring filename 0 (+ i 1)))
          (else (loop (- i 1))))))

(define (file-name-nondirectory filename)
  "Return the file name of FILENAME without its directory part."
  (let ((dir (file-name-directory filename)))
    (if dir (substring filename (string-length dir)) filename)))

(provide 'subr)

;;; subr.scm ends here

;;; The modes a major mode derives from, as in Emacs

(define derived-mode-parents
  '((emacs-lisp-mode lisp-data-mode) (lisp-interaction-mode emacs-lisp-mode)
    (lisp-data-mode prog-mode) (scheme-mode prog-mode) (c-mode prog-mode)
    (c++-mode prog-mode) (rust-mode prog-mode) (css-mode css-base-mode)
    (css-base-mode prog-mode) (js-mode js-base-mode) (js-json-mode prog-mode)
    (js-base-mode prog-mode) (typescript-mode prog-mode) (conf-unix-mode conf-mode)
    (conf-toml-mode conf-mode) (markdown-mode text-mode) (mhtml-mode html-mode)
    (html-mode sgml-mode) (sgml-mode text-mode) (org-mode outline-mode)
    (outline-mode text-mode) (messages-buffer-mode special-mode) (help-mode special-mode)
    (occur-mode special-mode) (grep-mode compilation-mode)))

(define (derived-mode--enter child parent label)
  "Make CHILD, derived from PARENT or #f, the major mode of the current buffer, shown as LABEL."
  (set-derived-mode child label)
  (set! derived-mode-parents
        (let ((others (filter (lambda (entry) (not (eq? (car entry) child))) derived-mode-parents)))
          (if parent (cons (list child parent) others) others))))

(define (derived-mode-p . modes)
  "Return the first of MODES that the major mode of the current buffer is or derives from, or #f."
  (let loop ((mode major-mode))
    (cond ((not mode) #f)
          ((member mode modes) mode)
          (else (let ((parent (assoc mode derived-mode-parents)))
                  (loop (and parent (cadr parent))))))))

(define (shell-quote-argument argument)
  "Quote ARGUMENT for passing as argument to an inferior shell."
  (if (equal? argument "")
      "''"
      (string-append "'"
                     (string-join (split-string argument "'") "'\\''")
                     "'")))

(define (display-warning type message . rest)
  "Display a warning message in the `*Warnings*' buffer, creating it if needed.
TYPE is a symbol or a list of symbols that says what the warning is about.
MESSAGE is the text.  The optional LEVEL (a symbol: debug, warning or error) is warning by default;
a debug warning is only added to the buffer, the other levels also show it in another window.
REST is optionally the severity level."
  (let ((level (case (if (pair? rest) (car rest) 'warning)
                 ((error :error emergency :emergency) 'error)
                 ((debug :debug) 'debug)
                 (else 'warning)))
        (kind (if (pair? type) (car type) type)))
    (with-current-buffer (get-buffer-create "*Warnings*")
      (goto-char (point-max))
      (insert (format "%s (%s): %s\n"
                      (if (eq? level 'error) "Error" (if (eq? level 'debug) "Debug" "Warning"))
                      kind message))
      (set-buffer-modified-p #f))
    (unless (eq? level 'debug)
      (display-buffer "*Warnings*"))
    #f))

(define (debug--show-backtrace text)
  "Show TEXT, an error and the forms that were being evaluated, in the `*Backtrace*' buffer.
The command loop calls this when a command fails and `debug-on-error' is non-nil."
  (with-current-buffer (get-buffer-create "*Backtrace*")
    (erase-buffer)
    (insert text "\n")
    (goto-char (point-min))
    (set-buffer-modified-p #f))
  (display-buffer "*Backtrace*")
  #f)

(define (concat . strings)
  "Concatenate all the argument strings and make the result a new string.
STRINGS are the strings to join."
  (apply string-append strings))

(define (mapconcat function sequence . separator)
  "Apply FUNCTION to each element of SEQUENCE, and concatenate the results as strings.
In between each pair of results, stick in SEPARATOR (default: the empty string)."
  (let ((sep (if (null? separator) "" (car separator))))
    (string-join (map function sequence) sep)))

(define (string< a b)
  "Return #t if the first string is less than the second (compared by character code).
A is the first string.
B is the second string."
  (string<? a b))

(define (funcall function . arguments)
  "Call FUNCTION with the remaining arguments.
ARGUMENTS are passed to FUNCTION."
  (apply function arguments))

;;; 入力を待つ間の仕事

(define idle--errors '()
  "The messages of the errors that `idle--call' has already shown.")

(define (idle--call function)
  "Call FUNCTION and return its value.
If it fails, show each different error only once, because the work is repeated every second.
Then return the number of messages shown."
  (condition-case e
      (function)
    (error
     (let ((text (error-message-string e)))
       (cond ((member text idle--errors) 0)
             (else
              (set! idle--errors (cons text idle--errors))
              (message "%s" text)
              1))))))

(define (idle-tick . functions)
  "Call each of FUNCTIONS, which return the number of their changes, and return the sum.
An error in one of them does not keep the others from running."
  (apply + (map idle--call functions)))

(define kill-emacs-hook '()
  "Hook run by `kill-emacs' before the editor exits.")

(define simple--kill-emacs kill-emacs)

(define (kill-emacs . args)
  "Exit the editor, after running `kill-emacs-hook'.
ARGS is optionally the exit status."
  (run-hooks 'kill-emacs-hook)
  (apply simple--kill-emacs args))

(define minibuffer-change-function #f
  "A function that is called with the minibuffer input each time it changes, or #f.")

(define (minibuffer--changed input)
  "Call `minibuffer-change-function' with INPUT, if there is one."
  (when minibuffer-change-function (minibuffer-change-function input)))

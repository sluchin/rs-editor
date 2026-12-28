;;; eshell.scm --- the Emacs shell -*- scheme -*-

;; Emacs の eshell に当たるもの (`M-x eshell`). 行は自分で読み, 組み込みのコマンドと Lisp の式はそのまま実行する.
;; 外部のコマンドの行は `/bin/sh` に渡し, 疑似端末で裏で動かす (`core/src/process.rs`).

(define eshell-prompt-regexp "^[^#$\n]* [#$] "
  "Regexp matching the prompt, removed from an old line that is sent again.")

(define eshell-input-history '()
  "The lines that were entered in Eshell, the newest first.")

(define eshell--history-index -1)

;; バッファの名前ごとの (名前 値): 前のディレクトリと, 外部コマンドのあとに残っている行
(define eshell--previous-directories '())
(define eshell--rest '())

(define eshell--builtins '("cd" "pwd" "exit" "clear" "history" "which"))

(define (eshell--get alist name)
  (let ((entry (assoc name alist)))
    (and entry (cadr entry))))

(define (eshell--put alist name value)
  (cons (list name value)
        (filter (lambda (entry) (not (equal? (car entry) name))) alist)))

(define (eshell--input-mark)
  "Return the marker where the input of the current buffer starts."
  (or (and (equal? (major-mode-name) 'eshell-mode) (eshell--mark))
      (error "Current buffer is not an Eshell buffer")))

(define (eshell--directory)
  "Return the directory of the current Eshell buffer."
  (or (buffer-default-directory) (compile--default-directory)))

(define (eshell--current-directory)
  "Return the directory of the buffer as an absolute name without the trailing slash."
  (let ((directory (expand-file-name (eshell--directory))))
    (if (and (> (string-length directory) 1) (string-suffix? "/" directory))
        (substring directory 0 (- (string-length directory) 1))
        directory)))

(define (eshell--abbreviate dir)
  "Return the directory DIR with the home directory written as ~."
  (let ((home (getenv "HOME")))
    (cond ((and home (equal? dir home)) "~")
          ((and home (string-prefix? (string-append home "/") dir))
           (string-append "~" (substring dir (string-length home))))
          (else dir))))

(define (eshell--emit text)
  "Insert TEXT at the end of the buffer, and start the input after it."
  (goto-char (point-max))
  (insert text)
  (marker-set (eshell--input-mark) (point-max)))

(define (eshell--emit-line text)
  (eshell--emit (string-append text "\n")))

(define (eshell--prompt)
  (eshell--emit (string-append (eshell--abbreviate (eshell--current-directory)) " $ ")))

;;; 行を読む

(define (eshell--split line separator)
  "Split LINE at the first SEPARATOR outside quotes.  Return (BEFORE AFTER), or #f."
  (let ((end (string-length line))
        (width (string-length separator)))
    (let loop ((i 0) (quoted #f))
      (cond ((>= i end) #f)
            ((and (equal? (substring line i (+ i 1)) "\\") (not (equal? quoted "'")))
             (loop (+ i 2) quoted))
            (quoted
             (loop (+ i 1) (if (equal? (substring line i (+ i 1)) quoted) #f quoted)))
            ((member (substring line i (+ i 1)) '("'" "\""))
             (loop (+ i 1) (substring line i (+ i 1))))
            ((and (<= (+ i width) end) (equal? (substring line i (+ i width)) separator))
             (list (substring line 0 i) (substring line (+ i width))))
            (else (loop (+ i 1) #f))))))

(define (eshell--variable-end line i)
  "Return the end of the variable name that starts at I in LINE."
  (if (and (< i (string-length line))
           (string-match "^[A-Za-z0-9_]" (substring line i (+ i 1))))
      (eshell--variable-end line (+ i 1))
      i))

(define (eshell--words line)
  "Split LINE into words, removing quotes and expanding variables and a leading ~."
  (let ((end (string-length line)))
    (let loop ((i 0) (word #f) (quoted #f) (words '()))
      (define (add text next)
        (loop next (string-append (or word "") text) quoted words))
      (if (>= i end)
          (reverse (if word (cons word words) words))
          (let ((c (substring line i (+ i 1))))
            (cond ((and quoted (equal? c quoted)) (loop (+ i 1) word #f words))
                  ((equal? quoted "'") (add c (+ i 1)))
                  ((and (equal? c "\\") (< (+ i 1) end))
                   (add (substring line (+ i 1) (+ i 2)) (+ i 2)))
                  ((equal? c "$")
                   (let ((stop (eshell--variable-end line (+ i 1))))
                     (if (= stop (+ i 1))
                         (add c stop)
                         (add (or (getenv (substring line (+ i 1) stop)) "") stop))))
                  (quoted (add c (+ i 1)))
                  ((member c '("'" "\""))
                   (loop (+ i 1) (or word "") c words))
                  ((member c '(" " "\t"))
                   (loop (+ i 1) #f #f (if word (cons word words) words)))
                  ((and (equal? c "~") (not word)
                        (or (= (+ i 1) end) (member (substring line (+ i 1) (+ i 2)) '("/" " "))))
                   (add (or (getenv "HOME") "~") (+ i 1)))
                  (else (add c (+ i 1)))))))))

;;; コマンドを探す

(define (eshell--executable name)
  "Return the file that the command NAME runs, or #f."
  (define (runnable file)
    (and (file-exists? file) (not (file-directory? file)) file))
  (if (string-match "/" name)
      (runnable (expand-file-name name (eshell--directory)))
      (let loop ((directories (split-string (or (getenv "PATH") "") ":")))
        (cond ((null? directories) #f)
              ((runnable (expand-file-name name (car directories))))
              (else (loop (cdr directories)))))))

(define (eshell--function name)
  "Return the Lisp function or command named NAME, or #f."
  (condition-case e
      (let ((value (eval (string->symbol name))))
        (and (or (procedure? value) (commandp (string->symbol name))) value))
    (error #f)))

(define (eshell--external? line)
  "Non-nil if LINE is run by the system shell."
  (let ((words (eshell--words line)))
    (and (pair? words)
         (or (string-match "^[A-Za-z_][A-Za-z0-9_]*=" (car words))
             (eshell--executable (car words))))))

;;; 組み込みのコマンド

(define (eshell--cd arguments)
  "Change the directory as `cd' with ARGUMENTS does.  Return #f if it failed."
  (let* ((name (buffer-name))
         (current (eshell--current-directory))
         (target (cond ((null? arguments) "~")
                       ((equal? (car arguments) "-") (eshell--get eshell--previous-directories name))
                       (else (car arguments))))
         (directory (and target (expand-file-name target current))))
    (cond ((and (pair? arguments) (pair? (cdr arguments)))
           (eshell--emit-line "cd: too many arguments")
           #f)
          ((not (and directory (file-directory? directory)))
           (eshell--emit-line (format "cd: no such directory: %s" (or target "-")))
           #f)
          (else
           (set! eshell--previous-directories
                 (eshell--put eshell--previous-directories name current))
           (set-buffer-directory directory)
           #t))))

(define (eshell--which name)
  (eshell--emit-line
   (cond ((member name eshell--builtins) (format "%s is a built-in command" name))
         ((eshell--executable name))
         ((eshell--function name) (format "%s is a Lisp function" name))
         (else (format "which: no %s in PATH" name)))))

(define (eshell--builtin name arguments)
  "Run the built-in command NAME with ARGUMENTS."
  (cond ((equal? name "cd") (eshell--cd arguments))
        ((equal? name "pwd")
         (eshell--emit-line (eshell--current-directory)))
        ((equal? name "clear")
         (delete-region (point-min) (point-max)))
        ((equal? name "history")
         (for-each eshell--emit-line (reverse eshell-input-history)))
        ((equal? name "which")
         (for-each eshell--which arguments))
        (else (kill-buffer (buffer-name)))))

;;; Lisp の式と関数

(define (eshell--print value)
  "Show the VALUE of a Lisp expression; strings as they are, and nothing for no value."
  (if (string? value)
      (eshell--emit-line value)
      (let ((text (format "%S" value)))
        ;; 値の無い式 (`(if #f #f)` など) は "nil" になる
        (unless (or (not value) (equal? text "nil"))
          (eshell--emit-line text)))))

(define (eshell--lisp thunk)
  "Call THUNK and show its value or its error, in the Eshell buffer it was called from."
  (let* ((name (buffer-name))
         (result (condition-case e
                     (list #t (thunk))
                   (error (list #f e))))
         (failed (not (car result)))
         (value (cadr result)))
    ;; `find-file` などは別のバッファに移る. `kill-buffer` したら, 何も出さない
    (when (member name (buffer-list))
      (with-current-buffer name
        (cond ((not failed) (eshell--print value))
              ((and (pair? value) (eq? (car value) 'error) (pair? (cdr value)))
               (eshell--emit-line (format "%s" (cadr value))))
              (else (eshell--emit-line (format "%S" value))))))))

;;; 行を実行する

(define (eshell--start-external line)
  "Run LINE with the system shell, putting its output into the buffer."
  (eshell--start (expand-file-name (eshell--directory)) line)
  (shell--set-mark (eshell--input-mark)))

(define (eshell--run line)
  "Run the commands of LINE, then show the prompt unless an external command is running."
  (let* ((name (buffer-name))
         (parts (eshell--split line ";"))
         (command (string-trim (if parts (car parts) line)))
         (rest (if parts (cadr parts) ""))
         (words (eshell--words command))
         (program (and (pair? words) (car words))))
    (define (next rest)
      (when (member name (buffer-list))
        (with-current-buffer name
          (if (equal? (string-trim rest) "")
              (eshell--prompt)
              (eshell--run rest)))))
    (cond ((not program) (next rest))
          ((string-prefix? "(" command)
           ;; 式の中の `;` は, 区切りにしない
           (eshell--lisp (lambda () (eval (read line))))
           (next ""))
          ((equal? program "cd")
           (let* ((chain (eshell--split command "&&"))
                  (ok (eshell--cd (cdr (eshell--words (if chain (car chain) command))))))
             (next (if (and ok chain)
                       (string-append (cadr chain) (if parts (string-append ";" rest) ""))
                       rest))))
          ((member program eshell--builtins)
           (eshell--builtin program (cdr words))
           (next rest))
          ((eshell--external? command)
           (set! eshell--rest (eshell--put eshell--rest name rest))
           (eshell--start-external command))
          (else
           (let ((function (eshell--function program)))
             (if function
                 (eshell--lisp (lambda () (apply function (cdr words))))
                 (eshell--emit-line (format "%s: command not found" program))))
           (next rest)))))

(define (eshell--insert-output output exited)
  "Insert OUTPUT of the running command before the input; EXITED means that it has finished."
  (let* ((mark (eshell--input-mark))
         (start (marker-position mark))
         (point (point)))
    (goto-char start)
    (insert output)
    (marker-set mark (+ start (string-length output)))
    (goto-char (if (>= point start) (+ point (string-length output)) point))
    (when exited
      (let ((name (buffer-name))
            (rest (or (eshell--get eshell--rest (buffer-name)) ""))
            (input (buffer-substring (marker-position mark) (point-max))))
        ;; 打ちかけの文字は, 次のプロンプトのあとに戻す
        (delete-region (marker-position mark) (point-max))
        (goto-char (point-max))
        (if (equal? (string-trim rest) "")
            (eshell--prompt)
            (eshell--run rest))
        ;; 残りの行で, 別のバッファに移ったり, このバッファを消したりする
        (when (member name (buffer-list))
          (with-current-buffer name
            (goto-char (point-max))
            (insert input)))))))

;;; コマンド

(define (eshell--input)
  (buffer-substring (marker-position (eshell--input-mark)) (point-max)))

(define (eshell--replace-input text)
  (delete-region (marker-position (eshell--input-mark)) (point-max))
  (goto-char (point-max))
  (insert text))

(define-command (eshell-send-input . args)
  "Run the input after the prompt, or send it to the running command.
On an earlier line, enter that line again without its prompt.
ARGS is ignored."
  (let ((start (marker-position (eshell--input-mark))))
    (if (< (point) start)
        (let ((line (buffer-substring (line-beginning-position) (line-end-position))))
          (goto-char (point-max))
          (eshell--replace-input
           (if (string-match eshell-prompt-regexp line) (substring line (match-end 0)) line)))
        (goto-char (point-max))))
  (let ((line (eshell--input))
        (running (shell--mark)))
    (insert "\n")
    (marker-set (eshell--input-mark) (point-max))
    (if running
        (shell--send-text (string-append line "\n"))
        (begin
          (unless (equal? (string-trim line) "")
            (set! eshell-input-history (cons line eshell-input-history)))
          (set! eshell--history-index -1)
          (eshell--run line))))
  #f)

(define-command (eshell-previous-input . args)
  "Replace the input with the previous line of the history.
ARGS is ignored."
  (when (< (+ eshell--history-index 1) (length eshell-input-history))
    (set! eshell--history-index (+ eshell--history-index 1))
    (eshell--replace-input (list-ref eshell-input-history eshell--history-index)))
  #f)

(define-command (eshell-next-input . args)
  "Replace the input with the next line of the history.
ARGS is ignored."
  (cond ((> eshell--history-index 0)
         (set! eshell--history-index (- eshell--history-index 1))
         (eshell--replace-input (list-ref eshell-input-history eshell--history-index)))
        ((= eshell--history-index 0)
         (set! eshell--history-index -1)
         (eshell--replace-input "")))
  #f)

(define-command (eshell-beginning-of-line . args)
  "Move to the beginning of the line, or to the start of the input if point is in it.
ARGS is ignored."
  (let ((start (marker-position (eshell--input-mark))))
    (if (and (>= (point) start) (>= start (line-beginning-position)))
        (goto-char start)
        (beginning-of-line)))
  #f)

(define-command (eshell-kill-input . args)
  "Kill the input after the prompt.
ARGS is ignored."
  (kill-region (marker-position (eshell--input-mark)) (point-max))
  #f)

(define (eshell--setup-keys)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("RET" eshell-send-input) ("M-p" eshell-previous-input) ("M-n" eshell-next-input)
              ("C-a" eshell-beginning-of-line) ("C-c C-c" shell-interrupt)
              ("C-c C-d" shell-send-eof) ("C-c C-u" eshell-kill-input))))

(define (eshell--buffer-name args)
  "Return the name of the Eshell buffer, chosen by ARGS or the prefix argument."
  (let ((arg (if (pair? args) (car args) (current-prefix-arg))))
    (cond ((string? arg) arg)
          ((number? arg) (format "*eshell*<%s>" arg))
          (arg (generate-new-buffer-name "*eshell*"))
          (else "*eshell*"))))

(define-command (eshell . args)
  "Create or visit the Eshell buffer *eshell*, a shell written in Lisp.
It runs its own commands, Lisp expressions and functions, and external commands.
With a prefix argument, start a new session; a numeric one chooses *eshell*<N>.
ARGS is optionally the buffer name."
  (let ((name (eshell--buffer-name args))
        (directory (expand-file-name (compile--default-directory))))
    (switch-to-buffer name)
    (unless (equal? (major-mode-name) 'eshell-mode)
      (set-major-mode-name 'eshell-mode)
      (eshell--setup-keys)
      (set-buffer-directory directory)
      (goto-char (point-max))
      (eshell--set-mark (point-marker))
      (eshell--emit "Welcome to the Emacs shell\n\n")
      (eshell--prompt))
    #f))

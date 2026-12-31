;;; eshell.scm --- the Emacs shell -*- scheme -*-

;; Emacs の eshell に当たるもの (`M-x eshell`). 行は自分で読み, 組み込みのコマンドと Lisp の式はそのまま実行する.
;; 外部のコマンドだけを引用して `/bin/sh` に渡し, 疑似端末で裏で動かす (`core/src/process.rs`).

(define eshell-prompt-regexp "^[^#$\n]* [#$] "
  "Regexp matching the prompt, removed from an old line that is sent again.")

(define eshell-input-history '()
  "The lines that were entered in Eshell, the newest first.")

(define eshell-history-size 500
  "How many lines of the Eshell history are saved.")

(define eshell-history-file-name "eshell-history"
  "File that keeps the Eshell history, relative to `user-emacs-directory'; #f means not to save it.")

(define eshell--history-index -1)
(define eshell--history-loaded #f)
(define eshell--search "")

;; バッファの名前ごとの (名前 値)
(define eshell--previous-directories '())
(define eshell--continuations '())
(define eshell--last-status '())
(define eshell--last-argument '())
(define eshell--output-starts '())
;; 名前を変えても, 今の名前を返す手続き
(define eshell--cells '())

;; `export` などで決めた変数の (名前 値) (値が #f なら消したもの) と, 別名の (名前 定義)
(define eshell--variables '())
(define eshell--aliases '())

(define eshell--builtins
  '("." "addpath" "alias" "cd" "clear" "clear-scrollback" "echo" "exit" "export" "history"
    "listify" "printnl" "pwd" "setenv" "source" "unalias" "unset" "which"))

(define eshell--control '("for" "if" "unless" "while" "until"))

(define (eshell--get alist name)
  (let ((entry (assoc name alist)))
    (and entry (cadr entry))))

(define (eshell--remove alist name)
  (filter (lambda (entry) (not (equal? (car entry) name))) alist))

(define (eshell--put alist name value)
  (cons (list name value) (eshell--remove alist name)))

(define (eshell--char string i)
  "Return the character of STRING at I as a string, or \"\" past the end."
  (if (< i (string-length string)) (substring string i (+ i 1)) ""))

;;; 行を字句に分ける

(define (eshell--closing line i open close)
  "Return the position of CLOSE that matches the OPEN at I in LINE, skipping quoted text."
  (let loop ((j (+ i 1)) (depth 1) (quoted #f))
    (let ((c (eshell--char line j)))
      (cond ((equal? c "") (error (format "Unterminated %s" open)))
            ((and (equal? c "\\") (not (equal? quoted "'"))) (loop (+ j 2) depth quoted))
            (quoted (loop (+ j 1) depth (if (equal? c quoted) #f quoted)))
            ((equal? c "\"") (loop (+ j 1) depth c))
            ;; Lisp の式の中の ' は, 引用の記号
            ((and (equal? c "'") (not (equal? open "("))) (loop (+ j 1) depth c))
            ((equal? c open) (loop (+ j 1) (+ depth 1) quoted))
            ((equal? c close) (if (= depth 1) j (loop (+ j 1) (- depth 1) quoted)))
            (else (loop (+ j 1) depth quoted))))))

(define (eshell--variable-end line i)
  "Return the end of the variable name that starts at I in LINE."
  (if (string-match "^[A-Za-z0-9_]" (eshell--char line i))
      (eshell--variable-end line (+ i 1))
      i))

(define (eshell--dollar line i quoted)
  "Read the expansion at the `$' at I in LINE.  Return (PART NEXT).
QUOTED is #t inside double quotes."
  (let ((c (eshell--char line (+ i 1))))
    (cond ((equal? c "(")
           (let ((end (eshell--closing line (+ i 1) "(" ")")))
             (list (list 'lisp (substring line (+ i 1) (+ end 1)) quoted) (+ end 1))))
          ((equal? c "{")
           (let ((end (eshell--closing line (+ i 1) "{" "}")))
             (list (list 'sub (substring line (+ i 2) end) quoted) (+ end 1))))
          ((member c '("?" "*" "#"))
           (list (list 'var c quoted) (+ i 2)))
          (else
           (let ((stop (eshell--variable-end line (+ i 1))))
             (if (= stop (+ i 1))
                 (list (list 'str "$") stop)
                 (list (list 'var (substring line (+ i 1) stop) quoted) stop)))))))

(define (eshell--operator line i word-start)
  "Return the operator at I in LINE, or #f.  WORD-START is #t where a word may start."
  (let loop ((operators (if word-start
                            '("2>&1" "2>>" "2>" "&>" "&&" "||" ">>>" ">>" ">" "<" "|" ";" "\n")
                            '("&>" "&&" "||" ">>>" ">>" ">" "<" "|" ";" "\n"))))
    (cond ((null? operators) #f)
          ((string-prefix? (car operators)
                           (substring line i (min (string-length line) (+ i 4))))
           (car operators))
          (else (loop (cdr operators))))))

(define (eshell--read-quoted line i)
  "Read the double quoted text whose quote is at I in LINE.  Return (PARTS NEXT)."
  (let loop ((j (+ i 1)) (text "") (parts '()))
    (let ((c (eshell--char line j))
          (parts-with-text (cons (list 'str text) parts)))
      (cond ((equal? c "") (error "Unterminated \""))
            ((equal? c "\"") (list (reverse parts-with-text) (+ j 1)))
            ((and (equal? c "\\") (member (eshell--char line (+ j 1)) '("\"" "\\" "$")))
             (loop (+ j 2) (string-append text (eshell--char line (+ j 1))) parts))
            ((equal? c "$")
             (let ((read (eshell--dollar line j #t)))
               (loop (cadr read) "" (cons (car read) parts-with-text))))
            (else (loop (+ j 1) (string-append text c) parts))))))

(define (eshell--read-word line i)
  "Read the word that starts at I in LINE.  Return (PARTS NEXT)."
  (let loop ((j i) (parts '()))
    (let ((c (eshell--char line j)))
      (cond ((or (member c '("" " " "\t")) (eshell--operator line j (= j i)))
             (list (reverse parts) j))
            ((equal? c "\\")
             (loop (+ j 2) (cons (list 'str (eshell--char line (+ j 1))) parts)))
            ((equal? c "'")
             (let find ((k (+ j 1)))
               (cond ((equal? (eshell--char line k) "") (error "Unterminated '"))
                     ((equal? (eshell--char line k) "'")
                      (loop (+ k 1) (cons (list 'str (substring line (+ j 1) k)) parts)))
                     (else (find (+ k 1))))))
            ((equal? c "\"")
             (let ((read (eshell--read-quoted line j)))
               (loop (cadr read) (append (reverse (car read)) parts))))
            ((equal? c "$")
             (let ((read (eshell--dollar line j #f)))
               (loop (cadr read) (cons (car read) parts))))
            ((and (= j i) (equal? c "(") )
             (let ((end (eshell--closing line j "(" ")")))
               (loop (+ end 1) (cons (list 'lisp (substring line j (+ end 1)) #f) parts))))
            ((and (= j i) (equal? c "~") (member (eshell--char line (+ j 1)) '("" "/" " " "\t" ";")))
             (loop (+ j 1) (cons (list 'home) parts)))
            (else (loop (+ j 1) (cons (list 'lit c) parts)))))))

(define (eshell--tokens line)
  "Split LINE into tokens: (op NAME), (block TEXT), (buffer NAME) and (word PARTS TEXT)."
  (let ((end (string-length line)))
    (let loop ((i 0) (tokens '()))
      (let ((c (eshell--char line i))
            (operator (and (< i end) (eshell--operator line i #t))))
        (cond ((>= i end) (reverse tokens))
              ((member c '(" " "\t")) (loop (+ i 1) tokens))
              (operator
               (loop (+ i (string-length operator)) (cons (list 'op operator) tokens)))
              ((and (equal? c "#") (equal? (eshell--char line (+ i 1)) "<"))
               (let* ((close (eshell--closing line (+ i 1) "<" ">"))
                      (name (substring line (+ i 2) close)))
                 (loop (+ close 1)
                       (cons (list 'buffer (if (string-prefix? "buffer " name)
                                               (substring name 7)
                                               name))
                             tokens))))
              ((equal? c "#") (reverse tokens))
              ((and (equal? c "{") (not (equal? (eshell--char line (+ i 1)) "}")))
               (let* ((close (eshell--closing line i "{" "}"))
                      (read (eshell--read-word line (+ close 1))))
                 (if (= (cadr read) (+ close 1))
                     (loop (+ close 1) (cons (list 'block (substring line (+ i 1) close)) tokens))
                     (let ((word (eshell--read-word line i)))
                       (loop (cadr word)
                             (cons (list 'word (car word) (substring line i (cadr word))) tokens))))))
              (else
               (let ((read (eshell--read-word line i)))
                 (loop (cadr read)
                       (cons (list 'word (car read) (substring line i (cadr read))) tokens)))))))))

;;; バッファと出力

(define (eshell--input-mark)
  "Return the marker where the input of the current buffer starts."
  (or (and (equal? (major-mode-name) 'eshell-mode) (eshell--mark))
      (error "Current buffer is not an Eshell buffer")))

(define (eshell--in name thunk)
  "Call THUNK in the buffer NAME, unless it has been killed."
  (when (member name (buffer-list))
    (if (equal? (buffer-name) name)
        (thunk)
        (with-current-buffer name (thunk)))))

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

;; CONTEXT は (出力先 位置引数 展開中の別名 バッファの名前を返す手続き エラーの受け手). 出力先が #f なら eshell のバッファ
(define (eshell--context output arguments aliases name)
  (list output arguments aliases (eshell--cell name) (lambda (thunk) (thunk))))

(define (eshell--derive context output arguments aliases)
  "Return CONTEXT with another OUTPUT, ARGUMENTS and ALIASES."
  (append (list output arguments aliases) (cdr (cddr context))))

(define (eshell--name context)
  ((list-ref context 3)))

(define (eshell--guarded context thunk)
  "Call THUNK, and give its errors to the pipeline that CONTEXT belongs to.
A command that waited for a program goes on from `shell-tick', outside the handlers it began in."
  ((list-ref context 4) thunk))

(define (eshell--cell name)
  "Return a procedure that returns the name of the buffer NAME, also after it is renamed."
  (or (eshell--get eshell--cells name)
      (let ((cell (lambda new
                    (when (pair? new) (set! name (car new)))
                    name)))
        (set! eshell--cells (eshell--put eshell--cells name cell))
        cell)))

(define (eshell--renamed old new)
  "Keep the state of the Eshell buffer OLD, which is now called NEW."
  (define (rename alist)
    (let ((entry (assoc old alist)))
      (if entry
          (eshell--put (eshell--remove alist old) new (cadr entry))
          alist)))
  (let ((cell (eshell--get eshell--cells old)))
    (when cell (cell new)))
  (set! eshell--cells (rename eshell--cells))
  (set! eshell--previous-directories (rename eshell--previous-directories))
  (set! eshell--continuations (rename eshell--continuations))
  (set! eshell--last-status (rename eshell--last-status))
  (set! eshell--last-argument (rename eshell--last-argument))
  (set! eshell--output-starts (rename eshell--output-starts))
  (when (equal? eshell--recenter old)
    (set! eshell--recenter new)))

(define (eshell--write context text)
  "Write TEXT to the destination of CONTEXT: a procedure, or the Eshell buffer."
  (if (car context)
      ((car context) text)
      (eshell--in (eshell--name context) (lambda () (eshell--emit text)))))

(define (eshell--write-line context text)
  (eshell--write context (string-append text "\n")))

(define (eshell--error context text)
  "Show the error message TEXT in the Eshell buffer of CONTEXT."
  (eshell--in (eshell--name context)
              (lambda () (eshell--emit (string-append text "\n")))))

;;; 順に処理する. 呼び出しがその場で終わる間は, スタックを深くしない

(define (eshell--each items function done)
  "Call FUNCTION with each of ITEMS and a procedure that goes on, then call DONE."
  (let loop ((items items))
    (if (null? items)
        (done)
        (let ((waiting #f) (finished #f))
          (function (car items)
                    (lambda ()
                      (if waiting
                          (loop (cdr items))
                          (set! finished #t))))
          (if finished
              (loop (cdr items))
              (set! waiting #t))))))

(define (eshell--map items function done)
  "Call DONE with the values that FUNCTION passes to its continuation for each of ITEMS."
  (let ((values '()))
    (eshell--each items
                  (lambda (item next)
                    (function item (lambda (value)
                                     (set! values (cons value values))
                                     (next))))
                  (lambda () (done (reverse values))))))

;;; 展開する

(define (eshell--lookup context name)
  "Return the value of the variable NAME.
CONTEXT says where the command runs and writes."
  (let ((buffer (eshell--name context))
        (arguments (cadr context)))
    (cond ((equal? name "?") (number->string (or (eshell--get eshell--last-status buffer) 0)))
          ((equal? name "_") (or (eshell--get eshell--last-argument buffer) ""))
          ((equal? name "*") arguments)
          ((equal? name "#") (number->string (length arguments)))
          ((string-match "^[1-9]$" name)
           (let ((n (string->number name)))
             (if (<= n (length arguments)) (list-ref arguments (- n 1)) "")))
          (else
           (let ((entry (assoc name eshell--variables)))
             (or (if entry (cadr entry) (getenv name)) ""))))))

(define (eshell--string value)
  "Return VALUE as the text that stands for it in a command line."
  (cond ((string? value) value)
        ((pair? value) (string-join (map eshell--string value) " "))
        (else (format "%S" value))))

(define (eshell--escape text)
  "Return TEXT with the characters that mean something in a file name pattern escaped."
  (let loop ((i 0) (out ""))
    (let ((c (eshell--char text i)))
      (cond ((equal? c "") out)
            ((member c '("*" "?" "[" "\\")) (loop (+ i 1) (string-append out "\\" c)))
            (else (loop (+ i 1) (string-append out c)))))))

(define (eshell--part-value context part done)
  "Call DONE with the value of the expansion PART.
CONTEXT says where the command runs and writes."
  (cond ((eq? (car part) 'var) (done (eshell--lookup context (cadr part))))
        ((eq? (car part) 'lisp)
         (done (eval (read (cadr part)))))
        (else
         (let ((output ""))
           (eshell--line (cadr part)
                         (eshell--derive context
                                         (lambda (text) (set! output (string-append output text)))
                                         (cadr context)
                                         (caddr context))
                         (lambda ()
                           (let ((lines (split-string output "\n")))
                             ;; 最後の改行のあとの空の行は除く
                             (when (and (pair? lines) (equal? (car (reverse lines)) ""))
                               (set! lines (reverse (cdr (reverse lines)))))
                             (done (cond ((null? lines) "")
                                         ((null? (cdr lines)) (car lines))
                                         (else lines))))))))))

(define (eshell--expand-word context token done)
  "Call DONE with the list of the words that TOKEN expands to.
CONTEXT says where the command runs and writes."
  (let ((words '())
        (text #f)
        (pattern "")
        (glob #f))
    (define (add literal escaped)
      (set! text (string-append (or text "") literal))
      (set! pattern (string-append pattern escaped)))
    (define (finish)
      (when text
        (let ((files (if glob (eshell--glob pattern) '())))
          (set! words (append (if (null? files) (list text) (reverse files)) words))))
      (set! text #f)
      (set! pattern "")
      (set! glob #f))
    (define (add-string value)
      (add value (eshell--escape value)))
    (eshell--each
     (cadr token)
     (lambda (part next)
       (cond ((eq? (car part) 'lit)
              (when (member (cadr part) '("*" "?" "["))
                (set! glob #t))
              (add (cadr part) (cadr part))
              (next))
             ((eq? (car part) 'str)
              (add-string (cadr part))
              (next))
             ((eq? (car part) 'home)
              (add-string (or (getenv "HOME") "~"))
              (next))
             (else
              (eshell--part-value
               context part
               (lambda (value)
                 (cond ((caddr part) (add-string (eshell--string value)))
                       ((pair? value)
                        (for-each (lambda (item) (finish) (add-string (eshell--string item))) value))
                       ((not (member value '("" ())))
                        (add-string (eshell--string value))))
                 (next))))))
     (lambda ()
       (finish)
       (done (reverse words))))))

(define (eshell--expand context tokens done)
  "Call DONE with the words that the word TOKENS expand to.
CONTEXT says where the command runs and writes."
  (eshell--map tokens
               (lambda (token next) (eshell--expand-word context token next))
               (lambda (lists) (done (apply append '() lists)))))

;;; ファイル名のパターン

(define (eshell--glob-regexp component)
  "Return the regexp for the file name pattern COMPONENT, or #f if it has no wildcard."
  (let loop ((i 0) (out "^") (wild #f))
    (let ((c (eshell--char component i)))
      (cond ((equal? c "") (and wild (string-append out "$")))
            ((equal? c "\\")
             (let ((next (eshell--char component (+ i 1))))
               (loop (+ i 2)
                     (string-append out (if (member next '("*" "?" "[" "\\")) "\\" "") next)
                     wild)))
            ((equal? c "*") (loop (+ i 1) (string-append out ".*") #t))
            ((equal? c "?") (loop (+ i 1) (string-append out ".") #t))
            ((equal? c "[")
             (let ((close (string-search "]" component (+ i 2))))
               (if close
                   (let ((set (substring component (+ i 1) close)))
                     (loop (+ close 1)
                           (string-append out "["
                                          (if (string-prefix? "!" set)
                                              (string-append "^" (substring set 1))
                                              set)
                                          "]")
                           #t))
                   (loop (+ i 1) (string-append out "\\[") wild))))
            ((member c '("." "+" "^" "$")) (loop (+ i 1) (string-append out "\\" c) wild))
            (else (loop (+ i 1) (string-append out c) wild))))))

(define (eshell--unescape text)
  (let loop ((i 0) (out ""))
    (let ((c (eshell--char text i)))
      (cond ((equal? c "") out)
            ((equal? c "\\") (loop (+ i 2) (string-append out (eshell--char text (+ i 1)))))
            (else (loop (+ i 1) (string-append out c)))))))

(define (eshell--entries directory regexp hidden)
  "Return the names in DIRECTORY that match REGEXP; names starting with a dot only if HIDDEN."
  (if (file-directory? directory)
      (filter (lambda (name)
                (and (not (member name '("." "..")))
                     (or hidden (not (string-prefix? "." name)))))
              (directory-files directory #f regexp))
      '()))

(define (eshell--tree base prefix)
  "Return PREFIX and the prefixes of all the directories below it, relative to BASE.
Symbolic links are not followed, because they may lead back to a directory above."
  (cons prefix
        (apply append '()
               (map (lambda (name)
                      (let ((path (string-append prefix name)))
                        (if (and (file-directory? (expand-file-name path base))
                                 (not (file-symlink-p (expand-file-name path base))))
                            (eshell--tree base (string-append path "/"))
                            '())))
                    (eshell--entries (expand-file-name (if (equal? prefix "") "." prefix) base) "" #f)))))

(define (eshell--glob pattern)
  "Return the file names that match PATTERN, relative to the current directory."
  (let* ((base (eshell--current-directory))
         (absolute (string-prefix? "/" pattern)))
    (let loop ((components (split-string (if absolute (substring pattern 1) pattern) "/"))
               (prefixes (list (if absolute "/" ""))))
      (if (null? components)
          prefixes
          (let* ((component (car components))
                 (last (null? (cdr components)))
                 (regexp (eshell--glob-regexp component))
                 (slash (if last "" "/")))
            (loop
             (cdr components)
             (apply
              append '()
              (map (lambda (prefix)
                     (let ((directory (expand-file-name (if (equal? prefix "") "." prefix) base)))
                       (cond ((and (equal? component "**") (not last)) (eshell--tree base prefix))
                             (regexp
                              (map (lambda (name) (string-append prefix name slash))
                                   (filter (lambda (name)
                                             (or last
                                                 (file-directory? (expand-file-name name directory))))
                                           (eshell--entries directory regexp
                                                            (string-prefix? "." component)))))
                             (else
                              (let ((name (eshell--unescape component)))
                                (if (or (not last) (file-exists? (expand-file-name name directory)))
                                    (list (string-append prefix name slash))
                                    '()))))))
                   prefixes))))))))

;;; コマンドを探す

(define (eshell--executable name)
  "Return the file that the command NAME runs, or #f."
  (define (runnable file)
    (and (file-exists? file) (not (file-directory? file)) file))
  (if (string-search "/" name)
      (runnable (expand-file-name name (eshell--directory)))
      (let ((path (assoc "PATH" eshell--variables)))
        (let loop ((directories (split-string (or (if path (cadr path) (getenv "PATH")) "") ":")))
          (cond ((null? directories) #f)
                ((runnable (expand-file-name name (car directories))))
                (else (loop (cdr directories))))))))

(define (eshell--function name)
  "Return the Lisp function or command named NAME, or #f."
  (condition-case e
      (let ((value (eval (string->symbol name))))
        (and (or (procedure? value) (commandp (string->symbol name))) value))
    (error #f)))

;;; 行を実行する

(define (eshell--status context)
  (or (eshell--get eshell--last-status (eshell--name context)) 0))

(define (eshell--set-status context status)
  (set! eshell--last-status (eshell--put eshell--last-status (eshell--name context) status)))

(define (eshell--message e)
  "Return the message of the error E."
  (if (and (pair? e) (eq? (car e) 'error) (pair? (cdr e)))
      (format "%s" (cadr e))
      (format "%S" e)))

(define (eshell--line line context done)
  "Run the commands of LINE, then call DONE.
CONTEXT says where the command runs and writes."
  (let ((tokens (condition-case e
                    (eshell--tokens line)
                  (error (eshell--error context (eshell--message e))
                         (eshell--set-status context 1)
                         '()))))
    (eshell--each (eshell--split-tokens tokens '(";" "\n" "&&" "||"))
                  (lambda (item next)
                    (let ((connector (car item))
                          (failed (not (= (eshell--status context) 0))))
                      (cond ((null? (cadr item)) (next))
                            ((and (equal? connector "&&") failed) (next))
                            ((and (equal? connector "||") (not failed)) (next))
                            (else (eshell--pipeline (cadr item) context next)))))
                  (lambda () (eshell--guarded context done)))))

(define (eshell--split-tokens tokens operators)
  "Split TOKENS at OPERATORS into a list of (OPERATOR-BEFORE TOKENS)."
  (let loop ((tokens tokens) (before #f) (part '()) (parts '()))
    (cond ((null? tokens)
           (reverse (cons (list before (reverse part)) parts)))
          ((and (eq? (car (car tokens)) 'op) (member (cadr (car tokens)) operators))
           (loop (cdr tokens) (cadr (car tokens)) '() (cons (list before (reverse part)) parts)))
          (else (loop (cdr tokens) before (cons (car tokens) part) parts)))))

(define (eshell--literal token)
  "Return the text of the word TOKEN if it has no quoting or expansion, else #f."
  (and (eq? (car token) 'word)
       (let loop ((parts (cadr token)) (out ""))
         (cond ((null? parts) out)
               ((eq? (car (car parts)) 'lit)
                (loop (cdr parts) (string-append out (cadr (car parts)))))
               (else #f)))))

(define (eshell--lisp-token? token)
  (and (eq? (car token) 'word)
       (pair? (cadr token))
       (null? (cdr (cadr token)))
       (eq? (car (car (cadr token))) 'lisp)
       (string-prefix? "(" (caddr token))))

(define (eshell--redirections tokens)
  "Split the TOKENS of a command into (WORDS REDIRECTIONS)."
  (let loop ((tokens tokens) (words '()) (redirections '()))
    (cond ((null? tokens) (list (reverse words) (reverse redirections)))
          ((not (eq? (car (car tokens)) 'op))
           (loop (cdr tokens) (cons (car tokens) words) redirections))
          ((equal? (cadr (car tokens)) "2>&1")
           (loop (cdr tokens) words (cons (list "2>&1" #f) redirections)))
          ((and (pair? (cdr tokens)) (not (eq? (car (cadr tokens)) 'op)))
           (loop (cddr tokens) words
                 (cons (list (cadr (car tokens)) (cadr tokens)) redirections)))
          (else (error "Missing redirection target")))))

(define (eshell--targets context redirections done)
  "Expand the targets of REDIRECTIONS: a file name or (buffer NAME).
CONTEXT says where the command runs and writes.
DONE is called at the end."
  (eshell--map redirections
               (lambda (redirection next)
                 (let ((token (cadr redirection)))
                   (cond ((not token) (next redirection))
                         ((eq? (car token) 'buffer) (next (list (car redirection) token)))
                         (else
                          (eshell--expand-word
                           context token
                           (lambda (words)
                             (next (list (car redirection) (string-join words " ")))))))))
               done))

;; 段は (種類 名前 引数 リダイレクト 変数の代入 字句)

(define (eshell--command-kind context token name)
  "Return how the command NAME, written as TOKEN, is run.
CONTEXT says where the command runs and writes."
  (let ((literal (eshell--literal token)))
    (cond ((and literal (> (string-length literal) 1) (string-prefix? "*" literal)) 'external)
          ((and literal (assoc literal eshell--aliases) (not (member literal (caddr context))))
           'alias)
          ((member name eshell--builtins) 'builtin)
          ((eshell--executable name) 'external)
          ((eshell--function name) 'function)
          (else 'unknown))))

(define (eshell--stage context tokens done)
  "Expand the TOKENS of one command of a pipeline, and call DONE with it.
CONTEXT says where the command runs and writes."
  (let* ((split (eshell--redirections tokens))
         (words (car split)))
    (eshell--targets
     context (cadr split)
     (lambda (redirections)
       (define (stage kind name arguments assignments)
         (done (list kind name arguments redirections assignments words)))
       (define (assignment? token)
         (and (eq? (car token) 'word)
              (string-match "^[A-Za-z_][A-Za-z0-9_]*=" (caddr token))))
       (let loop ((rest words) (assignments '()))
         (cond ((and (pair? rest) (assignment? (car rest)))
                (loop (cdr rest) (cons (car rest) assignments)))
               (else
                (eshell--map
                 (reverse assignments)
                 (lambda (token next)
                   (eshell--expand-word
                    context token
                    (lambda (expanded)
                      (let* ((text (string-join expanded " "))
                             (at (string-search "=" text)))
                        (next (list (substring text 0 at) (substring text (+ at 1))))))))
                 (lambda (values)
                   (cond ((null? rest) (stage 'assign "" '() values))
                         ((eq? (car (car rest)) 'block) (stage 'block "" (cdr (car rest)) values))
                         ((eshell--lisp-token? (car rest))
                          (stage 'form (caddr (car rest)) '() values))
                         ((member (eshell--literal (car rest)) eshell--control)
                          (set! words rest)
                          (stage 'control (eshell--literal (car rest)) '() values))
                         ((eq? (car (car rest)) 'buffer) (error "Unexpected buffer"))
                         (else
                          (eshell--expand
                           context rest
                           (lambda (argv)
                             (if (null? argv)
                                 (stage 'assign "" '() values)
                                 (let* ((token (car rest))
                                        (kind (eshell--command-kind context token (car argv)))
                                        (literal (eshell--literal token))
                                        (name (if (and (eq? kind 'external) literal
                                                       (string-prefix? "*" literal))
                                                  (substring (car argv) 1)
                                                  (car argv))))
                                   (stage kind name (cdr argv) values))))))))))))))))

(define (eshell--pipeline tokens context done)
  "Run the commands of TOKENS, connected by `|', then call DONE.
CONTEXT says where the command runs and writes."
  (let ((finished #f))
    (define (finish)
      (set! finished #t)
      (done))
    (define (fail e)
      (eshell--error context (eshell--message e))
      (unless finished
        (eshell--set-status context 1)
        (finish)))
    (define (guard thunk)
      (condition-case e
          (thunk)
        (error (fail e))))
    (let ((context (list (car context) (cadr context) (caddr context) (list-ref context 3) guard)))
      (guard
       (lambda ()
         (eshell--map (map cadr (eshell--split-tokens tokens '("|")))
                      (lambda (command next) (eshell--stage context command next))
                      (lambda (stages)
                        (let ((arguments (caddr (car (reverse stages)))))
                          (when (pair? arguments)
                            (set! eshell--last-argument
                                  (eshell--put eshell--last-argument (eshell--name context)
                                               (car (reverse arguments))))))
                        (unless (eshell--visual context stages finish)
                          (eshell--stages context stages #f finish)))))))))

(define (eshell--visual context stages done)
  "Run `man' or `diff' of two files in its own buffer, if STAGES is only that; else return #f.
CONTEXT says where the command runs and writes.
DONE is called at the end."
  (and (not (car context))
       (null? (cdr stages))
       (null? (list-ref (car stages) 3))
       (eq? (car (car stages)) 'external)
       ;; `*man' と `*diff' は, そのまま外部のコマンドにする
       (equal? (cadr (car stages)) (eshell--literal (car (list-ref (car stages) 5))))
       (let ((name (cadr (car stages)))
             (arguments (caddr (car stages))))
         (cond ((and (equal? name "man") (= (length arguments) 1))
                (eshell--lisp context (lambda () (man (car arguments)) #f) done)
                #t)
               ((and (equal? name "diff") (= (length arguments) 2)
                     (not (string-prefix? "-" (car arguments))))
                (eshell--lisp context
                              (lambda () (diff (car arguments) (cadr arguments)) #f)
                              done)
                #t)
               (else #f)))))

(define (eshell--output-redirection redirections)
  "Return the last of REDIRECTIONS that says where the standard output goes, or #f."
  (let ((found (filter (lambda (r) (member (car r) '(">" ">>" ">>>" "&>"))) redirections)))
    (and (pair? found) (car (reverse found)))))

(define (eshell--deliver context redirection text)
  "Write TEXT to the target of REDIRECTION.
CONTEXT says where the command runs and writes."
  (let ((operator (car redirection))
        (target (cadr redirection)))
    (cond ((pair? target)
           (with-current-buffer (get-buffer-create (cadr target))
             (cond ((member operator '(">" "&>"))
                    (delete-region (point-min) (point-max))
                    (insert text))
                   ((equal? operator ">>")
                    (goto-char (point-max))
                    (insert text))
                   (else (insert text)))))
          ((equal? target "/dev/null") #f)
          (else
           (condition-case e
               (let ((file (expand-file-name target (eshell--current-directory))))
                 (if (member operator '(">" "&>"))
                     (write-file-string file text)
                     ;; 前の中身は読まない (UTF-8 でないファイルにも足せるように)
                     (append-file-string file text)))
             (error (eshell--error context (eshell--message e))
                    (eshell--set-status context 1)))))))

(define (eshell--stages context stages input done)
  "Run STAGES, giving INPUT (a string or #f) to the first one.
CONTEXT says where the command runs and writes.
DONE is called at the end."
  (cond ((null? stages) (done))
        ((eq? (car (car stages)) 'external)
         (let loop ((rest (cdr stages)) (run (list (car stages))))
           (if (and (pair? rest) (eq? (car (car rest)) 'external))
               (loop (cdr rest) (cons (car rest) run))
               (eshell--external context (reverse run) input rest done))))
        (else
         (let* ((stage (car stages))
                (more (pair? (cdr stages)))
                (redirection (eshell--output-redirection (list-ref stage 3)))
                (collect (or more redirection))
                (output ""))
           (eshell--internal
            (if collect
                (eshell--derive context
                                (lambda (text) (set! output (string-append output text)))
                                (cadr context) (caddr context))
                context)
            stage
            (lambda ()
              (when redirection (eshell--deliver context redirection output))
              (eshell--stages context (cdr stages) (and more (if redirection "" output)) done)))))))

(define (eshell--script context stages input-file output-file)
  "Return the script of the system shell that runs the external commands STAGES.
CONTEXT says where the command runs and writes.
INPUT-FILE is the file of the input, or #f.
OUTPUT-FILE is the file for the output, or #f."
  (define (assignment a)
    (string-append (car a) "=" (shell-quote-argument (cadr a))))
  (define (redirection r)
    (let ((operator (car r))
          (target (cadr r)))
      (cond ((not target) operator)
            ((pair? target)
             (cond ((equal? operator "&>") "2>&1")
                   ((member operator '(">" ">>" ">>>")) "")
                   (else (error "Only the output can go to a buffer"))))
            ((equal? operator "&>") (string-append "> " (shell-quote-argument target) " 2>&1"))
            (else (string-append (if (equal? operator ">>>") ">>" operator)
                                 " " (shell-quote-argument target))))))
  (string-append
   (apply string-append
          (map (lambda (v)
                 (if (cadr v)
                     (string-append "export " (assignment v) "\n")
                     (string-append "unset " (car v) "\n")))
               (reverse eshell--variables)))
   (string-join
    (let loop ((rest stages) (first #t))
      (if (null? rest)
          '()
          (let ((stage (car rest)))
            (cons (string-join
                   (append (map assignment (list-ref stage 4))
                           (map shell-quote-argument (cons (cadr stage) (caddr stage)))
                           (if (and first input-file)
                               (list (string-append "< " (shell-quote-argument input-file)))
                               '())
                           (if (and (null? (cdr rest)) output-file)
                               (list (string-append "> " (shell-quote-argument output-file)))
                               '())
                           (map redirection (list-ref stage 3)))
                   " ")
                  (loop (cdr rest) #f)))))
    " | ")))

(define (eshell--external context stages input rest done)
  "Run the external commands STAGES with INPUT, then the commands REST of the pipeline.
CONTEXT says where the command runs and writes.
DONE is called at the end."
  (let* ((name (eshell--name context))
         (redirection (eshell--output-redirection (list-ref (car (reverse stages)) 3)))
         (to-buffer (and redirection (pair? (cadr redirection))))
         (capture (or (pair? rest) to-buffer (and (car context) (not redirection))))
         (input-file (and input (make-temp-file "eshell-in")))
         (output-file (and capture (make-temp-file "eshell-out"))))
    (define (finish status)
      (eshell--set-status context status)
      (let ((output (if output-file (read-file-string output-file) "")))
        (when input-file (delete-file input-file))
        (when output-file (delete-file output-file))
        (cond (to-buffer (eshell--deliver context redirection output))
              ((and capture (null? rest)) (eshell--write context output)))
        (eshell--stages context rest (and (pair? rest) (if to-buffer "" output)) done)))
    (when input-file (write-file-string input-file input))
    (eshell--in
     name
     (lambda ()
       (condition-case e
           (begin
             (eshell--start (expand-file-name (eshell--directory))
                            (eshell--script context stages input-file output-file))
             (shell--set-mark (eshell--input-mark))
             (set! eshell--continuations
                   (eshell--put eshell--continuations name
                                (lambda (status)
                                  (eshell--guarded context (lambda () (finish status)))))))
         (error (eshell--error context (eshell--message e))
                (finish 1)))))))

(define (eshell--number-or-string text)
  (if (string-match "^-?[0-9]+\\(\\.[0-9]+\\)?$" text)
      (string->number text)
      text))

(define (eshell--lisp context thunk done)
  "Call THUNK, show its value or its error, then call DONE.
CONTEXT says where the command runs and writes."
  (let* ((result (condition-case e
                     (list #t (thunk))
                   (error (list #f e))))
         (value (cadr result)))
    (cond ((not (car result))
           (eshell--error context (eshell--message value))
           (eshell--set-status context 1))
          (else
           (eshell--set-status context 0)
           ;; 値の無い式 (`(if #f #f)` など) は "nil" になる
           (cond ((string? value) (eshell--write-line context value))
                 ((and value (not (equal? (format "%S" value) "nil")))
                  (eshell--write-line context (format "%S" value))))))
    (done)))

(define (eshell--internal context stage done)
  "Run the command STAGE that is not an external one, then call DONE.
CONTEXT says where the command runs and writes."
  (let ((kind (car stage))
        (name (cadr stage))
        (arguments (caddr stage)))
    (eshell--in-or-else
     (eshell--name context)
     (lambda ()
       (cond ((eq? kind 'assign)
              (for-each (lambda (a)
                          (set! eshell--variables (eshell--put eshell--variables (car a) (cadr a))))
                        (list-ref stage 4))
              (eshell--set-status context 0)
              (done))
             ((eq? kind 'block) (eshell--line (car arguments) context done))
             ((eq? kind 'form)
              (eshell--lisp context (lambda () (eval (read name))) done))
             ((eq? kind 'function)
              (eshell--lisp context
                            (lambda ()
                              (apply (eshell--function name)
                                     (map eshell--number-or-string arguments)))
                            done))
             ((eq? kind 'alias)
              (eshell--line (eshell--get eshell--aliases name)
                            (eshell--derive context (car context) arguments
                                            (cons name (caddr context)))
                            done))
             ((eq? kind 'control) (eshell--run-control context name (list-ref stage 5) done))
             ((eq? kind 'builtin)
              (condition-case e
                  (eshell--builtin context name arguments done)
                (error (eshell--error context (eshell--message e))
                       (eshell--set-status context 1)
                       (done))))
             (else
              (eshell--error context (format "%s: command not found" name))
              (eshell--set-status context 127)
              (done))))
     done)))

(define (eshell--in-or-else name thunk done)
  "Call THUNK in the buffer NAME, or DONE if the buffer has been killed."
  (if (member name (buffer-list))
      (eshell--in name thunk)
      (done)))

;;; 繰り返しと条件

(define (eshell--condition context token done)
  "Call DONE with #t if the condition TOKEN, a {command} or a Lisp form, holds.
CONTEXT says where the command runs and writes."
  (cond ((eq? (car token) 'block)
         (eshell--line (cadr token) context
                       (lambda () (done (= (eshell--status context) 0)))))
        ((eshell--lisp-token? token)
         (let ((value (eval (read (caddr token)))))
           (done (and value (not (equal? (format "%S" value) "nil"))))))
        (else (error "A condition is {command} or (lisp)"))))

(define (eshell--body context token done)
  (if (eq? (car token) 'block)
      (eshell--line (cadr token) context done)
      (begin (eshell--error context "The body is {commands}")
             (eshell--set-status context 1)
             (done))))

(define (eshell--repeat iteration done)
  "Call ITERATION with a procedure that repeats it, and one that ends the loop by calling DONE."
  (let loop ()
    (let ((waiting #f) (again #f))
      (iteration (lambda () (if waiting (loop) (set! again #t)))
                 done)
      (if again
          (loop)
          (set! waiting #t)))))

(define (eshell--run-control context name words done)
  "Run `for', `if', `unless', `while' or `until', whose tokens are WORDS.
CONTEXT says where the command runs and writes.
DONE is called at the end.
NAME is the command."
  (define (fail text)
    (eshell--error context text)
    (eshell--set-status context 1)
    (done))
  (define (run)
    (eshell--set-status context 0)
    (cond ((equal? name "for")
           (if (and (>= (length words) 4) (equal? (eshell--literal (caddr words)) "in"))
               (let* ((variable (eshell--literal (cadr words)))
                      (old (assoc variable eshell--variables))
                      (body (car (reverse words))))
                 (eshell--expand
                  context (reverse (cdr (reverse (cdr (cddr words)))))
                  (lambda (items)
                    (eshell--each
                     items
                     (lambda (item next)
                       (set! eshell--variables (eshell--put eshell--variables variable item))
                       (eshell--body context body next))
                     (lambda ()
                       (set! eshell--variables (eshell--remove eshell--variables variable))
                       (when old (set! eshell--variables (cons old eshell--variables)))
                       (done))))))
               (fail "for: usage: for NAME in WORDS... {COMMANDS}")))
          ((< (length words) 3) (fail (format "%s: usage: %s {CONDITION} {COMMANDS}" name name)))
          ((member name '("if" "unless"))
           (eshell--condition
            context (cadr words)
            (lambda (holds)
              (cond ((eq? holds (equal? name "if")) (eshell--body context (caddr words) done))
                    ((pair? (cdr (cddr words)))
                     (eshell--set-status context 0)
                     (eshell--body context (cadr (cddr words)) done))
                    (else (eshell--set-status context 0) (done))))))
          (else
           (eshell--repeat
            (lambda (next end)
              (eshell--condition
               context (cadr words)
               (lambda (holds)
                 (if (eq? holds (equal? name "while"))
                     (eshell--body context (caddr words) next)
                     (begin (eshell--set-status context 0) (end))))))
            done))))
  (condition-case e
      (run)
    (error (fail (eshell--message e)))))

;;; 組み込みのコマンド

(define (eshell--cd context arguments)
  "Change the directory as `cd' with ARGUMENTS does.  Return the exit status.
CONTEXT says where the command runs and writes."
  (let* ((name (eshell--name context))
         (current (eshell--current-directory))
         (ring (or (eshell--get eshell--previous-directories name) '()))
         (argument (if (pair? arguments) (car arguments) "~"))
         (number (cond ((equal? argument "-") 1)
                       ((string-match "^-[0-9]+$" argument) (string->number (substring argument 1)))
                       (else #f))))
    (cond ((and (pair? arguments) (pair? (cdr arguments)))
           (eshell--error context "cd: too many arguments")
           1)
          ((equal? argument "=")
           (let loop ((rest ring) (n 1))
             (when (pair? rest)
               (eshell--write-line context (format "%s: %s" n (eshell--abbreviate (car rest))))
               (loop (cdr rest) (+ n 1))))
           0)
          (else
           (let ((directory (if number
                                (and (> number 0) (<= number (length ring))
                                     (list-ref ring (- number 1)))
                                (expand-file-name argument current))))
             (cond ((not (and directory (file-directory? directory)))
                    (eshell--error context (format "cd: no such directory: %s" argument))
                    1)
                   (else
                    (set! eshell--previous-directories
                          (eshell--put eshell--previous-directories name
                                       (cons current (filter (lambda (d) (not (equal? d current)))
                                                             ring))))
                    (set-buffer-directory directory)
                    0)))))))

(define (eshell--describe name)
  "Return what the command NAME runs, or #f."
  (cond ((assoc name eshell--aliases)
         (format "%s is an alias for %s" name (eshell--get eshell--aliases name)))
        ((member name eshell--builtins) (format "%s is a built-in command" name))
        ((member name eshell--control) (format "%s is a built-in command" name))
        ((eshell--executable name))
        ((eshell--function name) (format "%s is a Lisp function" name))
        (else #f)))

(define (eshell--set-variable name value)
  (set! eshell--variables (eshell--put eshell--variables name value)))

(define (eshell--export context arguments)
  (if (null? arguments)
      (for-each (lambda (v)
                  (when (cadr v)
                    (eshell--write-line context (string-append (car v) "=" (cadr v)))))
                (reverse eshell--variables))
      (for-each (lambda (argument)
                  (let ((at (string-search "=" argument)))
                    (if at
                        (eshell--set-variable (substring argument 0 at) (substring argument (+ at 1)))
                        (eshell--set-variable argument (eshell--lookup context argument)))))
                arguments)))

(define (eshell--alias context arguments)
  (cond ((null? arguments)
         (for-each (lambda (a) (eshell--write-line context (format "alias %s %s" (car a) (cadr a))))
                   (reverse eshell--aliases)))
        (else
         (set! eshell--aliases
               (if (null? (cdr arguments))
                   (eshell--remove eshell--aliases (car arguments))
                   (eshell--put eshell--aliases (car arguments) (string-join (cdr arguments) " "))))
         (eshell--save-aliases))))

(define (eshell--source context arguments done)
  "Run the lines of the file that is the first of ARGUMENTS, with the rest as arguments.
CONTEXT says where the command runs and writes.
DONE is called at the end."
  (let* ((file (and (pair? arguments)
                    (expand-file-name (car arguments) (eshell--current-directory))))
         (text (and file (file-exists? file) (read-file-string file))))
    (cond (text
           (let ((inner (eshell--derive context (car context) (cdr arguments) (caddr context))))
             (eshell--set-status context 0)
             (eshell--each (split-string text "\n")
                           (lambda (line next) (eshell--line line inner next))
                           done)))
          (else
           (eshell--error context
                          (if file
                              (format "source: no such file: %s" (car arguments))
                              "source: usage: source FILE [ARGUMENTS...]"))
           (eshell--set-status context 1)
           (done)))))

(define (eshell--history context arguments)
  (let* ((all (reverse eshell-input-history))
         (count (if (pair? arguments) (string->number (car arguments)) #f))
         (skip (if count (max 0 (- (length all) count)) 0)))
    (let loop ((rest all) (n 1))
      (when (pair? rest)
        (when (> n skip)
          (eshell--write-line context (format "%s  %s" n (car rest))))
        (loop (cdr rest) (+ n 1))))))

(define (eshell--newlines n)
  (if (<= n 0) "" (string-append "\n" (eshell--newlines (- n 1)))))

(define (eshell--clear context)
  "Scroll the output away, leaving it above the window.
CONTEXT says where the command runs and writes."
  (eshell--emit (eshell--newlines (window-body-height)))
  (set! eshell--recenter (eshell--name context)))

(define (eshell--clear-scrollback)
  "Delete everything before the current line."
  (goto-char (marker-position (eshell--input-mark)))
  (delete-region (point-min) (line-beginning-position))
  (goto-char (point-max)))

(define (eshell--builtin context name arguments done)
  "Run the built-in command NAME with ARGUMENTS, then call DONE.
CONTEXT says where the command runs and writes."
  (define (finish status)
    (eshell--set-status context status)
    (done))
  (define (ok) (finish 0))
  (cond ((member name '("." "source")) (eshell--source context arguments done))
        ((equal? name "cd") (finish (eshell--cd context arguments)))
        ((equal? name "pwd") (eshell--write-line context (eshell--current-directory)) (ok))
        ((equal? name "echo")
         (if (and (pair? arguments) (equal? (car arguments) "-n"))
             (eshell--write context (string-join (cdr arguments) " "))
             (eshell--write-line context (string-join arguments " ")))
         (ok))
        ((equal? name "printnl")
         (for-each (lambda (a) (eshell--write-line context a)) arguments)
         (ok))
        ((equal? name "listify")
         (eshell--write-line context (format "%S" arguments))
         (ok))
        ((equal? name "clear") (eshell--clear context) (ok))
        ((equal? name "clear-scrollback") (eshell--clear-scrollback) (ok))
        ((equal? name "history") (eshell--history context arguments) (ok))
        ((equal? name "which")
         (finish (let loop ((rest arguments) (status 0))
                   (if (null? rest)
                       status
                       (let ((found (eshell--describe (car rest))))
                         (eshell--write-line context
                                             (or found (format "which: no %s in PATH" (car rest))))
                         (loop (cdr rest) (if found status 1)))))))
        ((equal? name "alias") (eshell--alias context arguments) (ok))
        ((equal? name "unalias")
         (for-each (lambda (a) (set! eshell--aliases (eshell--remove eshell--aliases a))) arguments)
         (eshell--save-aliases)
         (ok))
        ((equal? name "export") (eshell--export context arguments) (ok))
        ((equal? name "setenv")
         (if (pair? arguments)
             (eshell--set-variable (car arguments) (string-join (cdr arguments) " ")))
         (ok))
        ((equal? name "unset")
         (for-each (lambda (a) (eshell--set-variable a #f)) arguments)
         (ok))
        ((equal? name "addpath")
         (let ((path (eshell--lookup context "PATH")))
           (if (null? arguments)
               (for-each (lambda (d) (eshell--write-line context d)) (split-string path ":"))
               (eshell--set-variable
                "PATH"
                (string-join (append (map (lambda (d)
                                            (expand-file-name d (eshell--current-directory)))
                                          arguments)
                                     (list path))
                             ":")))
           (ok)))
        (else (kill-buffer (buffer-name)) (done))))

;;; 履歴と別名の保存

(define eshell-aliases-file-name "eshell-aliases"
  "File that keeps the Eshell aliases, relative to `user-emacs-directory'; #f means not to save them.")

(define eshell--recenter #f)

(define (eshell--save file lines)
  "Write LINES to FILE in `user-emacs-directory', unless FILE is #f."
  (when file
    (condition-case e
        (let ((path (expand-file-name file user-emacs-directory)))
          (unless (file-directory? (file-name-directory path))
            (make-directory (file-name-directory path)))
          (write-file-string path (apply string-append
                                         (map (lambda (l) (string-append l "\n")) lines))))
      (error (message "%s" (eshell--message e))))))

(define (eshell--saved file)
  "Return the lines of FILE in `user-emacs-directory'."
  (let ((path (and file (expand-file-name file user-emacs-directory))))
    (if (and path (file-exists? path))
        (filter (lambda (line) (not (equal? line ""))) (split-string (read-file-string path) "\n"))
        '())))

(define (eshell--load)
  "Read the saved history and aliases, once."
  (unless eshell--history-loaded
    (set! eshell--history-loaded #t)
    (set! eshell-input-history
          (append eshell-input-history (reverse (eshell--saved eshell-history-file-name))))
    (for-each (lambda (line)
                (let ((at (string-search " " line)))
                  (when (and at (not (assoc (substring line 0 at) eshell--aliases)))
                    (set! eshell--aliases
                          (eshell--put eshell--aliases (substring line 0 at)
                                       (substring line (+ at 1)))))))
              (eshell--saved eshell-aliases-file-name))))

(define (eshell--save-aliases)
  (eshell--save eshell-aliases-file-name
                (map (lambda (a) (string-append (car a) " " (cadr a))) (reverse eshell--aliases))))

(define (eshell--add-history line)
  (set! eshell-input-history (cons line eshell-input-history))
  (when (> (length eshell-input-history) eshell-history-size)
    (set! eshell-input-history
          (let loop ((rest eshell-input-history) (n eshell-history-size))
            (if (= n 0) '() (cons (car rest) (loop (cdr rest) (- n 1)))))))
  (eshell--save eshell-history-file-name (reverse eshell-input-history)))

;;; 履歴の展開 (`!!` など)

(define (eshell--find-history predicate)
  (let loop ((rest eshell-input-history))
    (cond ((null? rest) #f)
          ((predicate (car rest)) (car rest))
          (else (loop (cdr rest))))))

(define (eshell--event name)
  "Return the history line that the event NAME (the text after `!') stands for, or #f."
  (let ((count (length eshell-input-history)))
    (cond ((equal? name "!") (and (> count 0) (car eshell-input-history)))
          ((equal? name "$")
           (and (> count 0)
                (let ((tokens (filter (lambda (token) (eq? (car token) 'word))
                                      (eshell--tokens (car eshell-input-history)))))
                  (and (pair? tokens) (caddr (car (reverse tokens)))))))
          ((string-match "^-[0-9]+$" name)
           (let ((n (string->number (substring name 1))))
             (and (> n 0) (<= n count) (list-ref eshell-input-history (- n 1)))))
          ((string-match "^[0-9]+$" name)
           (let ((n (string->number name)))
             (and (> n 0) (<= n count) (list-ref eshell-input-history (- count n)))))
          (else (eshell--find-history (lambda (line) (string-prefix? name line)))))))

(define (eshell--expand-history line)
  "Return LINE with the history events replaced."
  (if (string-prefix? "(" (string-trim line))
      line
      (let loop ((i 0) (out "") (quoted #f))
        (let ((c (eshell--char line i))
              (next (eshell--char line (+ i 1))))
          (cond ((equal? c "") out)
                ((and (equal? c "\\") (not quoted))
                 (loop (+ i 2) (string-append out c next) quoted))
                ((equal? c "'") (loop (+ i 1) (string-append out c) (not quoted)))
                ((and (equal? c "!") (not quoted)
                      (string-match "^[!$0-9A-Za-z_./-]" next))
                 (let* ((end (cond ((member next '("!" "$")) (+ i 2))
                                   (else (let find ((j (+ i 2)))
                                           (if (member (eshell--char line j)
                                                       '("" " " "\t" ";" "|" "&" "\"" "'"))
                                               j
                                               (find (+ j 1)))))))
                        (event (eshell--event (substring line (+ i 1) end))))
                   (unless event
                     (error (format "%s: event not found" (substring line i end))))
                   (loop end (string-append out event) quoted)))
                (else (loop (+ i 1) (string-append out c) quoted)))))))

;;; 入力と出力

(define (eshell--prompt)
  (eshell--emit (string-append (eshell--abbreviate (eshell--current-directory)) " $ "))
  (when (equal? eshell--recenter (buffer-name))
    (set! eshell--recenter #f)
    (recenter 0)))

(define (eshell--input)
  (buffer-substring (marker-position (eshell--input-mark)) (point-max)))

(define (eshell--replace-input text)
  (delete-region (marker-position (eshell--input-mark)) (point-max))
  (goto-char (point-max))
  (insert text))

(define (eshell--insert-output output exited status)
  "Insert OUTPUT of the running command before the input.
EXITED means that it has finished, with the exit status STATUS."
  (let* ((mark (eshell--input-mark))
         (start (marker-position mark))
         (point (point)))
    (goto-char start)
    (insert output)
    (marker-set mark (+ start (string-length output)))
    (goto-char (if (>= point start) (+ point (string-length output)) point))
    (when exited
      (let* ((name (buffer-name))
             (cell (eshell--cell name))
             (continuation (eshell--get eshell--continuations name))
             (input (buffer-substring (marker-position mark) (point-max))))
        (set! eshell--continuations (eshell--remove eshell--continuations name))
        ;; 打ちかけの文字は, 次のプロンプトのあとに戻す
        (delete-region (marker-position mark) (point-max))
        (goto-char (point-max))
        (when continuation
          (continuation (or status 0)))
        ;; 残りの行で, 別のバッファに移ったり, このバッファを消したりする
        (eshell--in (cell) (lambda ()
                             (goto-char (point-max))
                             (insert input)))))))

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
  (if (shell--mark)
      (let ((line (eshell--input)))
        (insert "\n")
        (marker-set (eshell--input-mark) (point-max))
        (shell--send-text (string-append line "\n")))
      (eshell--submit (eshell--input)))
  #f)

(define (eshell--submit input)
  "Run the line INPUT that was entered at the prompt."
  (let* ((name (buffer-name))
         (context (eshell--context #f '() '() name))
         (line (condition-case e
                   (eshell--expand-history input)
                 (error (list (eshell--message e))))))
    (when (and (string? line) (not (equal? line input)))
      (eshell--replace-input line))
    (insert "\n")
    (marker-set (eshell--input-mark) (point-max))
    (set! eshell--output-starts (eshell--put eshell--output-starts name (point-max)))
    (set! eshell--history-index -1)
    (cond ((not (string? line))
           (eshell--error context (car line))
           (eshell--prompt))
          (else
           (unless (equal? (string-trim line) "")
             (eshell--add-history line))
           (eshell--line line context
                         (lambda () (eshell--in (eshell--name context) eshell--prompt)))))))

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

(define (eshell--search-history args prompt step)
  "Replace the input with the next history line that matches, going by STEP.
ARGS is optionally the regexp.
PROMPT asks for the regexp."
  (let* ((typed (if (pair? args) (car args) (read-string prompt)))
         (regexp (if (equal? typed "") eshell--search typed)))
    (set! eshell--search regexp)
    (let loop ((i (+ eshell--history-index step)))
      (cond ((or (< i 0) (>= i (length eshell-input-history))) (message "Not found"))
            ((string-match regexp (list-ref eshell-input-history i))
             (set! eshell--history-index i)
             (eshell--replace-input (list-ref eshell-input-history i)))
            (else (loop (+ i step)))))))

(define-command (eshell-previous-matching-input . args)
  "Replace the input with the previous line of the history that matches a regexp.
ARGS is optionally the regexp."
  (eshell--search-history args "Previous input matching (regexp): " 1)
  #f)

(define-command (eshell-next-matching-input . args)
  "Replace the input with the next line of the history that matches a regexp.
ARGS is optionally the regexp."
  (eshell--search-history args "Next input matching (regexp): " -1)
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

;;; プロンプトの移動と, 出力

(define (eshell--prompt-line?)
  "Non-nil if the current line starts with a prompt."
  (string-match eshell-prompt-regexp
                (buffer-substring (line-beginning-position) (line-end-position))))

(define (eshell--move-prompt step)
  "Go to the input of the next prompt line in the direction STEP, if there is one."
  (let ((origin (point)))
    (let loop ()
      (let ((before (line-beginning-position)))
        (forward-line step)
        (beginning-of-line)
        (cond ((= (line-beginning-position) before)
               (goto-char origin)
               (message "No more prompts"))
              ((eshell--prompt-line?) (goto-char (+ (point) (match-end 0))))
              (else (loop)))))))

(define-command (eshell-previous-prompt . args)
  "Move to the previous prompt.
ARGS is ignored."
  (eshell--move-prompt -1)
  #f)

(define-command (eshell-next-prompt . args)
  "Move to the next prompt.
ARGS is ignored."
  (eshell--move-prompt 1)
  #f)

(define-command (eshell-show-output . args)
  "Move to the start of the output of the last command.
ARGS is ignored."
  (let ((start (eshell--get eshell--output-starts (buffer-name))))
    (when start
      (goto-char (min start (point-max)))))
  #f)

(define-command (eshell-delete-output . args)
  "Delete the output of the last command.
ARGS is ignored."
  (let ((start (eshell--get eshell--output-starts (buffer-name)))
        (mark (eshell--input-mark)))
    (unless (shell--mark)
      (goto-char (marker-position mark))
      (let ((end (line-beginning-position)))
        (when (and start (< start end))
          (delete-region start end)
          (goto-char start)
          (insert "*** output flushed ***\n")))
      (goto-char (point-max))))
  #f)

(define-command (eshell-clear-scrollback . args)
  "Delete the text before the prompt.
ARGS is ignored."
  (eshell--clear-scrollback)
  #f)

;;; 補完

(define (eshell--word-start)
  "Return the position where the word before point starts."
  (let ((start (marker-position (eshell--input-mark))))
    (let loop ((i (point)))
      (cond ((<= i start) i)
            ((and (member (buffer-substring (- i 1) i) '(" " "\t" "|" ";" "&" "<" ">" "{" "}"))
                  (not (and (> (- i 1) start) (equal? (buffer-substring (- i 2) (- i 1)) "\\"))))
             i)
            (else (loop (- i 1)))))))

(define (eshell--quote-name name)
  "Return the file NAME with the special characters escaped."
  (let loop ((i 0) (out ""))
    (let ((c (eshell--char name i)))
      (cond ((equal? c "") out)
            ((member c '(" " "\t" "|" ";" "&" "<" ">" "'" "\"" "\\" "$" "*" "?"))
             (loop (+ i 1) (string-append out "\\" c)))
            (else (loop (+ i 1) (string-append out c)))))))

(define (eshell--file-candidates word)
  "Return the file names that may complete WORD."
  (let* ((slash (let loop ((i (- (string-length word) 1)))
                  (cond ((< i 0) #f)
                        ((equal? (eshell--char word i) "/") (+ i 1))
                        (else (loop (- i 1))))))
         (prefix (if slash (substring word 0 slash) ""))
         (base (eshell--unescape (substring word (string-length prefix))))
         (directory (expand-file-name (if (equal? prefix "") "." (eshell--unescape prefix))
                                      (eshell--current-directory))))
    (map (lambda (name)
           (string-append prefix (eshell--quote-name name)
                          (if (file-directory? (expand-file-name name directory)) "/" "")))
         (filter (lambda (name) (string-prefix? base name))
                 (eshell--entries directory "" (string-prefix? "." base))))))

(define (eshell--command-candidates)
  (append eshell--builtins eshell--control (map car eshell--aliases)
          (apply append '()
                 (map (lambda (directory) (eshell--entries directory "" #f))
                      (split-string (eshell--lookup (eshell--context #f '() '() (buffer-name)) "PATH")
                                    ":")))))

(define (eshell--candidates start word)
  "Return the candidates that complete WORD, which starts at START."
  (let ((before (string-trim (buffer-substring (marker-position (eshell--input-mark)) start))))
    (cond ((string-prefix? "$" word)
           (map (lambda (name) (string-append "$" name))
                (append '("HOME" "PATH" "PWD" "SHELL" "USER") (map car eshell--variables))))
          ((and (or (equal? before "") (string-match "[|;&{]$" before))
                (not (string-search "/" word)))
           (eshell--command-candidates))
          (else (eshell--file-candidates word)))))

(define-command (eshell-complete . args)
  "Complete the command name, variable or file name before point.
ARGS is ignored."
  (let* ((end (point))
         (start (eshell--word-start))
         (word (buffer-substring start end))
         (matches (completion--dedupe
                   (filter (lambda (c) (string-prefix? word c)) (eshell--candidates start word)))))
    (when (and (completion-in-region start end matches)
               (pair? matches)
               (null? (cdr matches))
               (not (string-suffix? "/" (car matches))))
      (insert " ")))
  #f)

(define (eshell--setup-keys)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("RET" eshell-send-input) ("TAB" eshell-complete)
              ("M-p" eshell-previous-input) ("M-n" eshell-next-input)
              ("M-r" eshell-previous-matching-input) ("M-s" eshell-next-matching-input)
              ("C-a" eshell-beginning-of-line) ("C-c C-a" eshell-beginning-of-line)
              ("C-c C-p" eshell-previous-prompt) ("C-c C-n" eshell-next-prompt)
              ("C-c C-r" eshell-show-output) ("C-c C-o" eshell-delete-output)
              ("C-c M-o" eshell-clear-scrollback) ("C-c C-c" shell-interrupt)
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
    (eshell--load)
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

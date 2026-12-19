;;; dired-aux.scm --- more Dired commands -*- scheme -*-

;; Emacs の dired-aux.el のうち, よく使うコマンド: リンク (H, S, Y), 属性 (M, G, O, T), シェルのコマンド (!, X, &),
;; diff (=), ファイルの種類 (y), 並べ替え (s), マークの操作 (* N, * c, % g). `lisp/dired.scm` の後に読む.
;; 外のコマンド (ln, chmod, chgrp, chown, touch, file, diff) は `call-shell-command` で動かす.
;; 入れないもの: サブディレクトリを足す (i, $, C-M-n ...), 圧縮 (Z, c), Emacs Lisp / Info / man / 印刷 (B, L, I, N, P),
;; 中身の検索と置換 (A, Q), 外のアプリ (E, W), `% C` など.

(define (dired-aux--run command)
  "Run the shell COMMAND in the directory of the Dired buffer.  Return (STATUS OUTPUT)."
  (call-shell-command command #f (dired--directory)))

(define (dired-aux--quote-names names)
  "Return the file NAMES, quoted, joined by spaces."
  (string-join (map shell-quote-argument names) " "))

(define (dired-aux--fail command result)
  "Signal an error for COMMAND, whose RESULT is (STATUS OUTPUT) with a status other than 0."
  (let ((text (string-trim (cadr result))))
    (error "%s: %s" command (if (equal? text "") (format "exit status %d" (car result)) text))))

;;; リンク

(define (dired-aux--ln program)
  "Return a procedure of the source and the target that makes a link with PROGRAM (like \"ln -s\")."
  (let ((dir (dired--directory)))
    (lambda (from to)
      (let ((result (call-shell-command
                     (string-append program " -- " (shell-quote-argument from) " " (shell-quote-argument to))
                     #f dir)))
        (unless (= (car result) 0) (dired-aux--fail program result))))))

(define (dired-aux--keep char)
  "Return a procedure that puts the mark CHAR on the new file and keeps the other marks."
  (lambda (marks names new) (cons (list new char) (dired--others marks names))))

(define-command (dired-do-hardlink . args)
  "Add names (hard links) current file or all marked (or next ARG) files."
  (dired--transfer "Hardlink" "Hardlink %s to: " (dired-aux--ln "ln") (dired-aux--keep "H") #f))

(define-command (dired-do-symlink . args)
  "Make symbolic links to current file or all marked (or next ARG) files.
When operating on just the current file, you specify the new name.
When operating on multiple or marked files, you specify a directory."
  (dired--transfer "Symlink" "Symlink %s to: " (dired-aux--ln "ln -s") (dired-aux--keep "S") #f))

(define-command (dired-do-relsymlink . args)
  "Relative symlink all marked (or next ARG) files into a directory.
Otherwise make a relative symbolic link to the current file."
  (dired--transfer "RelSymLink" "RelSymLink %s to: " (dired-aux--ln "ln -sr") (dired-aux--keep "Y") #f))

;;; 属性

(define (dired-aux--change what program prompt args)
  "Run PROGRAM with a value read with PROMPT on the marked (or current) files.  WHAT names the change."
  (let* ((names (dired--marked-or-current))
         (value (if (pair? args)
                    (car args)
                    (read-string (format (translate-message prompt) (dired--mark-prompt names))))))
    (when (equal? value "") (error "No %s specified" what))
    (let* ((command (string-append program " " (shell-quote-argument value) " -- " (dired-aux--quote-names names)))
           (result (dired-aux--run command)))
      (unless (= (car result) 0) (dired-aux--fail program result))
      (dired--relist (dired--marks))
      #f)))

(define-command (dired-do-chmod . args)
  "Change the mode of the marked (or next ARG) files.
Both octal numeric modes like `644' and symbolic modes like `g+w' are supported."
  (dired-aux--change "file mode" "chmod" "Change mode of %s to: " args))

(define-command (dired-do-chgrp . args)
  "Change the group of the marked (or next ARG) files."
  (dired-aux--change "group" "chgrp" "Change group of %s to: " args))

(define-command (dired-do-chown . args)
  "Change the owner of the marked (or next ARG) files."
  (dired-aux--change "owner" "chown" "Change owner of %s to: " args))

(define-command (dired-do-touch . args)
  "Change the timestamp of the marked (or next ARG) files.
The timestamp is read as `touch -t' does (like 202601011200), or `touch -d' with a word like \"yesterday\"."
  (let* ((names (dired--marked-or-current))
         (value (if (pair? args)
                    (car args)
                    (read-string (format (translate-message "Change timestamp of %s to: ")
                                         (dired--mark-prompt names)))))
         (flag (if (string-match-p "^[0-9.]+$" value) "-t" "-d")))
    (when (equal? value "") (error "No timestamp specified"))
    (let ((result (dired-aux--run (string-append "touch " flag " " (shell-quote-argument value) " -- "
                                                 (dired-aux--quote-names names)))))
      (unless (= (car result) 0) (dired-aux--fail "touch" result))
      (dired--relist (dired--marks))
      #f)))

;;; シェルのコマンド

(define (dired-aux--substitute command names)
  "Return the list of the command lines for COMMAND on NAMES (like `dired-shell-stuff-it').
A `*' between spaces is replaced by all the names, once.  A `?' between spaces (or `?' in backquotes) is
replaced by one name, for each name.  Else the name is added at the end, for each name."
  (let ((all (dired-aux--quote-names names)))
    (cond ((string-match-p "\\(^\\| \\)\\*\\( \\|$\\)" command)
           (list (replace-regexp-in-string "\\(^\\| \\)\\*\\( \\|$\\)" (string-append "\\1" all "\\2") command)))
          ((string-match-p "\\(^\\| \\)\\?\\( \\|$\\)\\|`?`" command)
           (map (lambda (name)
                  (replace-regexp-in-string "\\(^\\| \\)\\?\\( \\|$\\)"
                                            (string-append "\\1" (shell-quote-argument name) "\\2")
                                            command))
                names))
          (else (map (lambda (name) (string-append command " " (shell-quote-argument name))) names)))))

(define (dired-aux--shell-command command names)
  "Run COMMAND on NAMES, and show the output in `*Shell Command Output*'."
  (let ((output ""))
    (for-each (lambda (line)
                (let ((result (dired-aux--run line)))
                  (set! output (string-append output (cadr result)))))
              (dired-aux--substitute command names))
    (let ((name "*Shell Command Output*"))
      (get-buffer-create name)
      (with-current-buffer name
        (set-buffer-read-only #f)
        (erase-buffer)
        (insert output)
        (goto-char (point-min)))
      (cond ((equal? output "") (message "(Shell command succeeded with no output)"))
            ((<= (length (split-string (string-trim output) "\n")) 1) (message "%s" (string-trim output)))
            (else (display-buffer name))))))

(define-command (dired-do-shell-command . args)
  "Run a shell command COMMAND on the marked files.
If no files are marked or a numeric prefix arg is given, the next ARG files are used.
Just \\[universal-argument] means the current file.
If there is a `*' in COMMAND, surrounded by whitespace, this runs COMMAND just once with the entire
file list substituted there.  If there is no `*', but there is a `?' in COMMAND, surrounded by
whitespace, this runs COMMAND on each file individually with the file name substituted for `?'.
Otherwise, this runs COMMAND on each file individually with the file name added at the end of COMMAND."
  (let* ((names (dired--marked-or-current))
         (command (if (pair? args)
                      (car args)
                      (read-string (format (translate-message "! on %s: ") (dired--mark-prompt names))))))
    (dired-aux--shell-command command names)
    #f))

(define-command (dired-do-async-shell-command . args)
  "Run a shell command COMMAND on the marked files asynchronously.
Like `dired-do-shell-command'.  In this editor the command is run to the end first."
  (let* ((names (dired--marked-or-current))
         (command (if (pair? args)
                      (car args)
                      (read-string (format (translate-message "& on %s: ") (dired--mark-prompt names))))))
    (dired-aux--shell-command command names)
    #f))

;;; diff とファイルの種類

(define-command (dired-diff . args)
  "Compare file at point with FILE using `diff'.
FILE is the first argument given to `diff'.  The file at point is the second argument.
With prefix arg, prompt for the switches of `diff' (the default is -u)."
  (let* ((current (or (dired--name-here) (error "No file on this line")))
         (file (if (pair? args)
                   (car args)
                   (read-file-name (format (translate-message "Diff %s with: ") current)
                                   (string-append (dired--directory) "/"))))
         (switches (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                         ((and (null? args) (current-prefix-arg)) (read-string "Diff switches: " "-u"))
                         (else "-u")))
         (result (dired-aux--run (string-append "diff " switches " -- "
                                                (shell-quote-argument (expand-file-name file (dired--directory)))
                                                " " (shell-quote-argument current))))
         (name "*Diff*"))
    (get-buffer-create name)
    (with-current-buffer name
      (set-buffer-read-only #f)
      (erase-buffer)
      (insert (cadr result))
      (goto-char (point-min)))
    (if (equal? (cadr result) "")
        (message "No differences found")
        (display-buffer name))
    #f))

(define-command (dired-show-file-type . args)
  "Print the type of the file on this line, according to the `file' command.
With a prefix argument, and a symbolic link, print the type of the target of the link instead."
  (let* ((name (or (dired--name-here) (error "No file on this line")))
         (deref (if (pair? args) (car args) (current-prefix-arg)))
         (result (dired-aux--run (string-append "file " (if deref "-L " "") "-- " (shell-quote-argument name)))))
    (message "%s" (string-trim (cadr result)))
    #f))

;;; 並べ替え

(define dired--switches '()
  "List of (BUFFER-NAME SWITCHES): the `ls' switches of the Dired buffers that do not use the default.")

(define (dired-aux--switches)
  "Return the `ls' switches of the current Dired buffer."
  (let ((entry (assoc (buffer-name) dired--switches)))
    (if entry (cadr entry) "-al")))

(define (dired-aux--set-switches switches)
  "Make the current Dired buffer use the `ls' SWITCHES, and list it again."
  (unless (string-match-p "l" (car (regexp-match "^-?([a-zA-Z0-9]*)" (car (split-string switches " ")))))
    (error "Switches must contain -l"))
  (set! dired--switches (cons (list (buffer-name) switches)
                              (filter (lambda (e) (not (equal? (car e) (buffer-name)))) dired--switches)))
  (dired--revert)
  #f)

(define-command (dired-sort-toggle-or-edit . args)
  "Toggle sorting by date, and list the Dired buffer again.
With a prefix argument, edit the current listing switches instead."
  (unless (assoc (buffer-name) dired--directories) (error "Not a Dired buffer"))
  (let ((arg (if (pair? args) (car args) (current-prefix-arg)))
        (switches (dired-aux--switches)))
    (if arg
        (dired-aux--set-switches (read-string "ls switches (must contain -l): " switches))
        (dired-aux--set-switches
         (if (string-match-p "^-[a-zA-Z0-9]*t" switches)
             (replace-regexp-in-string "t" "" switches)
             (string-append switches "t"))))))

;;; マーク

(define (dired-aux--size-string size)
  "Return SIZE (bytes) like Emacs's `file-size-human-readable': 100, 1.5k, 2M."
  (let loop ((divisor 1) (units '("" "k" "M" "G" "T")))
    (if (or (< size (* divisor 1024)) (null? (cdr units)))
        (if (equal? (car units) "")
            (number->string size)
            (let ((tenths (quotient (+ (* size 10) (quotient divisor 2)) divisor)))
              (string-append (if (= (remainder tenths 10) 0)
                                 (number->string (quotient tenths 10))
                                 (string-append (number->string (quotient tenths 10)) "."
                                                (number->string (remainder tenths 10))))
                             (car units))))
        (loop (* divisor 1024) (cdr units)))))

(define-command (dired-number-of-marked-files)
  "Display the number and total size of the marked files."
  (let ((names (dired--marked "*")))
    (if (null? names)
        (message "No marked files")
        (let* ((dir (dired--directory))
               (result (call-shell-command
                        (string-append "stat -c %s -- " (dired-aux--quote-names names)) #f dir))
               (total (apply + (map (lambda (line) (or (string->number line) 0))
                                    (split-string (cadr result) "\n")))))
          (message "%d marked file%s (%s total size)" (length names) (if (= (length names) 1) "" "s")
                   (dired-aux--size-string total))))
    #f))

(define-command (dired-change-marks . args)
  "Change all OLD marks to NEW marks.  OLD and NEW are both characters (strings of one character)."
  (let* ((old (if (pair? args) (car args) (read-key "Change (old mark): ")))
         (new (if (and (pair? args) (pair? (cdr args)))
                  (cadr args)
                  (read-key (format "Change %s marks to (new mark): " old)))))
    (for-each (lambda (c)
                (when (or (not (= (string-length c) 1)) (equal? c "\n"))
                  (user-error "Invalid mark character: `%s'" (if (equal? c "Enter") "\r" c))))
              (list new old))
    (dired--writable
     (lambda ()
       (save-excursion
         (goto-char (point-min))
         (while (not (eobp))
           (when (and (equal? (dired--line-mark) old) (dired--filename-start)
                      (or (not (equal? old " ")) (dired--name-here)))
             (dired--mark-line new))
           (forward-line 1)))))
    #f))

(define-command (dired-mark-files-containing-regexp . args)
  "Mark all files with contents containing REGEXP for use in later commands.
A prefix argument means to unmark them instead.  `.' and `..' are never marked."
  (let* ((unmark (current-prefix-arg))
         (regexp (if (pair? args)
                     (car args)
                     (read-string (if unmark "Unmark files containing (regexp): " "Mark files containing (regexp): "))))
         (dir (dired--directory)))
    (dired--mark-if (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                          (unmark " ")
                          (else "*"))
                    (lambda (name)
                      (let ((path (string-append dir "/" name)))
                        (and (not (dired--dot-p name))
                             (file-exists? path)
                             (not (file-directory? path))
                             (begin (message "Checking %s" path)
                                    (string-match-p regexp (read-file-string path))))))
                    "matching file")))

(provide 'dired-aux)

;;; dired-aux.scm ends here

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
  "Return a procedure of the source and the target that makes a link with PROGRAM (like \"ln -s\").
Its optional third argument means to replace an existing target."
  (let ((dir (dired--directory)))
    (lambda (from to . ok)
      (let ((result (call-shell-command
                     (string-append program (if (and (pair? ok) (car ok)) " -f" "")
                                    " -- " (shell-quote-argument from) " " (shell-quote-argument to))
                     #f dir)))
        (unless (= (car result) 0) (dired-aux--fail program result))))))

(define (dired-aux--keep char)
  "Return a procedure that puts the mark CHAR on the new file and keeps the other marks."
  (lambda (marks names new) (cons (list new char) (dired--others marks names))))

(define-command (dired-do-hardlink . args)
  "Add names (hard links) current file or all marked (or next ARG) files.
ARGS is ignored."
  (dired--transfer "Hardlink" "Hardlink %s to: " (dired-aux--ln "ln") (dired-aux--keep "H") #f))

(define-command (dired-do-symlink . args)
  "Make symbolic links to current file or all marked (or next ARG) files.
When operating on just the current file, you specify the new name.
When operating on multiple or marked files, you specify a directory.
ARGS is ignored."
  (dired--transfer "Symlink" "Symlink %s to: " (dired-aux--ln "ln -s") (dired-aux--keep "S") #f))

(define-command (dired-do-relsymlink . args)
  "Relative symlink all marked (or next ARG) files into a directory.
Otherwise make a relative symbolic link to the current file.
ARGS is ignored."
  (dired--transfer "RelSymLink" "RelSymLink %s to: " (dired-aux--ln "ln -sr") (dired-aux--keep "Y") #f))

;;; 属性

(define (dired-aux--change what program prompt args)
  "Run PROGRAM with a value read with PROMPT on the marked (or current) files.  WHAT names the change.
ARGS is optionally the new value."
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
Both octal numeric modes like `644' and symbolic modes like `g+w' are supported.
ARGS is optionally the new value."
  (dired-aux--change "file mode" "chmod" "Change mode of %s to: " args))

(define-command (dired-do-chgrp . args)
  "Change the group of the marked (or next ARG) files.
ARGS is optionally the new value."
  (dired-aux--change "group" "chgrp" "Change group of %s to: " args))

(define-command (dired-do-chown . args)
  "Change the owner of the marked (or next ARG) files.
ARGS is optionally the new value."
  (dired-aux--change "owner" "chown" "Change owner of %s to: " args))

(define-command (dired-do-touch . args)
  "Change the timestamp of the marked (or next ARG) files.
The timestamp is read as `touch -t' does (like 202601011200), or `touch -d' with a word like \"yesterday\".
ARGS is optionally the new value."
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

(define (dired-aux--between text)
  "Return a procedure that puts TEXT in place of the `*' or `?' of a match, keeping the spaces around it."
  (lambda (match)
    (string-append (if (string-prefix? " " match) " " "") text (if (string-suffix? " " match) " " ""))))

(define (dired-aux--substitute command names)
  "Return the list of the command lines for COMMAND on NAMES (like `dired-shell-stuff-it').
A `*' between spaces is replaced by all the names, once.  A `?' between spaces (or `?' in backquotes) is
replaced by one name, for each name.  Else the name is added at the end, for each name."
  (let ((all (dired-aux--quote-names names)))
    (cond ((string-match-p "\\(^\\| \\)\\*\\( \\|$\\)" command)
           (list (replace-regexp-in-string "\\(^\\| \\)\\*\\( \\|$\\)" (dired-aux--between all) command #t #t)))
          ((string-match-p "\\(^\\| \\)\\?\\( \\|$\\)\\|`?`" command)
           (map (lambda (name)
                  (replace-regexp-in-string "\\(^\\| \\)\\?\\( \\|$\\)"
                                            (dired-aux--between (shell-quote-argument name))
                                            command #t #t))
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
Otherwise, this runs COMMAND on each file individually with the file name added at the end of COMMAND.
ARGS is optionally the command."
  (let* ((names (dired--marked-or-current))
         (command (if (pair? args)
                      (car args)
                      (read-string (format (translate-message "! on %s: ") (dired--mark-prompt names))))))
    (dired-aux--shell-command command names)
    #f))

(define-command (dired-do-async-shell-command . args)
  "Run a shell command COMMAND on the marked files asynchronously.
Like `dired-do-shell-command'.  In this editor the command is run to the end first.
ARGS is optionally the command."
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
With prefix arg, prompt for the switches of `diff' (the default is -u).
ARGS is optionally the file name and the `ls' switches."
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
With a prefix argument, and a symbolic link, print the type of the target of the link instead.
ARGS is optionally the argument used instead of the prefix argument."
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

(define dired--subdir-switches '()
  "List of ((BUFFER-NAME DIRECTORY) SWITCHES): the `ls' switches of the listings that do not use those of their buffer.")

(define (dired-aux--dir-switches dir)
  "Return the `ls' switches of the listing of DIR in the current Dired buffer."
  (let ((entry (assoc (list (buffer-name) dir) dired--subdir-switches)))
    (if entry (cadr entry) (dired-aux--switches))))

(define (dired-aux--set-dir-switches dir switches)
  (set! dired--subdir-switches
        (cons (list (list (buffer-name) dir) switches)
              (filter (lambda (e) (not (equal? (car e) (list (buffer-name) dir)))) dired--subdir-switches))))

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
With a prefix argument, edit the current listing switches instead.
ARGS is optionally the argument used instead of the prefix argument."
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
  "Change all OLD marks to NEW marks.  OLD and NEW are both characters (strings of one character).
ARGS is optionally the old mark and the new mark."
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
A prefix argument means to unmark them instead.  `.' and `..' are never marked.
ARGS is optionally the regexp and the mark."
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
                                    ;; a binary or unreadable file does not match
                                    (condition-case err
                                        (string-match-p regexp (read-file-string path))
                                      (error #f))))))
                    "matching file")))

;;; 外のアプリ, Lisp の読み込み, man, info, 印刷

(define (dired-aux--path name)
  "Return the absolute name of NAME, a name in the Dired buffer."
  (expand-file-name name (dired--directory)))

(define (dired-aux--mark-check operation names function . confirm)
  "Call FUNCTION on the absolute name of each of NAMES; it returns #f for a success, else the name that failed.
Report the result the way Emacs's `dired-map-over-marks-check' does.
With several names, ask first (the word of CONFIRM, or OPERATION, then the names, as in a prompt)."
  (let* ((word (if (pair? confirm) (car confirm) operation))
         (names (if (and (or (> (length names) 1)
                             (and (not (current-prefix-arg)) (pair? (dired--marked "*"))))
                         (not (y-or-n-p (format "%s %s? " word (dired--mark-prompt names)))))
                    '()
                    names))
         (failures (filter (lambda (x) x)
                           (map (lambda (name) (function (dired-aux--path name))) names)))
         (total (length names)))
    (if (null? failures)
        (message (if (= total 1) "%s: %d file." "%s: %d files.") operation total)
        (message (if (= total 1) "Failed to %s %d of %d file (%s)" "Failed to %s %d of %d files (%s)")
                 (string-downcase operation) (length failures) total (string-join failures " ")))
    #f))

(define-command (dired-do-open . args)
  "Open all marked (or next ARG) files using an external program (`xdg-open').
ARGS is ignored."
  (for-each (lambda (name)
              (call-shell-command (string-append "xdg-open " (shell-quote-argument (dired-aux--path name))
                                                 " >/dev/null 2>&1 &")
                                  #f (dired--directory)))
            (dired--marked-or-current))
  #f)

(define-command (browse-url-of-dired-file)
  "In Dired, ask a WWW browser to display the file named on this line."
  (let ((file (dired--file-for-visit)))
    (message "Opening file://%s" file)
    (call-shell-command (string-append "xdg-open " (shell-quote-argument (string-append "file://" file))
                                       " >/dev/null 2>&1 &")
                        #f (dired--directory))
    #f))

(define-command (dired-do-load . args)
  "Load the marked (or next ARG) Scheme files.
ARGS is ignored."
  (dired-aux--mark-check "Load" (dired--marked-or-current)
                         (lambda (file)
                           (condition-case err
                               (begin (load file) #f)
                             (error (message "Load error for %s: %s" file (error-message-string err))
                                    (dired--base-name file))))))

;; 全ての式を読む. 読めなければ, エラーになる (括弧を足して, 1 つのリストとして読む).
(define (dired-aux--read-forms file)
  (read (string-append "(" (read-file-string file) "\n)")))

(define-command (dired-do-byte-compile . args)
  "Check the marked (or next ARG) Scheme files: read every form of them.
There is no byte compiler in this editor, so a file is read, and a syntax error is reported.
ARGS is ignored."
  (dired-aux--mark-check "Byte-compile" (dired--marked-or-current)
                         (lambda (file)
                           (condition-case err
                               (begin (dired-aux--read-forms file) #f)
                             (error (message "Byte compile error for %s: %s" file (error-message-string err))
                                    (dired--base-name file))))
                         "Byte-Compile"))

(define (dired-aux--show-output name text)
  "Show TEXT in the read-only buffer NAME."
  (get-buffer-create name)
  (with-current-buffer name
    (set-buffer-read-only #f)
    (erase-buffer)
    (insert text)
    (goto-char (point-min))
    (set-buffer-read-only #t))
  (display-buffer name))

(define-command (dired-do-man)
  "In Dired, run `man' on this file."
  (let* ((file (dired--file-for-visit))
         (result (call-shell-command (string-append "MANWIDTH=80 man -l " (shell-quote-argument file)
                                                    " 2>&1 | col -b")
                                     #f (dired--directory))))
    (dired-aux--show-output (format "*Man %s*" (dired--base-name file)) (cadr result))
    #f))

(define-command (dired-do-info)
  "In Dired, run `info' on this file."
  (let* ((file (dired--file-for-visit))
         (result (call-shell-command (string-append "info --subnodes -o - -f " (shell-quote-argument file)
                                                    " 2>&1")
                                     #f (dired--directory))))
    (let ((buffer (format "*info* (%s)" (dired--base-name file))))
      (dired-aux--show-output buffer (cadr result))
      (with-current-buffer buffer (info--set-keys)))
    #f))

(define dired-aux-print-command "lpr"
  "The command that `dired-do-print' proposes.")

(define-command (dired-do-print . args)
  "Print the marked (or next ARG) files.
The command to run is read with `dired-aux-print-command' as the default.
ARGS is optionally the command."
  (let* ((names (dired--marked-or-current))
         (command (if (pair? args)
                      (car args)
                      (read-string (format (translate-message "Print %s with: ") (dired--mark-prompt names))
                                   dired-aux-print-command))))
    (dired-aux--shell-command command names)
    #f))

(define-command (dired-find-alternate-file)
  "In Dired, visit file or directory on current line via `find-alternate-file'.
This kills the Dired buffer, then visits the current line's file or directory."
  (set-buffer-modified-p #f)
  (find-alternate-file (dired--file-for-visit))
  #f)

(define-command (dired-do-find-marked-files . args)
  "Find all marked files displaying all of them simultaneously.
With a prefix argument, the files are displayed one after another in the same window.
ARGS is optionally the argument used instead of the prefix argument."
  (let* ((names (dired--marked-or-current))
         (files (map dired-aux--path names)))
    (for-each (lambda (file) (unless (file-directory? file) (find-file-noselect file))) files)
    (let ((single (if (pair? args) (car args) (current-prefix-arg))))
      (if single
          (for-each (lambda (file) (switch-to-buffer (if (file-directory? file) (dired-noselect file) (find-file-noselect file))))
                    files)
          (begin
            (delete-other-windows)
            (switch-to-buffer (let ((file (car files))) (if (file-directory? file) (dired-noselect file) (find-file-noselect file))))
            (for-each (lambda (file)
                        (split-window-below)
                        (other-window 1)
                        (switch-to-buffer (if (file-directory? file) (dired-noselect file) (find-file-noselect file))))
                      (cdr files))
            (balance-windows))))
    #f))

;;; 圧縮

(define dired-compress-file-suffixes
  '(("\\.tar\\.gz\\'" "" "tar -xzf %i")
    ("\\.tgz\\'" "" "tar -xzf %i")
    ("\\.tar\\.bz2\\'" "" "tar -xjf %i")
    ("\\.tar\\.xz\\'" "" "tar -xJf %i")
    ("\\.tar\\.zst\\'" "" "tar --zstd -xf %i")
    ("\\.zip\\'" "" "unzip -q %i")
    ("\\.7z\\'" "" "7z x %i")
    ("\\.gz\\'" "" "gunzip")
    ("\\.bz2\\'" "" "bunzip2")
    ("\\.xz\\'" "" "unxz")
    ("\\.zst\\'" "" "unzstd --rm")
    ("\\.Z\\'" "" "uncompress"))
  "List of (REGEXP NEW-SUFFIX COMMAND): how `dired-do-compress' uncompresses the files whose name matches REGEXP.
%i in COMMAND is the quoted file name.  Without %i, the name is added at the end.")

(define dired-compress-files-alist
  '(("\\.tar\\.gz\\'" "tar -cf - %i | gzip -c9 > %o")
    ("\\.tgz\\'" "tar -cf - %i | gzip -c9 > %o")
    ("\\.tar\\.bz2\\'" "tar -cf - %i | bzip2 -c9 > %o")
    ("\\.tar\\.xz\\'" "tar -cf - %i | xz -c9 > %o")
    ("\\.tar\\.zst\\'" "tar -cf - %i | zstd -19 -o %o")
    ("\\.tar\\'" "tar -cf %o %i")
    ("\\.zip\\'" "zip -r %o %i")
    ("\\.7z\\'" "7z a %o %i"))
  "List of (REGEXP COMMAND): the command `dired-do-compress-to' runs for an archive whose name matches REGEXP.
%i is the quoted names of the files, and %o the quoted name of the archive.")

(define (dired-aux--fill-command command input output)
  (replace-regexp-in-string "%o" output (replace-regexp-in-string "%i" input command #t #t) #t #t))

(define (dired-aux--rule alist name)
  (let loop ((rest alist))
    (cond ((null? rest) #f)
          ((string-match-p (car (car rest)) name) (car rest))
          (else (loop (cdr rest))))))

(define (dired-aux--shell file-directory command)
  (let ((result (call-shell-command command #f file-directory)))
    (unless (= (car result) 0) (dired-aux--fail command result))
    #t))

(define (dired-aux--symlink-p file)
  (= (car (call-shell-command (string-append "test -L " (shell-quote-argument file)) #f "/")) 0))

(define (dired-compress-file file)
  "Compress or uncompress FILE.  Return the name of the new file, or #f if nothing changed."
  (let* ((dir (or (file-name-directory file) "./"))
         (base (dired--base-name file))
         (rule (dired-aux--rule dired-compress-file-suffixes file)))
    (cond ((dired-aux--symlink-p file) #f)
          (rule
           (let* ((start (begin (string-match (car rule) file) (match-beginning 0)))
                  (new (string-append (substring file 0 start) (cadr rule)))
                  (command (caddr rule)))
             (dired-aux--shell dir (if (string-match-p "%i" command)
                                       (dired-aux--fill-command command (shell-quote-argument base) "")
                                       (string-append command " " (shell-quote-argument base))))
             new))
          ((file-directory? file)
           (let ((out (string-append file ".tar.gz")))
             (dired-aux--shell dir (dired-aux--fill-command (cadr (dired-aux--rule dired-compress-files-alist ".tar.gz"))
                                                            (shell-quote-argument base)
                                                            (shell-quote-argument (string-append base ".tar.gz"))))
             out))
          (else
           (let ((out (string-append file ".gz")))
             (when (or (not (file-exists? out))
                       (y-or-n-p (format "File %s already exists.  Really compress? " out)))
               (dired-aux--shell dir (string-append "gzip -f " (shell-quote-argument base)))
               out))))))

(define-command (dired-do-compress . args)
  "Compress or uncompress marked (or next ARG) files.
If invoked on a directory, compress all of the files in the directory and all of its subdirectories,
recursively, into a .tar.gz archive.
If invoked on a .tar.gz or a .tgz or a .zip or a .7z archive, uncompress and unpack all the files in the archive.
ARGS is ignored."
  (let ((names (dired--marked-or-current))
        (marks (dired--marks))
        (results '()))
    (dired-aux--mark-check "Compress or uncompress" names
                           (lambda (file)
                             (condition-case err
                                 (let ((new (dired-compress-file file)))
                                   (when new (set! results (cons (list file new) results)))
                                   #f)
                               (error (message "%s" (error-message-string err))
                                      (dired--base-name file))))
                           "Compress")
    (let* ((dir (dired--directory))
           (inside (filter (lambda (r) (equal? (dired--directory-file-name (or (file-name-directory (cadr r)) "")) dir))
                           (reverse results))))
      (dired-aux--relist-places
       (append (map (lambda (r)
                      (let ((old (assoc (dired--base-name (car r)) marks)))
                        (list (dired--base-name (cadr r)) (if old (cadr old) "*"))))
                    (filter (lambda (r) (and (assoc (dired--base-name (car r)) marks) (not (file-exists? (car r))))) inside))
               (filter (lambda (m) (or (not (assoc (car m) (map (lambda (r) (list (dired--base-name (car r)))) inside)))
                                       (file-exists? (dired-aux--path (car m)))))
                       marks))
       (map (lambda (r) (list (dired--base-name (car r)) (dired--base-name (cadr r)))) inside)))
    #f))

(define-command (dired-do-compress-to . args)
  "Compress selected files and directories to an archive.
Prompt for the archive file name.  Choose the archiving command based on the archive file-name extension
and `dired-compress-files-alist'.
ARGS is optionally the destination."
  (let* ((names (dired--marked-or-current))
         (out (expand-file-name (if (pair? args)
                                    (car args)
                                    (read-file-name "Compress to: " (string-append (dired--directory) "/")))))
         (rule (dired-aux--rule dired-compress-files-alist out)))
    (cond ((not rule)
           (error "No compression rule found for %s, see `dired-compress-files-alist'" out))
          ((and (file-exists? out) (not (y-or-n-p (format "%s exists, overwrite?" out))))
           (message "Compression aborted"))
          (else
           (dired-aux--shell (dired--directory)
                             (dired-aux--fill-command (cadr rule)
                                                      (string-join (map shell-quote-argument names) " ")
                                                      (shell-quote-argument out)))
           (message (if (= (length names) 1) "Compressed %d file to %s" "Compressed %d files to %s")
                    (length names) (dired--base-name out))
           (dired--relist (dired--marks))))
    #f))

;;; 数字の付いたバックアップ

(define (dired-aux--head list n)
  (if (or (= n 0) (null? list)) '() (cons (car list) (dired-aux--head (cdr list) (- n 1)))))

(define (dired-aux--tail list n)
  (if (or (<= n 0) (null? list)) list (dired-aux--tail (cdr list) (- n 1))))

(define dired-kept-versions 2
  "Number of latest versions to keep when cleaning a directory.")

(define kept-old-versions 2
  "Number of oldest versions to keep when a new numbered backup is made.")

(define-command (dired-clean-directory . args)
  "Flag numerical backups for deletion.
Spares `dired-kept-versions' latest versions, and `kept-old-versions' oldest.
Positive prefix arg KEEP overrides `dired-kept-versions';
Negative prefix arg KEEP overrides `kept-old-versions' with KEEP made positive.
ARGS is optionally the argument used instead of the prefix argument."
  (let* ((arg (if (pair? args) (car args) (current-prefix-arg)))
         (keep (if arg (prefix-numeric-value arg) dired-kept-versions))
         (early (if (< keep 0) (- keep) kept-old-versions))
         (late (if (<= keep 0) dired-kept-versions keep))
         (names (filter (lambda (name) (not (dired--dot-p name))) (dired--names)))
         (versions '()))
    (message "Cleaning numerical backups (keeping %d late, %d old)..." late early)
    (for-each (lambda (name)
                (let ((m (regexp-match "^(.*)\\.~([0-9]+)~$" name)))
                  (when m
                    (let ((entry (assoc (cadr m) versions)))
                      (if entry
                          (set! versions (map (lambda (e) (if (eq? e entry) (cons (car e) (cons (string->number (caddr m)) (cdr e))) e)) versions))
                          (set! versions (cons (list (cadr m) (string->number (caddr m))) versions)))))))
              names)
    (for-each
     (lambda (entry)
       (let* ((sorted (sort (cdr entry) <))
              (count (length sorted))
              (keep-list (if (> count (+ early late))
                             (append (dired-aux--head sorted early) (dired-aux--tail sorted (- count late)))
                             sorted)))
         (for-each (lambda (v)
                     (unless (member v keep-list)
                       (let ((name (format "%s.~%d~" (car entry) v)))
                         (save-excursion (when (dired--goto-file name) (dired--mark-line "D"))))))
                   sorted)))
     versions)
    (message "Cleaning numerical backups...done")
    #f))

;;; 名前から作る

(define (dired-aux--expand newtext string)
  "Return NEWTEXT with the backslash-ampersand, backslash-digit and double backslash replaced.
They are replaced after the match of the last `string-match' on STRING."
  (let ((slash (substring "\\" 0 1)))
    (let loop ((i 0) (out ""))
      (cond ((>= i (string-length newtext)) out)
            ((and (equal? (substring newtext i (+ i 1)) slash) (< (+ i 1) (string-length newtext)))
             (let ((c (substring newtext (+ i 1) (+ i 2))))
               (cond ((equal? c "&") (loop (+ i 2) (string-append out (match-string 0 string))))
                     ((equal? c slash) (loop (+ i 2) (string-append out slash)))
                     ((string-match-p "^[0-9]$" c)
                      (loop (+ i 2) (string-append out (or (match-string (string->number c) string) ""))))
                     (else (error "Invalid use of `\\' in replacement text")))))
            (else (loop (+ i 1) (string-append out (substring newtext i (+ i 1)))))))))

(define (dired-aux--string-replace-match regexp string newtext literal global)
  "Replace the first match (all matches if GLOBAL) of REGEXP in STRING with NEWTEXT, or return #f if it does not match.
LITERAL is true to use NEWTEXT as it is."
  (define (once string start)
    (and (string-match regexp string start)
         (let* ((beginning (match-beginning 0))
                (end (match-end 0))
                (new (if literal newtext (dired-aux--expand newtext string))))
           (list (string-append (substring string 0 beginning) new (substring string end))
                 (+ beginning (string-length new))))))
  (if global
      (let loop ((string string) (start 0) (ret #f))
        (let ((result (once string start)))
          (if result (loop (car result) (cadr result) (car result)) ret)))
      (let ((result (once string 0))) (and result (car result)))))

(define dired-aux--answer #f
  "The last answer of `dired-aux--query' that stops the questions (\"!\", \"q\" or \"ESC\"), or #f.")

(define (dired-aux--query prompt)
  "Ask PROMPT as `dired-query' does.  Return #t to do it, #f to skip."
  (let ((char dired-aux--answer))
    (cond ((equal? char "!") #t)
          ((member char '("q" "Escape")) #f)
          (else
           (let loop ()
             (let ((key (read-key (string-append prompt " [Type yn!q or C-h] "))))
               (cond ((member key '("y" " ")) #t)
                     ((member key '("n" "Backspace" "Delete")) #f)
                     ((equal? key "!") (set! dired-aux--answer "!") #t)
                     ((member key '("q" "Escape")) (set! dired-aux--answer key) #f)
                     (else (loop)))))))))

(define (dired-aux--relist-places marks places)
  "List the directory again, keep the order of the lines, and put the new lines in PLACES.
PLACES is a list of (ANCHOR NEW-NAME): the line of NEW-NAME goes before the line of ANCHOR.  Then put MARKS back."
  (let ((name (dired--name-here))
        (order (dired--names)))
    (dired--fill (dired--directory) (dired--subdir-list))
    (dired--reorder (let loop ((order order) (places places))
                      (if (null? places)
                          order
                          (loop (dired--order order (car (car places)) (list (cadr (car places)))) (cdr places)))))
    (dired--put-marks marks)
    (cond ((and name (dired--goto-file name)) #t)
          (else (dired--goto-first-file)))))

(define (dired-aux--next-name from skip)
  "Return the name of the first file after FROM in the Dired buffer that is not in SKIP, or #f."
  (let loop ((names (let tail ((names (dired--names)))
                      (cond ((null? names) '())
                            ((equal? (car names) from) (cdr names))
                            (else (tail (cdr names)))))))
    (cond ((null? names) #f)
          ((member (car names) skip) (loop (cdr names)))
          (else (car names)))))

(define (dired-aux--create-regexp creator operation names regexp newname whole-name marker)
  "Make a new file for each of NAMES whose name matches REGEXP, the new name made from NEWNAME.
CREATOR takes the old and the new absolute names and whether to replace an existing file; MARKER is the mark of the new files (#f: keep the mark of the old).
Only the non-directory part of the name is matched, unless WHOLE-NAME.
OPERATION is the word shown in the messages, such as \"Rename\"."
  (let ((dir (dired--directory))
        (marks (dired--marks))
        (done '())
        (places '())
        (skipped 0)
        (failed 0))
    (set! dired-aux--answer #f)
    (for-each
     (lambda (name)
       (let* ((from (dired-aux--path name))
              (new (if whole-name
                       (dired-aux--string-replace-match regexp from newname #f #f)
                       (let ((base (dired-aux--string-replace-match regexp (dired--base-name name) newname #f #f)))
                         (and base (expand-file-name base (or (file-name-directory from) dir)))))))
         (cond ((or (not new) (equal? new from))
                (set! skipped (+ skipped 1)))
               ((not (dired-aux--query (format "%s `%s' to `%s'?" operation name
                                               (if (string-prefix? (string-append dir "/") new)
                                                   (substring new (+ (string-length dir) 1))
                                                   new))))
                (set! skipped (+ skipped 1)))
               ((and (file-exists? new) (not (y-or-n-p (format "Overwrite `%s'?" new))))
                (set! skipped (+ skipped 1)))
               (else
                (condition-case err
                    (let ((anchor (if (equal? operation "Rename") (dired-aux--next-name name names) name)))
                      ;; an existing file was confirmed above
                      (creator from new (file-exists? new))
                      (set! places (cons (list anchor (dired--base-name new)) places))
                      (set! done (cons (list name new) done)))
                  (error (set! failed (+ failed 1))
                         (message "%s: `%s' to `%s' failed: %s" operation from new (error-message-string err))))))))
     names)
    (let ((moved (reverse done)))
      (dired-aux--relist-places
       (append (map (lambda (entry)
                      (list (dired--base-name (cadr entry))
                            (or marker (let ((old (assoc (car entry) marks))) (if old (cadr old) "*")))))
                    (filter (lambda (entry) (string-prefix? (string-append dir "/") (cadr entry))) moved))
               (if (equal? operation "Rename")
                   (filter (lambda (m) (not (assoc (car m) moved))) marks)
                   marks))
       (reverse places)))
    (cond ((> failed 0) (message "%s: %d of %d files failed" operation failed (length names)))
          ((> skipped 0) (message (if (= (length names) 1) "%s: %d of %d file skipped" "%s: %d of %d files skipped")
                                  operation skipped (length names)))
          (else (message (if (= (length done) 1) "%s: %d file done" "%s: %d files done") operation (length done))))
    #f))

(define (dired-aux--read-regexp-args operation args)
  "Return (REGEXP NEWNAME ARG WHOLE-NAME) from ARGS, or read them with the prompts of OPERATION."
  (let* ((prefix (current-prefix-arg))
         (whole (and prefix (not (pair? prefix)) (= (prefix-numeric-value prefix) 0)))
         (arg (if whole #f prefix)))
    (if (pair? args)
        (list (car args) (cadr args) arg whole)
        (let* ((regexp (read-string (string-append (if whole "Abs. " "") operation " from (regexp): ")))
               (newname (read-string (string-append (if whole "Abs. " "") operation " " regexp " to: "))))
          (list regexp newname arg whole)))))

(define (dired-aux--regexp-command operation message-name creator marker args)
  (let* ((parsed (dired-aux--read-regexp-args operation args))
         (names (dired--marked-or-current)))
    (dired-aux--create-regexp creator message-name names (car parsed) (cadr parsed) (list-ref parsed 3) marker)))

(define-command (dired-do-rename-regexp . args)
  "Rename selected files whose names match REGEXP to NEWNAME.
NEWNAME may contain \\N or \\& as in `query-replace-regexp'.
With a zero prefix arg, renaming by regexp affects the absolute file name.
Normally, only the non-directory part of the file name is used and changed.
ARGS is optionally the prefix argument."
  (dired-aux--regexp-command "Rename" "Rename" (lambda (from to ok) (rename-file from to ok)) #f args))

(define-command (dired-do-copy-regexp . args)
  "Copy selected files whose names match REGEXP to NEWNAME.
See `dired-do-rename-regexp' for more info.
ARGS is optionally the prefix argument."
  (dired-aux--regexp-command "Copy" "Copy [-p]" (lambda (from to ok) (copy-file from to ok)) "C" args))

(define-command (dired-do-hardlink-regexp . args)
  "Hardlink selected files whose names match REGEXP to NEWNAME.
See `dired-do-rename-regexp' for more info.
ARGS is optionally the prefix argument."
  (dired-aux--regexp-command "HardLink" "HardLink" (dired-aux--ln "ln") "H" args))

(define-command (dired-do-symlink-regexp . args)
  "Symlink selected files whose names match REGEXP to NEWNAME.
See `dired-do-rename-regexp' for more info.
ARGS is optionally the prefix argument."
  (dired-aux--regexp-command "SymLink" "SymLink" (dired-aux--ln "ln -s") "S" args))

(define-command (dired-do-relsymlink-regexp . args)
  "RelSymlink all marked files containing REGEXP to NEWNAME.
See `dired-do-rename-regexp' for more info.
ARGS is optionally the prefix argument."
  (dired-aux--regexp-command "RelSymLink" "RelSymLink" (dired-aux--ln "ln -sr") "Y" args))

(define (dired-aux--rename-with function operation arg)
  "Rename the marked (or next ARG) files, the new name made by FUNCTION from the non-directory part.
Ask for each file, with OPERATION in the question."
  (set! dired-aux--answer #f)
  (let ((dir (dired--directory))
        (names (dired--marked-or-current))
        (marks (dired--marks))
        (done '())
        (places '())
        (skipped 0))
    (for-each
     (lambda (name)
       (let* ((from (dired-aux--path name))
              (new (function (dired--base-name name)))
              (to (expand-file-name new (or (file-name-directory from) dir))))
         (cond ((equal? to from) (set! skipped (+ skipped 1)))
               ((not (dired-aux--query (format "%s `%s' to `%s'" operation name new)))
                (set! skipped (+ skipped 1)))
               (else (let ((anchor (dired-aux--next-name name names)))
                       (rename-file from to)
                       (set! places (cons (list anchor (dired--base-name to)) places))
                       (set! done (cons (list name to) done)))))))
     names)
    (cond ((> skipped 0)
           (message (if (= (length names) 1) "%s: %d of %d file skipped" "%s: %d of %d files skipped")
                    operation skipped (length names)))
          (else (message (if (= (length done) 1) "%s: %d file done" "%s: %d files done") operation (length done))))
    (dired-aux--relist-places (map (lambda (m)
                                     (let ((moved (assoc (car m) done)))
                                       (if moved (list (dired--base-name (cadr moved)) (cadr m)) m)))
                                   marks)
                              (reverse places))
    #f))

(define-command (dired-upcase . args)
  "Rename all marked (or next ARG) files to upper case.
ARGS is optionally the argument used instead of the prefix argument."
  (dired-aux--rename-with string-upcase "Rename upcase" (and (pair? args) (car args))))

(define-command (dired-downcase . args)
  "Rename all marked (or next ARG) files to lower case.
ARGS is optionally the argument used instead of the prefix argument."
  (dired-aux--rename-with string-downcase "Rename downcase" (and (pair? args) (car args))))

;;; 中身の検索と置換

(define (dired-aux--grep regexp files)
  "Return the lines of FILES (absolute names) that match REGEXP, as a list of (FILE LINE TEXT)."
  (apply append
         (map (lambda (file)
                (if (or (not (file-exists? file)) (file-directory? file))
                    '()
                    (let loop ((lines (split-string (read-file-string file) "\n")) (n 1) (acc '()))
                      (cond ((null? lines) (reverse acc))
                            ((string-match-p regexp (car lines))
                             (loop (cdr lines) (+ n 1) (cons (list file n (car lines)) acc)))
                            (else (loop (cdr lines) (+ n 1) acc))))))
              files)))

(define (dired-aux--xref-text matches)
  "Return the text of the *xref* buffer for MATCHES, a list of (FILE LINE TEXT): a heading for each file, then LINE:TEXT."
  (let loop ((rest matches) (file #f) (out ""))
    (if (null? rest)
        out
        (let ((m (car rest)))
          (loop (cdr rest)
                (car m)
                (string-append out
                               (if (equal? file (car m)) "" (string-append (car m) "\n"))
                               (format "%d:%s\n" (cadr m) (caddr m))))))))

(define-command (dired-do-find-regexp . args)
  "Find all matches for REGEXP in all marked files.
ARGS is optionally the regexp."
  (let* ((names (dired--marked-or-current))
         (regexp (if (pair? args) (car args) (read-string "Search marked files (regexp): ")))
         (matches (dired-aux--grep regexp (map dired-aux--path names))))
    (if (null? matches)
        (message "No matches for: %s" regexp)
        (dired-aux--show-output "*xref*" (dired-aux--xref-text matches)))
    #f))

(define-command (dired-do-find-regexp-and-replace . args)
  "Replace matches of FROM with TO, in all marked files.
For each file, ask for each match, as `query-replace-regexp' does.
ARGS is optionally the string to replace and the replacement."
  (let* ((names (dired--marked-or-current))
         (from (if (pair? args) (car args) (read-string "Query replace in marked files (regexp): ")))
         (to (if (and (pair? args) (pair? (cdr args)))
                 (cadr args)
                 (read-string (format "Query replace %s with: " from)))))
    (for-each (lambda (name)
                (let ((file (dired-aux--path name)))
                  (when (and (file-exists? file) (not (file-directory? file))
                             (string-match-p from (read-file-string file)))
                    (switch-to-buffer (find-file-noselect file))
                    (goto-char (point-min))
                    (perform-replace from to #t #t #f #f #f #f))))
              names)
    #f))

;;; 印と. の場所

(define-command (dired-mark-extension . args)
  "Mark all files with a certain extension for use in later commands.
A `.' is automatically prepended to EXTENSION when it doesn't have one.
With a prefix argument, unmark or unflag the files instead.
ARGS is optionally the extension and the mark."
  (let* ((unmark (current-prefix-arg))
         (extension (if (pair? args) (car args) (read-string "Marking files with extension: ")))
         (extension (if (string-prefix? "." extension) extension (string-append "." extension))))
    (dired--mark-if (if unmark " " "*")
                    (lambda (name) (and (not (dired--dot-p name)) (string-suffix? extension name)))
                    "matching file")))

(define-command (dired-summary)
  "Summarize basic Dired commands."
  (message "d-elete, u-ndelete, x-punge, f-ind, o-ther window, R-ename, C-opy, h-elp")
  #f)

;;; サブディレクトリ

(define (dired-aux--tree-lessp dir1 dir2)
  "Return true if DIR1 is before DIR2 in the order of `ls -lR': by the components of the names."
  (let loop ((a (filter (lambda (x) (not (equal? x ""))) (split-string dir1 "/")))
             (b (filter (lambda (x) (not (equal? x ""))) (split-string dir2 "/"))))
    (cond ((and (pair? a) (pair? b) (equal? (car a) (car b))) (loop (cdr a) (cdr b)))
          ((and (pair? a) (pair? b)) (string<? (car a) (car b)))
          ((pair? a) #f)
          (else #t))))

(define (dired--subdir-index dir)
  (let loop ((dirs (dired--subdir-list)) (i 0))
    (cond ((null? dirs) #f)
          ((equal? (car dirs) dir) i)
          (else (loop (cdr dirs) (+ i 1))))))

(define (dired--goto-subdir dir)
  "Go to the end of the heading line of the listing of DIR.  Return the position, or #f if the buffer does not list DIR."
  (let ((start (dired--subdir-start (dired--directory-file-name dir))))
    (and start (begin (goto-char start) (goto-char (line-end-position)) (point)))))

(define (dired--initial-position dir)
  "Move to the first nontrivial file of the listing of DIR (after its heading)."
  (goto-char (line-end-position))
  (forward-line 1)
  (let loop ()
    (let ((name (dired--base-here)))
      (cond ((or (eobp) (not (dired--filename-start))) #f)
            ((and name (not (dired--trivial-p name))) (dired--move-to-filename))
            (else (forward-line 1) (loop))))))

(define (dired--next-subdir arg no-error no-skip)
  "Go to the ARGth next listing (previous if ARG is negative; 0: this listing's heading), regardless of level.
NO-ERROR is true to stay without an error at the last subdirectory.
NO-SKIP is true to search from the current position, not from the end of the line."
  (let* ((this (dired--current-directory))
         (index (+ (dired--subdir-index this) arg))
         (dirs (dired--subdir-list)))
    (if (and (>= index 0) (< index (length dirs)))
        (let ((dir (list-ref dirs index)))
          (goto-char (dired--subdir-start dir))
          (unless no-skip (goto-char (line-end-position)))
          (point))
        (if no-error
            #f
            (error "%s directory" (if (> arg 0) "Last" "First"))))))

(define-command (dired-next-subdir . args)
  "Go to next subdirectory, regardless of level.
ARGS is optionally the prefix argument."
  (dired--next-subdir (simple--arg args) #f #f)
  #f)

(define-command (dired-prev-subdir . args)
  "Go to previous subdirectory, regardless of level.
When called interactively and not on a subdir line, go to this subdir's line instead.
ARGS is optionally the repeat count."
  (if (and (null? args) (not (dired--heading-p)))
      (dired--next-subdir 0 #f #f)
      (dired--next-subdir (- (simple--arg args)) #f #f))
  #f)

(define-command (dired-tree-up . args)
  "Go up ARG levels in the Dired tree.
ARGS is optionally the prefix argument."
  (let loop ((n (simple--arg args)) (dir (dired--current-directory)))
    (if (>= n 1)
        (loop (- n 1) (dired--directory-file-name (or (file-name-directory dir) "/")))
        (let ((dir (if (equal? dir "") "/" dir)))
          (unless (dired--goto-subdir dir) (error "Cannot go up to %s - not in this tree" (dired--join dir ""))))))
  #f)

(define-command (dired-tree-down)
  "Go down in the Dired tree."
  (let* ((dir (dired--current-directory))
         (prefix (dired--join dir ""))
         (found (let loop ((dirs (dired--subdir-list)))
                  (cond ((null? dirs) #f)
                        ((string-prefix? prefix (car dirs)) (car dirs))
                        (else (loop (cdr dirs)))))))
    (if found
        (dired--goto-subdir found)
        (error "At the bottom")))
  #f)

(define-command (dired-goto-subdir . args)
  "Go to end of header line of inserted directory DIR in this Dired buffer.
When called interactively, prompt for the inserted subdirectory to go to.
ARGS is optionally the directory."
  (let ((dir (if (pair? args)
                 (car args)
                 (expand-file-name (completing-read "Goto inserted directory: " (dired--subdir-list) #f #t
                                                    (dired--current-directory))))))
    (push-mark)
    (dired--goto-subdir dir)))

(define (dired-aux--insert-subdir dir)
  "Insert the listing of DIR into the buffer at its place, as `ls -lR' would have done."
  (let* ((top (dired--directory))
         (dirs (dired--subdir-list)))
    (unless (or (equal? dir top) (string-prefix? (dired--join top "") dir))
      (error "%s: Not in this directory tree" (dired--join dir "")))
    (let* ((before (let loop ((rest dirs) (found #f))
                     (cond ((null? rest) found)
                           ((dired-aux--tree-lessp (car rest) dir) (loop (cdr rest) (car rest)))
                           (else found))))
           (position (dired--subdir-end (dired--subdir-start before))))
      (set! dired--pending-details (dired--details-table))
      (let ((text (dired--section dir)))
        (dired--set-details-table dired--pending-details)
        (dired--writable
         (lambda ()
           (goto-char position)
           (insert "\n" text))))
      (dired--set-subdir-list
       (apply append (map (lambda (d) (if (equal? d before) (list d dir) (list d))) dirs))))))

(define-command (dired-maybe-insert-subdir . args)
  "Insert this subdirectory into the same Dired buffer.
If it is already present, just move to it (type \\[dired-do-redisplay] to refresh),
else inserts it at its natural place (as `ls -lR' would have done).
With a prefix argument, read the `ls' switches for the listing; the listing is made again if it is present.
ARGS is optionally the name and the `ls' switches."
  (let* ((opoint (point))
         (switches (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                         ((and (null? args) (current-prefix-arg))
                          (read-string "Switches for listing: " (dired-aux--switches)))
                         (else #f)))
         (name (if (pair? args) (car args) (or (dired-get-filename) (error "No file on this line"))))
         (dir (dired--directory-file-name (expand-file-name name))))
    (when switches
      (unless (string-match-p "l" (car (regexp-match "^-?([a-zA-Z0-9]*)" (car (split-string switches " ")))))
        (error "Switches must contain -l"))
      (when (and (dired--subdir-start dir) (not (equal? dir (dired--directory))))
        (dired-kill-subdir dir)))
    (if (and (not switches) (dired--goto-subdir dir))
        (unless (member dir (dired--hidden-list)) (dired--initial-position dir))
        (begin
          (unless (file-directory? dir) (error "Attempt to insert a non-directory: %s" (dired--join dir "")))
          (when switches (dired-aux--set-dir-switches dir switches))
          (dired-aux--insert-subdir dir)
          (dired--goto-subdir dir)
          (dired--initial-position dir)))
    (push-mark opoint)
    #f))

(define-command (dired-kill-subdir . args)
  "Remove all lines of current subdirectory.
Lower levels are unaffected.
ARGS is optionally the directory."
  (let* ((dir (if (pair? args) (car args) (dired--current-directory)))
         (start (dired--subdir-start dir)))
    (when (equal? dir (dired--directory)) (error "Attempt to kill top level directory"))
    (when start
      (let ((end (dired--subdir-end start)))
        (dired--writable
         (lambda ()
           (delete-region start (min (point-max) (+ end 1)))
           (when (and (eobp) (> (point) (point-min)) (equal? (buffer-substring (- (point) 1) (point)) "\n")
                      (> (point) (+ (point-min) 1))
                      (equal? (buffer-substring (- (point) 2) (- (point) 1)) "\n"))
             (delete-char -1))))
        (dired--set-subdir-list (filter (lambda (d) (not (equal? d dir))) (dired--subdir-list)))
        (dired--set-hidden (filter (lambda (d) (not (equal? d dir))) (dired--hidden-list)))))
    #f))

(define-command (dired-hide-subdir . args)
  "Hide or unhide the current subdirectory and move to next directory.
Optional prefix arg is a repeat factor.
Use \\[dired-hide-all] to (un)hide all directories.
ARGS is optionally the prefix argument."
  (let loop ((n (simple--arg args)))
    (when (> n 0)
      (let* ((dir (dired--current-directory))
             (hidden (member dir (dired--hidden-list))))
        (dired--hide-listing dir (not hidden))
        (dired--set-hidden (if hidden
                               (filter (lambda (d) (not (equal? d dir))) (dired--hidden-list))
                               (cons dir (dired--hidden-list))))
        ;; 見出しの行の終わりに動いてから, 次のディレクトリへ (Emacs と同じ)
        (let ((start (dired--subdir-start dir)))
          (when start
            (goto-char start)
            (end-of-line)))
        (dired--next-subdir 1 #t #f)
        (loop (- n 1)))))
  #f)

(define-command (dired-hide-all . args)
  "Hide all subdirectories, leaving only their header lines.
If there is already something hidden, make everything visible again.
Use \\[dired-hide-subdir] to (un)hide a particular subdirectory.
ARGS is ignored."
  (if (pair? (dired--hidden-list))
      (begin (for-each (lambda (dir) (dired--hide-listing dir #f)) (dired--hidden-list))
             (dired--set-hidden '()))
      (begin (for-each (lambda (dir) (dired--hide-listing dir #t)) (dired--subdir-list))
             (dired--set-hidden (dired--subdir-list))))
  #f)

(define-command (dired-mark-subdir-files)
  "Mark all files except `.' and `..' in current subdirectory.
If the Dired buffer shows multiple directories, this command marks the files listed in the subdirectory
that point is in."
  (let* ((start (dired--subdir-start (dired--current-directory)))
         (end (dired--subdir-end start))
         (count 0))
    (goto-char start)
    (while (< (point) end)
      (let ((name (dired--base-here)))
        (when (and name (not (dired--dot-p name)))
          (dired--mark-line "*")
          (set! count (+ count 1))))
      (forward-line 1))
    #f))

;;; 詳細を隠す

(define-command (dired-hide-details-mode . args)
  "Toggle visibility of detailed information in current Dired buffer.
When this minor mode is enabled, details such as file ownership and permissions are hidden from view.
ARGS is optionally the argument used instead of the prefix argument."
  (let* ((arg (if (pair? args) (car args) (current-prefix-arg)))
         (on (cond ((not arg) (not (dired--details-hidden-p)))
                   ((pair? arg) (not (dired--details-hidden-p)))
                   (else (> (prefix-numeric-value arg) 0)))))
    (unless (equal? on (dired--details-hidden-p))
      (let ((marks (dired--marks))
            (name (dired--name-here))
            (line (line-number-at-pos)))
        (set! dired--hide-details (if on
                                      (cons (buffer-name) dired--hide-details)
                                      (filter (lambda (n) (not (equal? n (buffer-name)))) dired--hide-details)))
        (dired--fill (dired--directory) (dired--subdir-list))
        (dired--put-marks marks)
        (if name
            (dired--goto-file name)
            (begin (goto-char (point-min)) (forward-line (- line 1))))))
    (message "Dired-Hide-Details mode %s in current buffer" (if on "enabled" "disabled"))
    #f))

;;; 元に戻す

(define-command (dired-undo . args)
  "Undo in a Dired buffer.
This doesn't recover lost files, it just undoes changes in the buffer itself.
You can use it to recover marks, killed lines or subdirs.
ARGS is ignored."
  (set-buffer-read-only #f)
  (unwind-protect
      (undo)
    (set-buffer-read-only #t))
  ;; 見出しの行から, 出しているディレクトリを数え直す
  (let ((dirs (save-excursion
                (goto-char (point-min))
                (let loop ((dirs '()))
                  (if (re-search-forward dired--heading-regexp #f #t)
                      (loop (cons (match-string 1) dirs))
                      (reverse dirs))))))
    (when (pair? dirs) (dired--set-subdir-list dirs)))
  (dired--move-to-filename)
  #f)

;;; ファイル名だけの isearch

(define (dired-aux--filename-match-p beg end)
  "Return true if BEG and END are inside the file name of one line."
  (save-excursion
    (goto-char beg)
    (let ((start (dired--filename-start)))
      (and start (>= beg start) (<= end (line-end-position))))))

(define (dired-aux--isearch-filenames regexp)
  (let ((saved isearch-filter-predicate))
    (set! isearch-filter-predicate dired-aux--filename-match-p)
    (unwind-protect
        (isearch-mode #t regexp #f)
      (set! isearch-filter-predicate saved))))

(define-command (dired-isearch-filenames . args)
  "Search for a string using Isearch only in file names in the Dired buffer.
ARGS is ignored."
  (dired-aux--isearch-filenames #f)
  #f)

(define-command (dired-isearch-filenames-regexp . args)
  "Search for a regexp using Isearch only in file names in the Dired buffer.
ARGS is ignored."
  (dired-aux--isearch-filenames #t)
  #f)

(define (dired-aux--isearch-marked regexp)
  (let ((files (filter (lambda (f) (not (file-directory? f)))
                       (map dired-aux--path (dired--marked-or-current)))))
    (if (null? files)
        (error "No marked files")
        (isearch-multi-files-search files regexp))))

(define-command (dired-do-isearch . args)
  "Search for a string through all marked files using Isearch.
ARGS is ignored."
  (dired-aux--isearch-marked #f)
  #f)

(define-command (dired-do-isearch-regexp . args)
  "Search for a regexp through all marked files using Isearch.
ARGS is ignored."
  (dired-aux--isearch-marked #t)
  #f)

;;; GnuPG (epa-dired-do-*)

(define epa-gpg-program "gpg"
  "The name of the GnuPG program that the epa commands of Dired run.")

(define (dired-aux--gpg args)
  "Run the GnuPG program with ARGS (a string), and return its (STATUS OUTPUT)."
  (call-shell-command (string-append epa-gpg-program " --batch --yes " args " 2>&1") #f (dired--directory)))

(define (dired-aux--epa name verb output make-args)
  "For each of the marked (or the current) files, run GnuPG.
OUTPUT makes the name of the file to write of the absolute file name, and MAKE-ARGS makes the argument
of GnuPG of both; a failure is an error.  Ask before an existing file is overwritten.
Report VERB (like \"Encrypted\") and list the directory again.  NAME is the name of the operation shown in the error."
  (let ((done 0))
    (for-each
     (lambda (file)
       (let ((out (output file)))
         (when (or (not (file-exists? out)) (y-or-n-p (format "Overwrite `%s'?" out)))
           (let ((result (dired-aux--gpg (make-args file out))))
             (unless (= (car result) 0)
               (error "%s %s failed: %s" name (dired--base-name file) (cadr result)))
             (set! done (+ done 1))))))
     (map dired-aux--path (dired--marked-or-current)))
    (message "%s %d file%s" verb done (if (= done 1) "" "s"))
    (dired--relist (dired--marks))
    #f))

(define-command (epa-dired-do-encrypt . args)
  "Encrypt marked files.  The recipients are read (comma separated); with none, a passphrase is used.
ARGS is optionally the recipients."
  (let* ((recipients (if (pair? args)
                         (car args)
                         (read-string "Recipients (comma separated; empty for a passphrase): ")))
         (options (if (equal? recipients "")
                      "--symmetric"
                      (string-append
                       (apply string-append
                              (map (lambda (r) (string-append "-r " (shell-quote-argument r) " "))
                                   (split-string recipients ",")))
                       "--encrypt"))))
    (dired-aux--epa "Encrypt" "Encrypted"
                    (lambda (file) (string-append file ".gpg"))
                    (lambda (file out)
                      (format "-o %s %s %s" (shell-quote-argument out) options (shell-quote-argument file))))))

(define (dired-aux--decrypted-name file)
  "Return the name that the decrypted FILE is saved under: without its .gpg, .pgp or .asc extension."
  (if (string-match "\\.\\(gpg\\|pgp\\|asc\\)$" file)
      (substring file 0 (string-match "\\.\\(gpg\\|pgp\\|asc\\)$" file))
      (string-append file ".decrypted")))

(define-command (epa-dired-do-decrypt . args)
  "Decrypt marked files.
ARGS is ignored."
  (dired-aux--epa "Decrypt" "Decrypted" dired-aux--decrypted-name
                  (lambda (file out)
                    (format "-o %s --decrypt %s" (shell-quote-argument out) (shell-quote-argument file)))))

(define-command (epa-dired-do-sign . args)
  "Sign marked files: a detached signature is saved as the file name with .sig.
ARGS is ignored."
  (dired-aux--epa "Sign" "Signed"
                  (lambda (file) (string-append file ".sig"))
                  (lambda (file out)
                    (format "-o %s --detach-sign %s" (shell-quote-argument out) (shell-quote-argument file)))))

(define-command (epa-dired-do-verify . args)
  "Verify marked files, and show the result.
ARGS is ignored."
  (let ((output ""))
    (for-each
     (lambda (file)
       (let* ((data (and (string-match "\\.\\(sig\\|asc\\)$" file)
                         (substring file 0 (string-match "\\.\\(sig\\|asc\\)$" file))))
              (result (dired-aux--gpg (string-append "--verify " (shell-quote-argument file)
                                                     (if (and data (file-exists? data))
                                                         (string-append " " (shell-quote-argument data))
                                                         "")))))
         (set! output (string-append output (cadr result)))
         (unless (= (car result) 0)
           (dired-aux--show-output "*Verify*" output)
           (error "Verify %s failed" (dired--base-name file)))))
     (map dired-aux--path (dired--marked-or-current)))
    (dired-aux--show-output "*Verify*" output)
    (message "Verified")
    #f))

(provide 'dired-aux)

;;; dired-aux.scm ends here

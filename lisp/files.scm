;;; files.scm --- file input and output commands -*- scheme -*-

;; Emacs の files.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; コマンドは, 引数を省くと (キーと M-x から呼ぶと), ミニバッファで聞く (Emacs の interactive に当たる).

(define auto-mode-alist
  '(("\\.dir-locals(?:-2)?\\.el$" lisp-data-mode)
    ("\\.eld$" lisp-data-mode)
    ("eww-bookmarks$" lisp-data-mode)
    ("tramp$" lisp-data-mode)
    ("/archive-contents$" lisp-data-mode)
    ("places$" lisp-data-mode)
    ("\\.emacs-places$" lisp-data-mode)
    ("\\.el$" elisp)
    ("Project\\.ede$" elisp)
    ("(?:\\.(?:scm|sls|sld|stk|ss|sch|rkt)|/\\.guile)$" scheme)
    ("\\.scm\\.[0-9]*$" scheme)
    ("\\.oak$" scheme)
    ("[:/\\\\]\\..*(?:emacs|gnus|viper)$" elisp)
    ("[:/]_emacs$" elisp)
    ("\\.(txt|text)$" text-mode)
    ("\\.[ch]$" c-mode)
    ("\\.rs$" rust-mode)
    ("\\.(ts|tsx|mts|cts)$" typescript-mode)
    ("\\.[sx]?html?(\\.[a-zA-Z_]+)?$" mhtml-mode)
    ("\\.css$" css-mode)
    ("\\.(js|jsx|mjs|cjs)$" js-mode)
    ("\\.json$" js-json-mode)
    ("\\.toml$" conf-toml-mode)
    ("(^|/)Cargo\\.lock$" conf-toml-mode)
    ("(^|/)\\.?(gitmodules|gitconfig)$" conf-unix-mode)
    ("\\.(cc|hh|cpp|hpp|cxx|hxx|c\\+\\+|h\\+\\+|ii|C|H|CC|HH|CPP|HPP|CXX|HXX)$" c++-mode))
  "List of (REGEXP MODE) to choose the major mode of a visited file.
MODE is a syntax dialect (elisp, scheme), lisp-data-mode, or a major mode on the Fundamental dialect (text-mode, c-mode, c++-mode, rust-mode, typescript-mode, mhtml-mode, css-mode, js-mode, js-json-mode, conf-unix-mode, conf-toml-mode).
The first REGEXP (Rust regex syntax) that matches the file name decides; other files are Fundamental.")

(define file-local-mode-alist
  '(("emacs-lisp" elisp)
    ("lisp-data" lisp-data-mode)
    ("scheme" scheme)
    ("c" c-mode)
    ("c++" c++-mode)
    ("fundamental" fundamental))
  "List of (NAME MODE) for `mode: NAME' in the -*- line of a file.  MODE is as in `auto-mode-alist'.")

(define (set-auto-mode-1 mode)
  "Turn on MODE, a value of `auto-mode-alist'."
  (cond ((member mode '(elisp scheme fundamental)) (set-syntax-dialect mode))
        ((equal? mode 'lisp-data-mode) (lisp-data-mode))
        (else (set-syntax-dialect 'fundamental) (set-major-mode-name mode))))

(define (set-auto-mode)
  "Select the syntax dialect (major mode) of the current buffer.
`mode: NAME' in the first line (-*- ... -*-) of the file wins over the file name, as in Emacs.
See `auto-mode-alist'."
  (let* ((file (buffer-file-name))
         (named (and file (file-local-mode)))
         (from-variable (and named (assoc named file-local-mode-alist))))
    (if from-variable
        (set-auto-mode-1 (cadr from-variable))
        (let loop ((modes auto-mode-alist))
          (cond ((or (not file) (null? modes)) (set-syntax-dialect 'fundamental))
                ((regexp-match (car (car modes)) file) (set-auto-mode-1 (cadr (car modes))))
                (else (loop (cdr modes))))))))

(define (find-buffer-visiting filename)
  "Return the buffer visiting file FILENAME, or #f if there is none."
  (let ((file (expand-file-name filename)))
    (let ((names (filter (lambda (name) (equal? (buffer-file-name name) file)) (buffer-list))))
      (and (pair? names) (car names)))))

(define (create-file-buffer filename)
  "Create a suitably named buffer for visiting FILENAME, and return it.
FILENAME (sans directory) is used unchanged if that name is free;
otherwise the buffer is renamed according to
`uniquify-buffer-name-style' to get an unused name.
To avoid confusion when visiting a file whose name begins with a space,
this function prepends a \"|\" to the final result if necessary."
  (let* ((lastname (file-name-nondirectory filename))
         (lastname (if (equal? lastname "") filename lastname))
         (basename (if (string-prefix? " " lastname) (string-append "|" lastname) lastname))
         (buf (generate-new-buffer basename)))
    (with-current-buffer buf
      (if (fboundp 'uniquify--create-file-buffer-advice)
          (uniquify--create-file-buffer-advice buf filename basename))
      (buffer-name))))

(define (find-file-noselect filename . args)
  "Read file FILENAME into a buffer and return the buffer.
If a buffer exists visiting FILENAME, return that one.  A new buffer is named after the file,
its syntax dialect is chosen by `set-auto-mode', and `find-file-hook' runs in it.
If FILENAME does not exist, the new buffer is empty and visits it.
If FILENAME is a directory, return a Dired buffer (`dired-noselect').
ARGS is ignored."
  (let ((file (expand-file-name filename)))
    (or (and (file-directory? file) (dired-noselect file))
        (find-buffer-visiting file)
        (let ((name (create-file-buffer file)))
          (with-current-buffer name
            (if (file-exists? file)
                ;; 読めなければ, 作ったバッファを消して失敗する
                (condition-case e
                    (insert-file-contents file #t)
                  (error (kill-buffer name) (error (cadr e))))
                (files--set-buffer-file-name file))
            (set-auto-mode)
            (run-hooks 'find-file-hook)
            ;; フックが名前を変えることもある
            (buffer-name))))))

(define find-file-wildcards #t
  "Non-#f means file-visiting commands should handle wildcards: `find-file' on \"*.c\" visits all the matches.")

(define (wildcard-to-regexp wildcard)
  "Given a shell file name pattern WILDCARD, return an equivalent regexp.
The generated regexp will match a file name only if the file name matches that wildcard according to shell rules."
  (let ((len (string-length wildcard)))
    (let loop ((i 0) (result ""))
      (if (>= i len)
          (string-append "\\`" result "\\'")
          (let ((ch (substring wildcard i (+ i 1))))
            (cond ((equal? ch "*") (loop (+ i 1) (string-append result "[^" (char-to-string 0) "]*")))
                  ((equal? ch "?") (loop (+ i 1) (string-append result "[^" (char-to-string 0) "]")))
                  ((and (equal? ch "[") (< (+ i 1) len) (equal? (substring wildcard (+ i 1) (+ i 2)) "]"))
                   (loop (+ i 1) (string-append result "\\[")))
                  ((equal? ch "[")
                   (let* ((start (+ i 1))
                          (negate (and (< start len) (equal? (substring wildcard start (+ start 1)) "!")))
                          (start (if negate (+ start 1) start))
                          (close (string-search "]" wildcard (if (and (< start len) (equal? (substring wildcard start (+ start 1)) "]")) (+ start 1) start))))
                     (if close
                         (loop (+ close 1)
                               (string-append result (if negate "[^" "[") (substring wildcard start close) "]"))
                         (loop (+ i 1) (string-append result "\\[")))))
                  ((string-search ch ".+\\^$") (loop (+ i 1) (string-append result "\\" ch)))
                  (else (loop (+ i 1) (string-append result ch)))))))))

(define (file-name-as-directory file)
  "Return a string representing the file name FILE interpreted as a directory (a trailing slash is added)."
  (cond ((equal? file "") "./")
        ((string-suffix? "/" file) file)
        (else (string-append file "/"))))

(define (directory-file-name directory)
  "Return the file name of the directory named DIRECTORY, without a trailing slash (but \"/\" stays)."
  (let loop ((name directory))
    (if (and (> (string-length name) 1) (string-suffix? "/" name))
        (loop (substring name 0 (- (string-length name) 1)))
        name)))

(define (file-expand-wildcards pattern . args)
  "Expand (a.k.a. \"glob\") file-name wildcard pattern PATTERN.
Return the list of the file names that match PATTERN, sorted in the `string<' order.
The names are relative to the current directory, unless FULL (the first of ARGS) is true.
If the second of ARGS is true, PATTERN is a regexp that matches each name element."
  (let* ((full (and (pair? args) (car args)))
         (regexp (and (pair? args) (pair? (cdr args)) (cadr args)))
         (nondir (file-name-nondirectory pattern))
         (dirpart (let ((d (file-name-directory pattern))) (and d (not (equal? d "")) d)))
         (dirs (if (and dirpart (string-match "[[*?]" dirpart))
                   (map file-name-as-directory
                        (file-expand-wildcards (directory-file-name dirpart) #f regexp))
                   (list dirpart))))
    (let loop ((dirs (reverse dirs)) (contents '()))
      (if (null? dirs)
          contents
          (let ((dir (car dirs)))
            (loop (cdr dirs)
                  (if (or (not dir) (file-directory? dir))
                      (if (equal? nondir "")
                          (cons (or dir nondir) contents)
                          (let* ((matcher (if regexp (string-append "\\`" nondir "\\'") (wildcard-to-regexp nondir)))
                                 (names (filter (lambda (name)
                                                  (let ((base (file-name-nondirectory name)))
                                                    (and (not (member base '("." "..")))
                                                         (string-match matcher base))))
                                                (directory-files (or dir ".") full))))
                            (append (if (and dir (not full)) (map (lambda (name) (string-append dir name)) names) names)
                                    contents)))
                      contents)))))))

(define (files--wildcard-p filename wildcards)
  "Return true if FILENAME should be expanded as a wildcard.
WILDCARDS is true to treat FILENAME as a pattern."
  (and wildcards find-file-wildcards (or (string-search "[" filename) (string-search "*" filename) (string-search "?" filename)) #t))

(define-command (find-file . args)
  "Edit file FILENAME.
Switch to a buffer visiting file FILENAME, creating one if none already exists.
Interactively, read FILENAME in the minibuffer with file name completion.
ARGS is optionally the file name and the flag to expand wildcards."
  ;; 対話のとき, か 2 つ目の引数 WILDCARDS が真のとき, ワイルドカードの名前は, 合う全てのファイルを開く
  (let* ((filename (if (null? args) (read-file-name "Find file: ") (car args)))
         (wildcards (if (null? args) #t (and (pair? (cdr args)) (cadr args))))
         (files (if (files--wildcard-p filename wildcards)
                    (map expand-file-name (file-expand-wildcards filename #t))
                    '())))
    (if (null? files)
        (switch-to-buffer (find-file-noselect filename))
        (for-each (lambda (file) (switch-to-buffer (find-file-noselect file))) (reverse files)))))

(define-command (find-file-other-window . args)
  "Edit file FILENAME, in another window.
Like `find-file' but creates a new window or reuses an existing one.
Interactively, read FILENAME in the minibuffer with file name completion.
ARGS is optionally the file name."
  (let ((filename (if (null? args) (read-file-name "Find file in other window: ") (car args))))
    (display-buffer (find-file-noselect filename))
    (other-window 1)
    #f))

(define-command (find-alternate-file . args)
  "Find file FILENAME, select its buffer, and kill the previous buffer.
If the current buffer visits a file and is modified, ask before killing it.
Interactively, read FILENAME in the minibuffer; the initial input is the current file.
ARGS is optionally the file name."
  (let ((filename (if (null? args)
                      (read-file-name "Find alternate file: " (or (buffer-file-name) ""))
                      (car args)))
        (old (buffer-name)))
    (if (and (buffer-file-name)
             (buffer-modified-p)
             (not (yes-or-no-p (format "Kill and replace buffer ‘%s’ without saving it? " old))))
        (message "Aborted")
        (begin
          (set-buffer-modified-p #f)
          (kill-buffer old)
          (find-file filename)))))

(define-command (insert-file . args)
  "Insert the contents of file FILENAME at point.
Point stays before the inserted text, and the mark is set after it.
Interactively, read FILENAME in the minibuffer with file name completion.
ARGS is optionally the file name."
  (let ((result (insert-file-contents (if (null? args) (read-file-name "Insert file: ") (car args)))))
    (push-mark (+ (point) (cadr result))))
  #f)

;;; Commands of the builtins (Emacs の C のコマンド). 組み込みは, files--NAME で呼ぶ
;; 2 度読んでも, 組み込みを指したままにする (2 度目の write-region などは, ここのコマンド)
(define files--write-region (if (commandp 'write-region) files--write-region write-region))
(define files--copy-file (if (commandp 'copy-file) files--copy-file copy-file))
(define files--do-auto-save (if (commandp 'do-auto-save) files--do-auto-save do-auto-save))

(define (files--confirm-overwrite file action)
  "Signal an error unless FILE does not exist or the user agrees to ACTION it anyway."
  (when (and (file-exists? file)
             (not (yes-or-no-p (format "File %s already exists; %s anyway? " file action))))
    (signal 'file-already-exists (list "File already exists" file))))

(define-command (write-region . args)
  "Write current region into specified file.
When called from a program, requires three arguments: START, END and FILENAME.
START and END are normally buffer positions specifying the part of the buffer to write.
If START is #f, that means to write the whole buffer.  If START is a string, then output
that string to the file instead of any buffer contents; END is ignored.
Optional fourth argument APPEND if non-#f means append to existing file contents (if any).
Optional fifth argument VISIT, if #t or a string, means set the last-save-file-modtime of
buffer to this file's modtime and mark buffer not modified; if a string, the buffer visits
that file name.
Interactively, write the region to a file read in the minibuffer, asking before overwriting
an existing file.
ARGS is optionally the start, the end, the file name and the flag to append."
  (if (null? args)
      (let ((start (region-beginning))
            (end (region-end))
            (file (read-file-name "Write region to file: ")))
        (files--confirm-overwrite file "overwrite")
        (files--write-region start end file))
      (apply files--write-region args)))

(define-command (copy-file . args)
  "Copy FILE to NEWNAME.  Both args must be strings.
Signal a `file-already-exists' error if file NEWNAME already exists, unless a third argument
OK-IF-ALREADY-EXISTS is supplied and non-#f.
Interactively, read FILE and NEWNAME in the minibuffer; if NEWNAME is a directory, copy FILE
into it, and ask before overwriting an existing file.
ARGS is optionally the file name, the destination and the flag not to overwrite."
  (if (null? args)
      (let* ((file (read-file-name "Copy file: "))
             (newname (read-file-name (format "Copy %s to file: " file)))
             (target (if (file-directory? newname)
                         (expand-file-name (file-name-nondirectory file) newname)
                         newname)))
        (files--confirm-overwrite target "copy to it")
        (files--copy-file file target #t))
      (apply files--copy-file args)))

(define-command (do-auto-save . args)
  "Auto-save all buffers that need it.
This writes the modified file-visiting buffers to their auto save files (#NAME#),
and prints \"Auto-saving...done\" if anything was saved.
ARGS is ignored."
  (when (> (files--do-auto-save) 0)
    (message "Auto-saving...")
    (message "Auto-saving...done"))
  #f)

(define-command (set-visited-file-name . args)
  "Change the name of the file visited in the current buffer to FILENAME.
The buffer is renamed after the file, and marked as modified (the new file is not saved yet).
If FILENAME is #f, the buffer visits no file.
The third argument ALONG-WITH-FILE non-#f means the file was renamed along with the buffer:
the buffer keeps its modified flag.
Interactively, read FILENAME in the minibuffer; the initial input is the current file.
ARGS is optionally the file name and the flag to skip the confirmation."
  (files--set-visited-file-name
   (if (null? args) (read-file-name "Set visited file name: " (or (buffer-file-name) "")) (car args))
   (and (pair? args) (pair? (cdr args)) (pair? (cddr args)) (caddr args))))

(define (files--set-visited-file-name filename . along-with-file)
  "Make the current buffer visit FILENAME (see `set-visited-file-name').
ALONG-WITH-FILE is optionally true when the file is renamed too."
  (let ((file (and filename (expand-file-name filename))))
    (files--set-buffer-file-name file)
    (when file
      (let ((base (file-name-nondirectory file)))
        (unless (equal? base (buffer-name))
          (rename-buffer base #t)))
      (unless (and (pair? along-with-file) (car along-with-file))
        (set-buffer-modified-p #t)))))

(define-command (append-to-file . args)
  "Append the contents of the region to the end of file FILENAME.
When called from a function, expects three arguments,
START, END and FILENAME.  START and END are normally buffer positions
specifying the part of the buffer to write.
If START is nil, that means to use the entire buffer contents.
If START is a string, then output that string to the file
instead of any buffer contents; END is ignored.
ARGS is optionally the start, the end and the file name."
  (if (null? args)
      (let* ((start (region-beginning))
             (end (region-end)))
        (write-region start end (read-file-name "Append to file: ") #t))
      (write-region (car args) (cadr args) (caddr args) #t)))

(define-command (rename-visited-file . args)
  "Rename the file visited by the current buffer to NEW-LOCATION.
This command also sets the visited file name.  If the buffer
isn't visiting any file, that's all it does.

Interactively, this prompts for NEW-LOCATION.
ARGS is optionally the new name and the flag not to overwrite."
  (let ((new-location (cond ((pair? args) (car args))
                            ((buffer-file-name) (read-file-name "Rename visited file to: "))
                            (else (read-file-name "Set visited file name: " #f
                                                  (expand-file-name (file-name-nondirectory (buffer-name))))))))
    (when (file-directory? new-location)
      (unless (buffer-file-name)
        (user-error "Can’t rename buffer to a directory file name"))
      (set! new-location (expand-file-name (file-name-nondirectory (buffer-file-name)) new-location)))
    (when (and (buffer-file-name) (file-exists? (buffer-file-name)))
      (rename-file (buffer-file-name) new-location))
    (set-visited-file-name new-location #f #t)))

(define mode-require-final-newline #t
  "Non-#f means a file-visiting buffer gets a final newline when it is saved (if it is not empty).")

(define (files--require-final-newline)
  "Add a newline at the end of the current buffer unless it is empty or already ends with one."
  (when mode-require-final-newline
    (save-excursion
      (save-restriction
        (widen)
        (let ((end (point-max)))
          (when (and (> end 1) (not (equal? (buffer-substring (- end 1) end) "\n")))
            (goto-char end)
            (insert "\n")))))))

(define (make-backup-file-name file)
  "Return the backup file name of FILE (FILE~)."
  (string-append file "~"))

(define (backup-buffer)
  "Make a backup of the file visited by the current buffer, if appropriate.
This is done before the first save after visiting the file: the old file gets its backup
file name (`make-backup-file-name') too, as a hard link, and the save then replaces the
file under its own name.  The file is copied if it cannot be linked.  For a symbolic link,
the backup is made of the file it points to.  Nothing is done if the file does not exist yet."
  (let ((file (buffer-file-name)))
    (when (and file
               (not (files--buffer-backed-up-p))
               (file-exists? file)
               (not (file-directory? file)))
      (let* ((real (file-chase-links file))
             (backup (make-backup-file-name real)))
        (condition-case nil
            (add-name-to-file real backup #t)
          (error (copy-file real backup #t))))
      (files--set-buffer-backed-up #t))))

(define (delete-auto-save-file-if-necessary)
  "Delete the auto save file of the current buffer, if it exists."
  (let ((auto (make-auto-save-file-name)))
    (when (and auto (file-exists? auto))
      (delete-file auto))))

(define-command (basic-save-buffer . args)
  "Save the current buffer in its visited file, if it has been modified.
Make a backup first (`backup-buffer'), delete the auto save file after writing,
and run `after-save-hook'.  If the buffer visits no file, read a file name.
ARGS is ignored."
  (cond ((not (buffer-file-name)) (files--write-file (read-file-name "Save file: ")))
        ((buffer-modified-p)
         ;; 訪れてから (最後に保存してから) ファイルが外で書き換わっていれば, 確かめる (Emacs と同じ)
         (unless (or (verify-visited-file-modtime)
                     (not (file-exists? (buffer-file-name)))
                     (yes-or-no-p (format "%s has changed since visited or saved.  Save anyway? "
                                          (file-name-nondirectory (buffer-file-name)))))
           (user-error "Save not confirmed"))
         (backup-buffer)
         (files--require-final-newline)
         (write-region #f #f (buffer-file-name) #f #t)
         (delete-auto-save-file-if-necessary)
         (run-hooks 'after-save-hook))
        (else (message "(No changes need to be saved)"))))

(define-command (cd . args)
  "Make DIR become the current buffer's default directory.
Interactively, read DIR in the minibuffer.  Return the new `default-directory'.
ARGS is optionally DIR."
  (let* ((dir (if (null? args) (read-file-name "Change default directory: " default-directory) (car args)))
         (full (file-name-as-directory (expand-file-name dir))))
    (unless (file-directory? full) (error "No such directory: %s" (expand-file-name dir)))
    (set! default-directory full)
    full))

(define (files--write-file filename)
  "Write the current buffer into FILENAME, and make the buffer visit it.
Ask before overwriting an existing file other than the visited one."
  (if (and (not (equal? (expand-file-name filename) (buffer-file-name)))
           (file-exists? filename)
           (not (y-or-n-p (format "File ‘%s’ exists; overwrite? " filename))))
      (message "Canceled")
      (begin
        (set-visited-file-name filename)
        (basic-save-buffer))))

(define-command (write-file . args)
  "Write the current buffer into file FILENAME, and make the buffer visit it.
The buffer is renamed after the file. Ask before overwriting another existing file.
Interactively, read FILENAME in the minibuffer with file name completion.
ARGS is optionally the file name."
  (files--write-file (if (null? args) (read-file-name "Write file: ") (car args))))

(define-command (save-buffer)
  "Save the current buffer in its file, if it is modified.
If the buffer visits no file, read a file name in the minibuffer and write it there.
The first save after visiting a file keeps the old file as a backup (FILE~)."
  (basic-save-buffer))

(define (files--show-diff old new)
  "Show the differences between the files OLD and NEW, using `diff', in the *Diff* buffer."
  (let ((output (cadr (call-shell-command (string-append "diff -u -N -- " (shell-quote-argument old)
                                                         " " (shell-quote-argument new))
                                          #f #f))))
    (get-buffer-create "*Diff*")
    (with-current-buffer "*Diff*"
      (set-buffer-read-only #f)
      (erase-buffer)
      (insert (if (equal? output "") "No differences found\n" output))
      (goto-char (point-min))
      (set-buffer-read-only #t)
      (when (fboundp 'diff-mode) (diff-mode)))
    (display-buffer "*Diff*")))

(define-command (diff-buffer-with-file . args)
  "Show the differences between the buffer BUFFER and its file, using `diff'.
The result is in the *Diff* buffer.  Interactively, BUFFER is the current buffer.
ARGS is optionally the buffer name."
  (let* ((name (if (pair? args) (car args) (buffer-name)))
         (file (or (buffer-file-name name)
                   (error "Buffer %s has no associated file" name)))
         (temp (make-temp-file "buffer-content-")))
    (unwind-protect
        (begin
          (with-current-buffer name (write-region #f #f temp))
          (files--show-diff file temp))
      (delete-file temp))
    #f))

(define (files--save-prompt name file)
  "Return the question of `save-some-buffers' about the buffer NAME, which visits FILE.
The buffer name is added when it is not like the file name."
  (let ((base (file-name-nondirectory file)))
    (string-append
     (if (or (equal? name base) (string-prefix? (string-append base "<") name))
         (format "Save file %s? " file)
         (format "Save file %s (buffer %s)? " file name))
     "(y, n, !, ., q, C-r, C-f, d or C-h) ")))

(define (files--show-help text)
  "Show TEXT in the *Help* buffer."
  (get-buffer-create "*Help*")
  (with-current-buffer "*Help*"
    (set-buffer-read-only #f)
    (erase-buffer)
    (insert text)
    (goto-char (point-min))
    (set-buffer-read-only #t))
  (display-buffer "*Help*"))

(define (files--save-help)
  "Show the answers that `save-some-buffers' accepts."
  (files--show-help "Type SPC or y to save the current buffer;
DEL or n to skip the current buffer;
RET or q to skip the current and all remaining buffers;
C-g to quit (cancel the whole command);
! to save all remaining buffers;
C-r to view this buffer;
C-f to view this buffer and quit;
d to view changes in this buffer;
C-M-v to scroll the other window;
or . (period) to save the current buffer and exit.\n"))

(define-command (save-some-buffers)
  "Save some modified file-visiting buffers, asking about each one.
Answer y or SPC to save it, n or DEL to skip it, ! to save it and all the rest,
. to save it and stop, and q or RET to stop.
C-r shows the buffer and d shows its changes before asking again, C-f shows the buffer
and stops, C-M-v scrolls the other window, and C-h describes the answers."
  (let ((names (filter (lambda (name) (and (buffer-file-name name) (buffer-modified-p name)))
                       (buffer-list))))
    (if (null? names)
        (message "(No files need saving)")
        ;; バッファや差分を見せたら, 終わりにウィンドウを戻す (Emacs の save-window-excursion)
        (let ((windows #f)
              (switch-to #f))
          (define (show thunk)
            (unless windows (set! windows (current-window-configuration)))
            (thunk))
          (unwind-protect
              (let loop ((names names) (saved 0))
                (if (null? names)
                    (when (= saved 0) (message ""))
                    (let* ((name (car names))
                           (key (read-key (files--save-prompt name (buffer-file-name name)))))
                      (cond ((member key '("y" " "))
                             (with-current-buffer name (basic-save-buffer))
                             (loop (cdr names) (+ saved 1)))
                            ((member key '("n" "Backspace" "Delete")) (loop (cdr names) saved))
                            ((equal? key "!")
                             (for-each (lambda (name) (with-current-buffer name (basic-save-buffer)))
                                       names))
                            ((equal? key ".") (with-current-buffer name (basic-save-buffer)))
                            ((member key '("q" "Enter")) (loop '() saved))
                            ((equal? key "C-f") (set! switch-to name) (message ""))
                            (else
                             (cond ((equal? key "C-r") (show (lambda () (display-buffer name))))
                                   ((equal? key "d") (show (lambda () (diff-buffer-with-file name))))
                                   ((equal? key "C-h") (show files--save-help))
                                   ;; 本文の終わりがもう見えていても, 問いは続ける
                                   ((equal? key "C-M-v")
                                    (condition-case e (scroll-other-window) (error #f))))
                             (loop names saved))))))
            (when windows (set-window-configuration windows))
            (when switch-to (switch-to-buffer switch-to)))))))

(define auto-save-list-file-prefix #t
  "Prefix of the names of the files that list the auto save files of each session.
#t means `.saves-' in the auto-save-list directory under `user-emacs-directory';
#f means not to record sessions.  Set it in the init file.")

(define auto-save-list-file-name #f
  "The file that lists the auto save files of this session, or #f.
`recover-session' reads these files.")

(define (files--session-list-prefix)
  "Return the prefix of the session lists, or #f when sessions are not recorded."
  (if (eq? auto-save-list-file-prefix #t)
      (string-append user-emacs-directory "auto-save-list/.saves-")
      auto-save-list-file-prefix))

(define (files--start-auto-save-list)
  "Start recording the auto save files of this session, for `recover-session'."
  (let ((prefix (files--session-list-prefix)))
    (when prefix
      (set! auto-save-list-file-name (files--set-auto-save-list (expand-file-name prefix))))))

(define (make-auto-save-file-name)
  "Return the auto save file name of the file the current buffer visits (#NAME# in the same directory).
Return #f if the buffer visits no file."
  (let ((file (buffer-file-name)))
    (and file
         (string-append (or (file-name-directory file) "") "#" (file-name-nondirectory file) "#"))))

(define-command (revert-buffer . args)
  "Replace the buffer text with the text of the visited file on disk.
Ask before reverting, unless the optional second argument NOCONFIRM is true.
A Dired buffer is listed again without asking.
Point stays at the same character, and the change can be undone.
ARGS is optionally the flag to skip the confirmation."
  (cond ((files--revert-dired) #t)
        ((not (buffer-file-name))
         (message "Buffer does not seem to be associated with any file"))
        (else
         (let ((file (buffer-file-name))
               (noconfirm (and (pair? args) (pair? (cdr args)) (cadr args))))
           (when (or noconfirm
                     (yes-or-no-p (if (buffer-modified-p)
                                      (format "Discard edits and reread from %s? " file)
                                      (format "Revert buffer from file %s? " file))))
             ;; 先に更新時刻を覚える (書き換えるときの, 外で書き換わったかの確かめを, 通すため)
             (set-visited-file-modtime)
             (files--set-buffer-text (read-file-string file) #f))
           (message "")))))

(define-command (revert-buffer-quick . args)
  "Like `revert-buffer', but asks for less confirmation.
If the current buffer is visiting a file, and the buffer is not modified, no confirmation is
required.
ARGS is ignored."
  (cond ((and (buffer-file-name) (not (buffer-modified-p)))
         (revert-buffer #t #t)
         (message "Reverted buffer"))
        (else (revert-buffer #t))))

(define-command (not-modified . args)
  "Mark current buffer as unmodified, not needing to be saved.
With prefix ARG, mark buffer as modified, so \\[save-buffer] will save.

It is not a good idea to use this function in Lisp programs, because it prints a message in the
minibuffer.  Instead, use `set-buffer-modified-p'.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (null? args) (current-prefix-arg) (car args))))
    (message (if arg "Modification-flag set" "Modification-flag cleared"))
    (set-buffer-modified-p (and arg #t))
    #f))

(define-command (rename-uniquely)
  "Rename current buffer to a similar name not already taken.
This function is useful for creating multiple shell process buffers or multiple mail buffers,
etc."
  (let* ((base (buffer-name))
         (match (regexp-match-positions "<[0-9]+>$" base)))
    (if (and (pair? match)
             (not (and (buffer-file-name)
                       (equal? base (file-name-nondirectory (buffer-file-name))))))
        (set! base (substring base 0 (car (car match)))))
    (rename-buffer (generate-new-buffer-name base))
    #f))

(define (files--find-file-read-only finder filename)
  "Visit FILENAME with FINDER and make its buffer read-only."
  (if (not (file-exists? filename))
      (error "%s does not exist" filename))
  (with-current-buffer (find-file-noselect filename)
    (set-buffer-read-only #t))
  (finder filename))

(define-command (find-file-read-only . args)
  "Edit file FILENAME but don't allow changes.
Like \\[find-file], but marks buffer as read-only.
Use \\[read-only-mode] to permit editing.
ARGS is optionally the file name."
  (files--find-file-read-only find-file
                              (if (null? args) (read-file-name "Find file read-only: ") (car args))))

(define-command (find-file-read-only-other-window . args)
  "Edit file FILENAME in another window but don't allow changes.
Like \\[find-file-other-window], but marks buffer as read-only.
Use \\[read-only-mode] to permit editing.
ARGS is optionally the file name."
  (files--find-file-read-only find-file-other-window
                              (if (null? args)
                                  (read-file-name "Find file read-only other window: ")
                                  (car args))))

(define list-directory-brief-switches "-CF"
  "Switches for `list-directory' to pass to `ls' for a brief listing.")

(define list-directory-verbose-switches "-l"
  "Switches for `list-directory' to pass to `ls' for a verbose listing.")

(define-command (list-directory . args)
  "Display a list of files in or matching DIRNAME, a la `ls'.
DIRNAME is globbed by the shell if necessary.
Prefix arg (second arg if noninteractive) means supply -l switch to `ls'.
Actions controlled by variables `list-directory-brief-switches' and
`list-directory-verbose-switches'.
ARGS is optionally the directory and the prefix argument."
  (let* ((pfx (current-prefix-arg))
         (verbose (if (null? args) pfx (and (pair? (cdr args)) (cadr args))))
         (dirname (expand-file-name
                   (if (null? args)
                       (read-file-name (if pfx "List directory (verbose): " "List directory (brief): "))
                       (car args))))
         (switches (if verbose list-directory-verbose-switches list-directory-brief-switches))
         (wildcard (not (file-directory? dirname)))
         (result (call-shell-command
                  (string-append "ls " switches " -- " (if wildcard dirname (shell-quote-argument dirname)))
                  #f #f)))
    (get-buffer-create "*Directory*")
    (with-current-buffer "*Directory*"
      (set-buffer-read-only #f)
      (erase-buffer)
      (insert "Directory " dirname "\n" (cadr result))
      (goto-char (point-min)))
    (display-buffer "*Directory*")
    #f))

(define (files--show-listing files)
  "Show the `ls -al' lines of those FILES that exist in the *Directory* buffer."
  (get-buffer-create "*Directory*")
  (with-current-buffer "*Directory*"
    (set-buffer-read-only #f)
    (erase-buffer)
    (for-each (lambda (file)
                (when (file-exists? file)
                  ;; シンボリックリンクは, 指す先の時刻と大きさを出す
                  (insert (cadr (call-shell-command
                                 (string-append (if (equal? (file-chase-links file) file) "ls -al -- " "ls -alL -- ")
                                                (shell-quote-argument file))
                                 #f #f)))))
              files)
    (goto-char (point-min))
    (set-buffer-read-only #t))
  (display-buffer "*Directory*"))

(define (files--read-recover-answer file auto)
  "Ask whether to recover FILE from its auto save file AUTO.  Return #t for yes.
The listing of the two files is shown while asking.  The answer diff shows their
differences in the *Diff* buffer and asks again, and help describes the answers."
  (let ((windows (current-window-configuration))
        (prompt (string-append (translate-message (format "Recover auto save file %s? " auto))
                               "(yes, no, diff, help) "))
        (diffed #f))
    (files--show-listing (list file auto))
    (unwind-protect
        (let loop ((ask prompt))
          (let ((answer (string-downcase (string-trim (read-string ask)))))
            (cond ((equal? answer "yes") #t)
                  ((equal? answer "no") #f)
                  ((equal? answer "diff")
                   (files--show-diff file auto)
                   (set! diffed #t)
                   (loop prompt))
                  ((equal? answer "help")
                   (files--show-help "Type:
'yes' to recover auto save file,
'no' to don't recover auto save file,
'diff' to show changes between auto save file and current file,
'help' to show this help message.\n")
                   (loop prompt))
                  (else
                   (when noninteractive
                     (ding)
                     (message "Please answer `yes' or `no' or `diff' or `help'."))
                   (loop (if noninteractive
                             prompt
                             (string-append (translate-message "Please answer `yes' or `no' or `diff' or `help'.")
                                            "  " prompt)))))))
      ;; 一覧のウィンドウは閉じ, 差分は残す (Emacs と同じ)
      (set-window-configuration windows)
      (when diffed (display-buffer "*Diff*")))))

(define (files--auto-save-name file)
  "Return the auto save file name of FILE."
  (string-append (or (file-name-directory file) "") "#" (file-name-nondirectory file) "#"))

(define-command (recover-file . args)
  "Visit file FILE, but get contents from its last auto save file.
The listing of both files is shown, and the answer is read as a word: yes, no, diff
(show the differences and ask again) or help. The recovered buffer is marked as modified.
ARGS is optionally FILE."
  (let* ((file (expand-file-name (if (pair? args) (car args) (read-file-name "Recover file: "))))
         (auto (files--auto-save-name file)))
    (cond ((and (file-exists? file) (not (file-exists? auto)))
           (message "Auto save file %s does not exist" auto))
          ((not (file-newer-than-file-p auto file))
           (message "Auto-save file %s not current" auto))
          (else
           (when (files--read-recover-answer file auto)
             (find-file file)
             (files--set-buffer-text (read-file-string auto) #t))
           (message "")))))

(define-command (recover-this-file)
  "Recover the visited file from its auto save file.
See `recover-file'."
  (if (buffer-file-name)
      (recover-file (buffer-file-name))
      (message "This buffer is not visiting a file")))

(define-command (recover-session)
  "Recover auto save files from a previous session.
The session lists are shown in Dired.  Move to one and type C-c C-c
(`recover-session-finish')."
  (let ((prefix (files--session-list-prefix)))
    (unless prefix
      (error "You set `auto-save-list-file-prefix' to disable making session files"))
    (let ((dir (file-name-directory (expand-file-name prefix))))
      (unless (and (file-directory? dir)
                   (pair? (directory-files dir #f (string-append "^" (rust-regexp-quote (file-name-nondirectory prefix))))))
        (error "No previous sessions to recover"))
      (dired dir)
      (local-set-key "C-c C-c" 'recover-session-finish)
      (message "To recover a session, move to it and type C-c C-c."))))

(define (files--session-files list)
  "Return the files in the session list LIST whose auto save files still exist."
  (let loop ((lines (split-string (read-file-string list) "\n")) (files '()))
    (if (or (null? lines) (null? (cdr lines)))
        (reverse files)
        (loop (cddr lines)
              (if (file-exists? (cadr lines)) (cons (car lines) files) files)))))

(define-command (recover-session-finish)
  "Recover the files of the session list on this line of the `recover-session' buffer.
Ask about each file: y or SPC recovers it (see `recover-file'), n or DEL skips it,
! recovers it and all the rest, . recovers it and stops, and q or RET stops."
  (let ((files (files--session-files (dired-get-filename))))
    (if (null? files)
        (message "No files can be recovered from this session now")
        (let loop ((files files) (all #f))
          (when (pair? files)
            (let ((key (if all "y" (read-key (format "Recover %s? (y, n, !, ., q) " (car files))))))
              (cond ((member key '("y" " ")) (recover-file (car files)) (loop (cdr files) all))
                    ((member key '("n" "Backspace" "Delete")) (loop (cdr files) all))
                    ((equal? key "!") (loop files #t))
                    ((equal? key ".") (recover-file (car files)))
                    ((member key '("q" "Enter")) (message ""))
                    (else (loop files all)))))))))

(provide 'files)

;;; files.scm ends here

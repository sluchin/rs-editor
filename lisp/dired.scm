;;; dired.scm --- directory listings -*- scheme -*-

;; Emacs の dired.el と dired-aux.el に当たるもの (`dired`, `dired-other-window`). 一覧は, Emacs 30 と同じく `ls -al` で作る.
;; 一覧のバッファは読み込み専用で, Emacs の `dired-mode-map` のキーの多くを割り当てる (`dired--keys`). 割り当てない文字は
;; `undefined`, 数字は前置引数にする (Emacs の `suppress-keymap`).
;; 一覧は, 変えた後に作り直し (印は引き継ぐ), Emacs のように 1 行ずつ足さない.
;; `set-buffer-directory` は, 画面 (Tauri) に, dired のバッファのディレクトリ (`default-directory`) を教える.

(define dired--directories '()
  "List of (BUFFER-NAME DIRECTORY) for the Dired buffers.")

(define (dired--directory-file-name dir)
  "Return DIR without the trailing slashes (\"/\" stays)."
  (let loop ((d dir))
    (if (and (> (string-length d) 1) (equal? (substring d (- (string-length d) 1)) "/"))
        (loop (substring d 0 (- (string-length d) 1)))
        d)))

(define (dired--base-name dir)
  "Return the name of the Dired buffer for DIR (its last component; \"/\" stays)."
  (let ((m (regexp-match "([^/]+)$" dir)))
    (if m (cadr m) dir)))

(define dired--subdirs '()
  "List of (BUFFER-NAME DIRECTORIES) of the Dired buffers: the directories listed in the buffer, the first one is the top one.")

(define dired--hidden '()
  "List of (BUFFER-NAME DIRECTORIES): the subdirectories that are hidden (see `dired-hide-subdir').")

(define (dired--subdir-list)
  "Return the directories listed in the current Dired buffer, in the order of the lines."
  (let ((entry (assoc (buffer-name) dired--subdirs)))
    (if entry (cadr entry) (list (dired--directory)))))

(define (dired--set-subdir-list dirs)
  (set! dired--subdirs (cons (list (buffer-name) dirs)
                             (filter (lambda (e) (not (equal? (car e) (buffer-name)))) dired--subdirs))))

(define (dired--hide-listing dir hide)
  "Hide (or show, if HIDE is false) the lines of the listing of DIR, but its heading."
  (let ((start (dired--subdir-start dir)))
    (when start
      (let ((from (save-excursion (goto-char start) (line-end-position)))
            (to (max (save-excursion (goto-char start) (line-end-position)) (- (dired--subdir-end start) 1))))
        (outline-flag-region from to hide)))))

(define (dired--hidden-list)
  (let ((entry (assoc (buffer-name) dired--hidden))) (if entry (cadr entry) '())))

(define (dired--set-hidden dirs)
  (set! dired--hidden (cons (list (buffer-name) dirs)
                            (filter (lambda (e) (not (equal? (car e) (buffer-name)))) dired--hidden))))

(define (dired--rehide)
  "Hide again the listings that were hidden (after the buffer was filled again)."
  (let ((dirs (filter (lambda (dir) (dired--subdir-start dir)) (dired--hidden-list))))
    (dired--set-hidden dirs)
    (for-each (lambda (dir) (dired--hide-listing dir #t)) dirs)))

(define (dired--section dir)
  "Return the text of the listing of DIR: the directory, then the `ls -al' lines indented by two spaces."
  (let ((lines (filter (lambda (line) (and (not (equal? line ""))
                                           (not (string-prefix? "total " line))))
                       (split-string (directory-listing dir (dired-aux--dir-switches dir)) "\n"))))
    (if (member (buffer-name) dired--hide-details)
        (apply string-append
               (string-append "  " dir ":\n")
               (map (lambda (line)
                      (let* ((m (regexp-match (string-append "^(.{10}).*?" dired--filename-regexp "(.*)$") line))
                             (modes (if m (cadr m) "-"))
                             (full (if m (caddr m) line))
                             (arrow (string-match " -> " full))
                             (name (if (and m (equal? (substring modes 0 1) "l") arrow) (substring full 0 arrow) full)))
                        (set! dired--pending-details (cons (list (list dir name) modes) dired--pending-details))
                        (string-append "  " name "\n")))
                    lines))
        (apply string-append
               (map (lambda (line) (string-append "  " line "\n"))
                    (cons (string-append dir ":") lines))))))

(define (dired--text dirs)
  "Return the text of the Dired buffer for the directories DIRS: their listings, separated by a blank line."
  (string-join (map dired--section dirs) "\n"))

(define (dired--trivial-p name)
  "Return true if NAME is \".\", \"..\" or starts with \"#\" or \".#\" (Emacs's `dired-trivial-filenames')."
  (or (equal? name ".") (equal? name "..") (string-prefix? "#" name) (string-prefix? ".#" name)))

(define (dired--goto-first-file)
  "Move point to the name of the first nontrivial file (`dired--trivial-p'), or to the end if there is none."
  (goto-char (point-min))
  (let loop ()
    (let ((name (dired--name-here)))
      (cond ((eobp) #f)
            ((and name (not (dired--trivial-p name))) (dired--move-to-filename))
            (else (forward-line 1) (loop))))))

(define (dired--writable thunk)
  "Call THUNK with the current buffer writable, then make it read-only and unmodified again."
  (set-buffer-read-only #f)
  (unwind-protect (thunk)
    (set-buffer-read-only #t)
    (set-buffer-modified-p #f)))

(define dired-free-space 'first
  "Whether to show the free disk space on the first line of a Dired buffer: `first' shows it, #f does not.")

(define (dired--show-free-space)
  "Show the free disk space after the directory on the first line, without changing the text."
  (let ((available (and dired-free-space (get-free-disk-space (dired--current-directory)))))
    (when available
      (save-excursion
        (goto-char (point-min))
        (let ((end (line-end-position)))
          (set-preview-overlays
           (list (list (- end 1) end (string-append ": (" available " available)")))))))))

(define (dired--fill dir . subdirs)
  "Replace the text of the current buffer with the listing of DIR, and of the SUBDIRS that still exist."
  (let ((dirs (cons dir (filter (lambda (d) (and (not (equal? d dir)) (file-directory? d))) (if (pair? subdirs) (car subdirs) '())))))
    (dired--set-subdir-list dirs)
    (set! dired--pending-details '())
    (let ((text (dired--text dirs)))
      (dired--set-details-table dired--pending-details)
      (dired--writable (lambda ()
                         (delete-region (point-min) (point-max))
                         (insert text))))
    (set-buffer-directory dir)
    (dired--show-free-space)
    (dired--rehide)
    (dired--goto-first-file)))

(define (dired--live)
  "Forget the Dired buffers that no longer exist."
  (set! dired--directories
        (filter (lambda (entry) (member (car entry) (buffer-list))) dired--directories)))

(define (dired-noselect dirname)
  "Like `dired' but return the Dired buffer (its name) without selecting it.
An existing Dired buffer of the same directory is reused.
DIRNAME is the directory to list."
  (let ((dir (dired--directory-file-name (expand-file-name dirname))))
    (dired--live)
    (let ((open (filter (lambda (entry) (equal? (cadr entry) dir)) dired--directories)))
      (if (pair? open)
          (car (car open))
          (let ((name (generate-new-buffer (dired--base-name dir))))
            (set! dired--directories (cons (list name dir) dired--directories))
            (with-current-buffer name (dired--set-subdir-list (list dir)) (dired--fill dir) (dired--set-keys))
            name)))))

(define (dired--default-directory)
  "Return the directory to start from: the directory of the Dired buffer or of the visited file, or the home."
  (let ((entry (assoc (buffer-name) dired--directories))
        (file (buffer-file-name)))
    (cond (entry (string-append (cadr entry) "/"))
          (file (or (file-name-directory file) "~/"))
          (else "~/"))))

(define-command (dired . args)
  "\"Edit\" directory DIRNAME--delete, rename, print, etc. some files in it.
Interactively, read DIRNAME in the minibuffer with file name completion.
The listing is made by `ls -al'.  An existing Dired buffer of the directory is shown again.
ARGS is optionally the directory and the `ls' switches."
  (let ((dirname (if (null? args)
                     (read-file-name "Dired (directory): " (dired--default-directory))
                     (car args))))
    (switch-to-buffer (dired-noselect dirname))
    #f))

(define-command (dired-other-window . args)
  "\"Edit\" directory DIRNAME.  Like `dired' but selects in another window.
ARGS is optionally the directory and the `ls' switches."
  (let ((dirname (if (null? args)
                     (read-file-name "Dired in other window (directory): " (dired--default-directory))
                     (car args))))
    (display-buffer (dired-noselect dirname))
    (other-window 1)
    #f))

(define-command (dired-other-frame . args)
  "\"Edit\" directory DIRNAME.  Like `dired' but selects in another frame.
This editor has no frames, so it works like `dired-other-window'.
ARGS is optionally the directory and the `ls' switches."
  (apply dired-other-window args))

(define (dired--join dir name)
  (if (string-suffix? "/" dir) (string-append dir name) (string-append dir "/" name)))

(define (dired--split name)
  "Return (DIRECTORY BASE-NAME) of NAME, a name in the Dired buffer (relative to its top directory, or absolute)."
  (let ((m (regexp-match "^(.*)/([^/]*)$" name)))
    (cond ((not m) (list (dired--directory) name))
          ((string-prefix? "/" name) (list (if (equal? (cadr m) "") "/" (cadr m)) (caddr m)))
          (else (list (dired--join (dired--directory) (cadr m)) (caddr m))))))

(define (dired--relname path)
  "Return PATH (absolute) as a name in the Dired buffer: relative to its top directory if it is inside."
  (let ((top (dired--join (dired--directory) "")))
    (if (and (not (equal? top "/")) (string-prefix? top path)) (substring path (string-length top)) path)))

(define (dired--subdir-start dir)
  "Return the position of the heading line of DIR in the buffer, or #f if the buffer does not list it."
  (save-excursion
    (goto-char (point-min))
    (and (re-search-forward (string-append "^  " (regexp-quote dir) ":$") #f #t)
         (line-beginning-position))))

(define (dired--subdir-end start)
  "Return the end of the listing that begins at START: the position after its last file line."
  (save-excursion
    (goto-char start)
    (forward-line 1)
    (while (and (not (eobp)) (not (equal? (buffer-substring (line-beginning-position) (line-end-position)) "")))
      (forward-line 1))
    (point)))

(define (dired--goto-file name)
  "Move point to the name NAME in the current Dired buffer.  Return #f, without moving, if the listing has no such file."
  (let* ((parts (dired--split name))
         (start (dired--subdir-start (car parts)))
         (found (and start
                     (save-excursion
                       (goto-char start)
                       (if (dired--details-hidden-p)
                           (and (re-search-forward (string-append "^  " (regexp-quote (cadr parts)) "$")
                                                   (dired--subdir-end start) #t)
                                (+ (match-beginning 0) 2))
                           (and (re-search-forward (string-append dired--filename-regexp (regexp-quote (cadr parts)) "\\( -> .*\\)?$")
                                                   (dired--subdir-end start) #t)
                                (begin (goto-char (match-beginning 0))
                                       (re-search-forward dired--filename-regexp (line-end-position) #t)
                                       (point))))))))
    (and found (begin (goto-char found) #t))))

(define (dired--jump other file)
  "Show the Dired buffer of the directory of FILE with point on FILE.  List the directory again if FILE is missing.
OTHER is true to use another window."
  (let* ((path (dired--directory-file-name (expand-file-name file)))
         (dir (dired--directory-file-name (or (file-name-directory path) "/")))
         (dir (if (equal? dir "") "/" dir))
         (name (dired--base-name path))
         (buffer (dired-noselect dir)))
    (if other
        (begin (display-buffer buffer) (other-window 1))
        (switch-to-buffer buffer))
    (unless (or (equal? path "/") (dired--goto-file name))
      (dired--revert)
      (dired--goto-file name))
    #f))

(define (dired--jump-file)
  "Return the file `dired-jump' starts from: the visited file, the directory of a Dired buffer, or the home."
  (let ((entry (assoc (buffer-name) dired--directories))
        (file (buffer-file-name)))
    (cond (entry (cadr entry))
          (file file)
          (else (expand-file-name "~/")))))

(define-command (dired-jump . args)
  "Jump to Dired buffer corresponding to current buffer.
If in a buffer visiting a file, Dired that file's directory and
move to that file's line in the directory listing.
If the current buffer isn't visiting a file, Dired the home directory.
If in Dired already, pop up a level and go to the old directory's line.
When OTHER-WINDOW is true, jump to Dired buffer in other window.
When FILE-NAME is given, jump to its line in Dired.
ARGS is optionally the flag to use another window and the file name."
  (dired--jump (and (pair? args) (car args))
               (if (and (pair? args) (pair? (cdr args))) (cadr args) (dired--jump-file))))

(define-command (dired-jump-other-window . args)
  "Like `dired-jump' but in other window.
ARGS is optionally the file name."
  (dired--jump #t (if (pair? args) (car args) (dired--jump-file))))

(define (dired--revert)
  "List the directory of the current Dired buffer again, and return #t.  Return #f if it is not a Dired buffer.
The marks stay, and point stays on the same file (Emacs's `dired-revert')."
  (let ((entry (assoc (buffer-name) dired--directories)))
    (and entry
         (let ((point (point))
               (name (dired--name-here))
               (marks (dired--marks)))
           (dired--fill (cadr entry) (dired--subdir-list))
           (dired--put-marks marks)
           (unless (and name (dired--goto-file name))
             (goto-char (min point (point-max))))
           #t))))

(define (files--revert-dired) (dired--revert))

;;; 行とファイルの名前

(define dired--filename-regexp "[A-Z][a-z][a-z] +[0-9]+ +[0-9:]+ "
  "Regexp that ends the date of an `ls -al' line, so that the file name follows it.")

(define dired--hide-details '()
  "List of the names of the Dired buffers that hide the details (owner, size, date ...) of the files.")

(define dired--details '()
  "List of (BUFFER-NAME TABLE): TABLE is a list of ((DIRECTORY NAME) MODES) of the files of a buffer that hides the details.")

(define dired--pending-details '()
  "The details of the listings made since the last `dired--fill', in a buffer that hides the details.")

(define (dired--details-hidden-p)
  (and (member (buffer-name) dired--hide-details) #t))

(define (dired--details-table)
  (let ((entry (assoc (buffer-name) dired--details))) (if entry (cadr entry) '())))

(define (dired--set-details-table table)
  (set! dired--details (cons (list (buffer-name) table)
                             (filter (lambda (e) (not (equal? (car e) (buffer-name)))) dired--details))))

(define (dired--filename-start)
  "Return the position of the file name on the current line, or #f if the line has no file."
  (save-excursion
    (goto-char (line-beginning-position))
    (if (dired--details-hidden-p)
        (and (< (+ (line-beginning-position) 2) (line-end-position))
             (equal? (buffer-substring (+ (line-beginning-position) 1) (+ (line-beginning-position) 2)) " ")
             (not (dired--heading-p))
             (+ (line-beginning-position) 2))
        (and (re-search-forward dired--filename-regexp (line-end-position) #t)
             (point)))))

(define (dired--modes)
  "Return the mode string (like \"drwxr-xr-x\") of the file on the current line, or #f."
  (let ((start (dired--filename-start)))
    (and start
         (if (dired--details-hidden-p)
             (let ((entry (assoc (list (dired--current-directory) (buffer-substring start (line-end-position)))
                                 (dired--details-table))))
               (and entry (cadr entry)))
             (buffer-substring (+ (line-beginning-position) 2) (+ (line-beginning-position) 12))))))

(define (dired--type)
  "Return the file type character of the current line (\"-\", \"d\", \"l\" ...) or #f if it lists no file."
  (let ((modes (dired--modes)))
    (and modes (substring modes 0 1))))

(define (dired--name-at start)
  "Return the file name that starts at START, without the target of a symbolic link."
  (let ((name (buffer-substring start (line-end-position))))
    (if (and (not (dired--details-hidden-p)) (equal? (dired--type) "l"))
        (let ((arrow (string-match " -> " name)))
          (if arrow (substring name 0 arrow) name))
        name)))

(define dired--heading-regexp "^  \\(/.*\\):$")

(define (dired--heading-p)
  "Return true if the current line is the heading of a listing (the name of its directory)."
  (save-excursion
    (goto-char (line-beginning-position))
    (looking-at dired--heading-regexp)))

(define (dired--current-directory)
  "Return the directory of the listing that the current line is in (Emacs's `dired-current-directory')."
  (save-excursion
    (goto-char (line-end-position))
    (if (re-search-backward dired--heading-regexp #f #t)
        (match-string 1)
        (dired--directory))))

(define (dired--base-here)
  "Return the file name on the current line (without any directory), or #f."
  (let ((start (dired--filename-start)))
    (and start (dired--name-at start))))

(define (dired--name-here)
  "Return the file name on the current line: relative or absolute.
It is relative to the top directory of the buffer, and absolute for a listing outside of it.  Return #f if the line has no file."
  (let ((base (dired--base-here)))
    (and base
         (let ((dir (dired--current-directory)))
           (if (equal? dir (dired--directory)) base (dired--relname (dired--join dir base)))))))

(define (dired--dot-p name)
  (or (equal? name ".") (equal? name "..")))

(define (dired-get-filename . args)
  "Return the name of the file on the current line, or #f.\nWith LOCALP non-nil, relative to the top directory of the buffer; with `no-dir', without any directory.
ARGS is optionally the flag to omit the directory part and the flag to suppress errors."
  (let ((base (dired--base-here))
        (entry (assoc (buffer-name) dired--directories)))
    (and base entry
         (cond ((and (pair? args) (equal? (car args) 'no-dir)) base)
               ((and (pair? args) (car args)) (dired--name-here))
               (else (dired--join (dired--current-directory) base))))))

(define (dired--directory)
  "Return the directory of the current Dired buffer."
  (let ((entry (assoc (buffer-name) dired--directories)))
    (if entry (cadr entry) (error "Not a Dired buffer"))))

(define (dired--move-to-filename)
  (let ((start (dired--filename-start)))
    (if start (goto-char start))))

(define (dired--line-mark)
  "Return the mark (the first character) of the current line."
  (buffer-substring (line-beginning-position) (min (point-max) (+ (line-beginning-position) 1))))

;;; 移る

(define (dired--next n)
  (let loop ((left (abs n)))
    (when (> left 0)
      (forward-line (if (> n 0) 1 -1))
      (simple--skip-invisible-lines (> n 0))
      (loop (- left 1))))
  (dired--move-to-filename))

(define-command (dired-next-line . args)
  "Move down lines then position at the file name.
ARGS is optionally the prefix argument."
  (dired--next (simple--arg args))
  #f)

(define-command (dired-previous-line . args)
  "Move up lines then position at the file name.
ARGS is optionally the prefix argument."
  (dired--next (- (simple--arg args)))
  #f)

(define (dired--search-line n match? message)
  "Move to the Nth next line (previous if N is negative) for which MATCH? is true, at the file name.
Signal an error with MESSAGE, without moving, if there are not so many."
  (let ((start (point)))
    (let loop ((n n))
      (cond ((= n 0) (dired--move-to-filename))
            ((if (> n 0)
                 (begin (forward-line 1) (eobp))
                 (begin (goto-char (line-beginning-position)) (bobp)))
             (goto-char start)
             (error message))
            ((> n 0) (if (match?) (loop (- n 1)) (loop n)))
            (else (forward-line -1) (if (match?) (loop (+ n 1)) (loop n)))))))

(define-command (dired-next-dirline . args)
  "Goto ARGth next directory file line.
ARGS is optionally the prefix argument."
  (dired--search-line (simple--arg args) (lambda () (equal? (dired--type) "d")) "No more subdirectories")
  #f)

(define-command (dired-prev-dirline . args)
  "Goto ARGth previous directory file line.
ARGS is optionally the prefix argument."
  (dired--search-line (- (simple--arg args)) (lambda () (equal? (dired--type) "d")) "No more subdirectories")
  #f)

(define (dired--marked-line-p)
  (let ((mark (dired--line-mark)))
    (and (not (equal? mark " ")) (not (equal? mark "")) (dired--filename-start) #t)))

(define (dired--next-marked-file n)
  "Move to the Nth next marked file; at the end, wrap around (Emacs's `dired-next-marked-file' with WRAP)."
  (let ((start (point)))
    (condition-case nil
        (dired--search-line n dired--marked-line-p "No next marked file")
      (error
       (message "(Wraparound for next marked file)")
       (goto-char (if (> n 0) (point-min) (point-max)))
       ;; 始めの行 (終わりの行) も, 見る
       (if (> n 0) (forward-line -1))
       (condition-case nil
           (dired--search-line n dired--marked-line-p "No next marked file")
         (error (goto-char start) (error "No next marked file")))))))

(define-command (dired-next-marked-file . args)
  "Move to the ARGth next marked file, wrapping around to the beginning.
ARGS is optionally the prefix argument."
  (dired--next-marked-file (simple--arg args))
  #f)

(define-command (dired-prev-marked-file . args)
  "Move to the ARGth previous marked file, wrapping around to the end.
ARGS is optionally the prefix argument."
  (dired--next-marked-file (- (simple--arg args)))
  #f)

(define-command (dired-goto-file . args)
  "Go to line describing file FILE in this Dired buffer.
ARGS is optionally the file name."
  (let* ((dir (dired--current-directory))
         (file (dired--directory-file-name
                (expand-file-name (if (null? args)
                                      (read-file-name "Goto file: " (dired--join dir ""))
                                      (car args))
                                  dir))))
    (push-mark)
    (let ((start (point)))
      (if (dired--goto-file file)
          (point)
          (begin (goto-char start) #f)))))

;;; 印

(define (dired--mark-line char)
  "Put the mark CHAR in the first column of the current line, if it lists a file."
  (when (dired--filename-start)
    (dired--writable (lambda ()
                       (save-excursion
                         (goto-char (line-beginning-position))
                         (delete-char 1)
                         (insert char))))))

(define (dired--between-files)
  (not (dired--filename-start)))

(define (dired--repeat-over-lines n function)
  "Call FUNCTION on the next N file lines (the previous -N lines if N is negative), then move to the file name.
Like Emacs's `dired-repeat-over-lines'."
  (goto-char (line-beginning-position))
  (let loop ((n n))
    (when (and (> n 0) (not (eobp)))
      (while (and (not (eobp)) (dired--between-files)) (forward-line 1))
      (let ((next (save-excursion (forward-line 1) (point))))
        (save-excursion (function))
        (goto-char next))
      (loop (- n 1))))
  (let loop ((n n))
    (when (and (< n 0) (not (bobp)))
      (forward-line -1)
      (while (and (not (bobp)) (dired--between-files)) (forward-line -1))
      (save-excursion (function))
      (loop (+ n 1))))
  (dired--move-to-filename))

(define (dired--mark-lines char n)
  "Put CHAR on the next N file lines.  \".\" and \"..\" are not flagged for deletion."
  (dired--repeat-over-lines n (lambda ()
                                (let ((name (dired--name-here)))
                                  (when (and name (not (and (equal? char "D") (dired--dot-p name))))
                                    (dired--mark-line char)))))
  #f)

(define-command (dired-mark . args)
  "Mark the file at point in the Dired buffer, then move to the next line.
With a prefix arg, mark files on the next ARG lines (the previous lines if ARG is negative).
ARGS is optionally the prefix argument."
  (dired--mark-lines "*" (simple--arg args)))

(define-command (dired-flag-file-deletion . args)
  "In Dired, flag the current line's file for deletion, then move to the next line.
With a prefix arg, flag files on the next ARG lines.
ARGS is optionally the prefix argument."
  (dired--mark-lines "D" (simple--arg args)))

(define-command (dired-unmark . args)
  "Unmark the file at point in the Dired buffer, then move to the next line.
With a prefix arg, unmark files on the next ARG lines.
ARGS is optionally the prefix argument."
  (dired--mark-lines " " (simple--arg args)))

(define-command (dired-unmark-backward . args)
  "In Dired, move up lines and remove marks or deletion flags there.
Optional prefix ARG says how many lines to unmark/unflag; default is one line.
ARGS is optionally the prefix argument."
  (dired--mark-lines " " (- (simple--arg args))))

(define-command (dired-toggle-marks)
  "Toggle marks: marked files become unmarked, and vice versa.
Flagged files (indicated with flags such as `C' and `D', not with `*') are not affected,
and `.' and `..' are never toggled."
  (save-excursion
    (goto-char (point-min))
    (while (not (eobp))
      (let ((name (dired--name-here)))
        (when (and name (not (dired--dot-p name)))
          (cond ((equal? (dired--line-mark) " ") (dired--mark-line "*"))
                ((equal? (dired--line-mark) "*") (dired--mark-line " ")))))
      (forward-line 1)))
  #f)

(define (dired--mark-if char predicate msg)
  "Put CHAR on the lines whose file satisfies PREDICATE (called with the name, point on the line).
MSG names the kind of the files in the messages.  Return the count, or #f if it is 0 (Emacs's `dired-mark-if')."
  (let ((count 0))
    (message (cond ((equal? char " ") "Unmarking %ss...")
                   ((equal? char "D") "Flagging %ss for deletion...")
                   (else "Marking %ss..."))
             (translate-message msg))
    (save-excursion
      (goto-char (point-min))
      (while (not (eobp))
        (let ((name (dired--name-here)))
          (when (and name (predicate name) (not (equal? (dired--line-mark) char)))
            (dired--mark-line char)
            (set! count (+ count 1))))
        (forward-line 1)))
    (message (if (= count 1)
                 (cond ((equal? char " ") "%d %s unmarked")
                       ((equal? char "D") "%d %s flagged")
                       (else "%d %s marked"))
                 (cond ((equal? char " ") "%d %ss unmarked")
                       ((equal? char "D") "%d %ss flagged")
                       (else "%d %ss marked")))
             count (translate-message msg))
    (and (> count 0) count)))

(define (dired--unflag-char args char)
  "Return \" \" if there is a prefix argument (in ARGS or the current one), else CHAR."
  (if (if (pair? args) (car args) (current-prefix-arg)) " " char))

(define-command (dired-mark-directories . args)
  "Mark all directory file lines except `.' and `..'.
With prefix argument, unmark or unflag all those files.
ARGS is optionally the prefix argument."
  (dired--mark-if (dired--unflag-char args "*")
                  (lambda (name) (and (equal? (dired--type) "d") (not (dired--dot-p name))))
                  "directory file"))

(define-command (dired-mark-executables . args)
  "Mark all executable files.
With prefix argument, unmark or unflag all those files.
ARGS is optionally the prefix argument."
  (dired--mark-if (dired--unflag-char args "*")
                  (lambda (name)
                    (let ((modes (dired--modes)))
                      (and modes (equal? (substring modes 0 1) "-")
                           (string-match-p "^-..[xs]\\|^-.....[xs]\\|^-........[xs]" modes)
                           #t)))
                  "executable file"))

(define-command (dired-mark-symlinks . args)
  "Mark all symbolic links.
With prefix argument, unmark or unflag all those files.
ARGS is optionally the prefix argument."
  (dired--mark-if (dired--unflag-char args "*")
                  (lambda (name) (equal? (dired--type) "l"))
                  "symbolic link"))

(define (dired--mark-regexp regexp char)
  (dired--mark-if char
                  (lambda (name) (and (not (dired--dot-p name)) (string-match-p regexp name) #t))
                  "matching file"))

(define-command (dired-mark-files-regexp . args)
  "Mark all files matching REGEXP for use in later commands.
A prefix argument means to unmark them instead.  `.' and `..' are never marked.
ARGS is optionally the regexp and the mark."
  (let* ((unmark (current-prefix-arg))
         (regexp (if (pair? args)
                     (car args)
                     (read-string (if unmark "Unmark files (regexp): " "Mark files (regexp): ")))))
    (dired--mark-regexp regexp (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                                     (unmark " ")
                                     (else "*")))))

(define-command (dired-flag-files-regexp . args)
  "In Dired, flag all files containing the specified REGEXP for deletion.
`.' and `..' are never flagged.
ARGS is optionally the regexp."
  (dired--mark-regexp (if (pair? args) (car args) (read-string "Flag for deletion (regexp): ")) "D"))

(define dired-garbage-files-regexp "\\.\\(aux\\|bak\\|dvi\\|log\\|orig\\|rej\\|toc\\)\\'"
  "Regular expression to match \"garbage\" files for `dired-flag-garbage-files'.")

(define-command (dired-flag-garbage-files)
  "Flag for deletion all files that match `dired-garbage-files-regexp'."
  (dired--mark-regexp dired-garbage-files-regexp "D"))

(define-command (dired-flag-backup-files . args)
  "Flag all backup files (names ending with `~') for deletion.
With prefix argument, unmark or unflag these files.
ARGS is optionally the prefix argument."
  (dired--mark-if (dired--unflag-char args "D")
                  (lambda (name) (and (not (equal? (dired--type) "d")) (string-suffix? "~" name)))
                  "backup file"))

(define-command (dired-flag-auto-save-files . args)
  "Flag for deletion files whose names suggest they are auto save files.
A prefix argument says to unmark or unflag those files instead.
ARGS is optionally the prefix argument."
  (dired--mark-if (dired--unflag-char args "D")
                  (lambda (name)
                    (and (not (equal? (dired--type) "d"))
                         (> (string-length name) 1)
                         (string-prefix? "#" name) (string-suffix? "#" name)))
                  "auto save file"))

(define (dired--unmark-all mark)
  "Remove MARK (or any mark if it is #f) from every file, and report the count."
  (let ((count 0))
    (save-excursion
      (goto-char (point-min))
      (while (not (eobp))
        (let ((old (dired--line-mark)))
          (when (and (dired--filename-start)
                     (not (equal? old " "))
                     (or (not mark) (equal? old mark)))
            (dired--mark-line " ")
            (set! count (+ count 1))))
        (forward-line 1)))
    (message (if (= count 1) "%d mark removed" "%d marks removed") count))
  #f)

(define-command (dired-unmark-all-marks)
  "Remove all marks from all files in the Dired buffer."
  (dired--unmark-all #f))

(define-command (dired-unmark-all-files . args)
  "Remove a specific mark (or any mark) from every file.
After this command, type the mark character to remove, or type RET to remove all marks.
ARGS is optionally the old mark."
  (let ((key (if (pair? args)
                 (car args)
                 ;; Emacs は, 問いをエコー領域に出し, 読んだ後に消す
                 (let ((key (begin (message "Remove marks (RET means all): ")
                                   (read-key "Remove marks (RET means all): "))))
                   (message "")
                   key))))
    (dired--unmark-all (if (member key '("Enter" "RET" "C-m")) #f key))))

(define (dired--marked char)
  "Return the file names (without the directory) of the lines marked with CHAR."
  (save-excursion
    (goto-char (point-min))
    (let loop ((names '()))
      (if (eobp)
          (reverse names)
          (let ((name (and (equal? (dired--line-mark) char) (dired--name-here))))
            (forward-line 1)
            (loop (if name (cons name names) names)))))))

(define (dired--marks)
  "Return a list of (NAME MARK) of the marked lines."
  (save-excursion
    (goto-char (point-min))
    (let loop ((marks '()))
      (if (eobp)
          marks
          (let* ((name (dired--name-here))
                 (mark (dired--line-mark))
                 (next (if (and name (not (equal? mark " ")))
                           (cons (list name mark) marks)
                           marks)))
            (forward-line 1)
            (loop next))))))

(define (dired--put-marks marks)
  "Put back MARKS (a list of (NAME MARK)) on the lines of the names."
  (save-excursion
    (for-each (lambda (entry)
                (when (dired--goto-file (car entry))
                  (dired--mark-line (cadr entry))))
              marks)))

;;; 一覧を作り直す

(define (dired--anchor skip)
  "Return the name of the first file at or after the current line that is not in SKIP, or #f.
Emacs inserts a new entry before this line."
  (save-excursion
    (goto-char (line-beginning-position))
    (let loop ()
      (if (eobp)
          #f
          (let ((name (dired--name-here)))
            (if (and name (not (member name skip)))
                name
                (begin (forward-line 1) (loop))))))))

(define (dired--names)
  "Return the names of the files in the current Dired buffer, in the order of the lines."
  (save-excursion
    (goto-char (point-min))
    (let loop ((names '()))
      (if (eobp)
          (reverse names)
          (let* ((name (dired--name-here))
                 (next (if name (cons name names) names)))
            (forward-line 1)
            (loop next))))))

(define (dired--order order anchor new)
  "Return ORDER (a list of names) with NEW put before ANCHOR (or at the end if ANCHOR is not in it)."
  (let ((rest (filter (lambda (name) (not (member name new))) order)))
    (if (and anchor (member anchor rest))
        (apply append (map (lambda (name) (if (equal? name anchor) (append new (list name)) (list name))) rest))
        (append rest new))))

(define (dired--reorder order)
  "Move the lines of the files in ORDER, one after another, to the end of their listing.
Names the listing does not have are skipped.  Emacs keeps the order of the lines
and inserts a new entry at point, instead of sorting the names again."
  (dired--writable
   (lambda ()
     (for-each (lambda (name)
                 (when (dired--goto-file name)
                   (let* ((start (line-beginning-position))
                          (end (min (point-max) (+ (line-end-position) 1)))
                          (text (buffer-substring start end)))
                     (delete-region start end)
                     (goto-char start)
                     (while (and (not (eobp))
                                 (not (equal? (buffer-substring (line-beginning-position) (line-end-position)) "")))
                       (forward-line 1))
                     (if (and (eobp) (not (bolp))) (insert "\n"))
                     (insert text))))
               order))))

(define (dired--relist marks . place)
  "List the directory again, keep the order of the lines, then put MARKS (a list of (NAME MARK)) back.
PLACE is (ANCHOR NAMES): the lines of NAMES go before the line of ANCHOR.  Point stays on the same file;
if it is gone, point goes to ANCHOR (the next file that remains)."
  (let ((name (dired--name-here))
        (order (dired--names)))
    (dired--fill (dired--directory) (dired--subdir-list))
    (dired--reorder (if (pair? place)
                        (dired--order order (car place) (cadr place))
                        order))
    (dired--put-marks marks)
    (cond ((and name (dired--goto-file name)) #t)
          ((and (pair? place) (car place) (dired--goto-file (car place))) #t)
          (else (dired--goto-first-file)))))

(define (dired--others marks names)
  (filter (lambda (entry) (not (member (car entry) names))) marks))

(define (dired--fresh-line dir base)
  "Return the `ls' line of the file BASE in DIR, or #f if there is no such file."
  (let loop ((lines (split-string (directory-listing dir (dired-aux--dir-switches dir)) "\n")))
    (cond ((null? lines) #f)
          ((let ((m (regexp-match (string-append "^(.{10}).*?" dired--filename-regexp "(.*)$") (car lines))))
             (and m (equal? (car (split-string (caddr m) " -> ")) base)))
           (car lines))
          (else (loop (cdr lines))))))

(define-command (dired-do-redisplay . args)
  "Redisplay all marked (or next ARG) files.
If on a subdir line, redisplay that subdirectory.  Otherwise, the lines of the other files stay as they are:
a file that is gone is removed from the buffer.
ARGS is ignored."
  (let ((names (if (dired--heading-p) '() (dired--marked-or-current))))
    (if (or (dired--details-hidden-p) (dired--heading-p))
        (dired--relist (dired--marks))
        (let ((here (dired--name-here)))
          (for-each
           (lambda (name)
             (when (dired--goto-file name)
               (let* ((parts (dired--split name))
                      (fresh (dired--fresh-line (car parts) (cadr parts)))
                      (start (line-beginning-position))
                      (end (line-end-position)))
                 (dired--writable
                  (lambda ()
                    (if fresh
                        (begin (delete-region (+ start 2) end)
                               (goto-char (+ start 2))
                               (insert fresh))
                        (begin
                          (delete-region start (min (point-max) (+ end 1)))
                          (error "Reading directory: No such file or directory, %s" (cadr parts)))))))))
           names)
          (unless (and here (dired--goto-file here))
            (unless (and (pair? names) (dired--goto-file (car (reverse names))))
              (dired--goto-first-file))))))
  #f)

(define-command (dired-do-kill-lines . args)
  "Remove all marked lines, or the next ARG lines.
The files or directories on those lines are _not_ deleted.  Only the Dired listing is affected.
To restore the removals, use \\[revert-buffer].
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (pair? args) (car args) (current-prefix-arg))))
    (if arg
        (if (dired--heading-p)
            (dired-kill-subdir)
            (let loop ((n (prefix-numeric-value arg)))
              (cond ((= n 0) (dired--move-to-filename))
                    ((not (dired--filename-start)) (error "Can only kill file lines"))
                    (else
                     (let ((listed (dired--name-here)))
                       (when (and listed (equal? (dired--type) "d") (not (dired--dot-p (dired--base-here))))
                         (let ((dir (dired--join (dired--current-directory) (dired--base-here))))
                           (when (and (dired--subdir-start dir) (not (equal? dir (dired--directory))))
                             (save-excursion (dired-kill-subdir dir))))))
                     (dired--writable (lambda ()
                                        (delete-region (line-beginning-position)
                                                       (save-excursion (forward-line 1) (point)))))
                     (if (< n 0) (forward-line -1))
                     (loop (if (> n 0) (- n 1) (+ n 1)))))))
        (let ((count 0))
          (save-excursion
            (goto-char (point-min))
            (while (not (eobp))
              (if (and (equal? (dired--line-mark) "*") (dired--filename-start))
                  (begin
                    (dired--writable (lambda ()
                                       (delete-region (line-beginning-position)
                                                      (save-excursion (forward-line 1) (point)))))
                    (set! count (+ count 1)))
                  (forward-line 1))))
          (message (if (= count 1) "Killed %d line." "Killed %d lines.") count))))
  #f)

;;; ファイルを消す・写す・名前を変える

(define (dired--next-names n)
  "Return the names of the next N files (the previous -N files if N is negative), starting at this line."
  (save-excursion
    (let ((names '()))
      (dired--repeat-over-lines n (lambda ()
                                    (let ((name (dired--name-here)))
                                      (if name (set! names (cons name names))))))
      (if (> n 0) (reverse names) names))))

(define (dired--marked-or-current)
  "Return the files to operate on: for the prefix argument.
With a numeric prefix argument, the next ARG files; with another prefix argument, the current file; else the files marked with `*', or the current file."
  (let ((arg (current-prefix-arg))
        (marked (dired--marked "*")))
    (cond ((and arg (not (pair? arg)))
           (let ((names (dired--next-names (prefix-numeric-value arg))))
             (if (null? names) (error "No file on this line") names)))
          ((and (not arg) (pair? marked)) marked)
          ((dired--name-here) (list (dired--name-here)))
          (else (error "No file on this line")))))

(define (dired--mark-prompt names)
  "Return the name of the files NAMES in a prompt: the name, \"[next N files]\" or \"* [N files]\" (Emacs's `dired-mark-prompt')."
  (let ((arg (current-prefix-arg)))
    (cond ((= (length names) 1) (car names))
          ((integer? arg) (format "[next %d files]" arg))
          (else (format "* [%d files]" (length names))))))

(define (dired--delete names)
  "Ask, then delete the files NAMES (names in the directory of the current Dired buffer)."
  (let ((dir (dired--directory)))
    (when (yes-or-no-p (format "Delete %s " (dired--mark-prompt names)))
      (message "Deleting... ")
      (for-each (lambda (name)
                  (let ((path (string-append dir "/" name)))
                    (if (file-directory? path) (delete-directory path #t) (delete-file path))))
                names)
      (message "Deleting...done")
      (dired--relist (dired--others (dired--marks) names) (dired--anchor names) '()))))

(define-command (dired-do-flagged-delete . args)
  "In Dired, delete the files flagged for deletion.
ARGS is ignored."
  (let ((names (dired--marked "D")))
    (if (null? names)
        (message "(No deletions requested)")
        (dired--delete names)))
  #f)

(define-command (dired-do-delete . args)
  "Delete all marked (or next ARG) files.
ARGS is ignored."
  (dired--delete (dired--marked-or-current))
  #f)

(define (dired--target dir name prompt)
  "Read the target with PROMPT.  For one file NAME, return its absolute name (inside the directory if it is one).
For several files (NAME is #f), return the directory.
DIR is the directory that a relative name starts from."
  (let* ((typed (read-file-name prompt (dired--join (dired--current-directory) "")))
         (target (dired--directory-file-name (expand-file-name typed dir))))
    (cond ((not name)
           (if (file-directory? target) target (error "Target must be a directory: %s" target)))
          ((file-directory? target) (string-append target "/" name))
          (else target))))

(define (dired--transfer verb prompt operate keep-mark rename-p)
  "Copy or move the marked (or current) files.  OPERATE takes the source and the target.
KEEP-MARK is the mark of the new lines, or #f.
PROMPT is the format of the prompt.
RENAME-P is true to rename, false to copy or link.
VERB is the word shown in the messages."
  (let* ((dir (dired--directory))
         (names (dired--marked-or-current))
         (marks (dired--marks))
         (anchor (dired--anchor (if rename-p names (list))))
         (one (and (= (length names) 1) (car names)))
         (target (dired--target dir one (format (translate-message prompt) (dired--mark-prompt names)))))
    (let loop ((rest names) (done 0))
      (when (pair? rest)
        (message "%s: %d of %d" (translate-message verb) (+ done 1) (length names))
        (operate (string-append dir "/" (car rest))
                 (if (= (length names) 1) target (string-append target "/" (car rest))))
        (loop (cdr rest) (+ done 1))))
    (message (if (= (length names) 1) "%s: %d file done" "%s: %d files done")
             (translate-message verb) (length names))
    (let ((new (dired--relname target)))
      (dired--relist (keep-mark marks names new)
                     anchor
                     (if (and (= (length names) 1)
                              (dired--subdir-start (dired--directory-file-name (or (file-name-directory target) ""))))
                         (list new)
                         (list)))
      ;; Emacs moves point to the file renamed in the same directory
      (if (and rename-p (= (length names) 1)) (dired--goto-file new)))
    #f))

(define-command (dired-do-copy . args)
  "Copy all marked (or next ARG) files, or copy the current file.
ARGS is ignored."
  (dired--transfer "Copy" "Copy %s to: " (lambda (from to) (copy-file from to))
                   (lambda (marks names new) (cons (list new "C") (dired--others marks names)))
                   #f))

(define-command (dired-do-rename . args)
  "Rename all marked (or next ARG) files, or rename the current file.
ARGS is ignored."
  (dired--transfer "Move" "Rename %s to: " (lambda (from to) (rename-file from to))
                   (lambda (marks names new)
                     (map (lambda (entry)
                            (if (member (car entry) names) (list new (cadr entry)) entry))
                          marks))
                   #t))

(define-command (dired-create-directory . args)
  "Create a directory called DIRECTORY.
ARGS is optionally the directory."
  (let* ((current (dired--current-directory))
         (target (expand-file-name (if (null? args)
                                       (read-file-name "Create directory: " (dired--join current ""))
                                       (car args))
                                   current)))
    (let ((anchor (dired--anchor (list))))
      (make-directory target)
      (dired--relist (dired--marks) anchor
                     (if (dired--subdir-start (dired--directory-file-name (or (file-name-directory target) "")))
                         (list (dired--relname target))
                         (list)))))
  #f)

(define-command (dired-copy-filename-as-kill . args)
  "Copy names of marked (or next ARG) files into the kill ring.
If there are several names, they will be separated by a space, and file names that have
spaces or quote characters in them will be quoted (with double quotes).
With a zero prefix arg, use the absolute file name of each marked file.
ARGS is optionally the argument used instead of the prefix argument."
  (let* ((arg (if (pair? args) (car args) (current-prefix-arg)))
         (dir (dired--directory))
         (marked (let ((marked (dired--marked "*")))
                   (if (pair? marked) marked (list (or (dired--name-here) (error "No file on this line"))))))
         (names (cond ((or (not arg) (pair? arg)) marked)
                      ((= (prefix-numeric-value arg) 0)
                       (map (lambda (name) (string-append dir "/" name)) marked))
                      (else (dired--next-names (prefix-numeric-value arg)))))
         (text (if (= (length names) 1)
                   (car names)
                   (string-join (map (lambda (name)
                                       (if (string-match-p "[ \"']" name) (format "%S" name) name))
                                     names)
                                " "))))
    (unless (equal? text "")
      (kill-new text)
      (message "%s" text)))
  #f)

;;; ファイルを開く

(define (dired--file-for-visit)
  (or (dired-get-filename) (error "No file on this line")))

(define-command (dired-find-file)
  "In Dired, visit the file or directory named on this line."
  (let ((file (dired--file-for-visit)))
    (switch-to-buffer (if (file-directory? file) (dired-noselect file) (find-file-noselect file))))
  #f)

(define-command (dired-find-file-other-window)
  "In Dired, visit this file or directory in another window."
  (let ((file (dired--file-for-visit)))
    (if (file-directory? file) (dired-other-window file) (find-file-other-window file)))
  #f)

(define-command (dired-display-file)
  "In Dired, display this file or directory in another window."
  (display-buffer (find-file-noselect (dired--file-for-visit)))
  #f)

(define-command (dired-view-file)
  "In Dired, examine a file in View mode.  A directory is shown with Dired."
  (let ((file (dired--file-for-visit)))
    (if (file-directory? file) (dired file) (view-file file)))
  #f)

(define-command (dired-up-directory)
  "Run Dired on the parent directory of the current directory, with point on the directory."
  (let* ((dir (dired--directory))
         (up (dired--directory-file-name (or (file-name-directory dir) "/"))))
    (unless (equal? dir "/")
      (switch-to-buffer (dired-noselect (if (equal? up "") "/" up)))
      (dired--goto-file (dired--base-name dir))))
  #f)

;;; キー

(define dired--keys
  '(("n" dired-next-line) ("SPC" dired-next-line) ("C-n" dired-next-line) ("p" dired-previous-line)
    ("S-SPC" dired-previous-line) ("C-p" dired-previous-line)
    (">" dired-next-dirline) ("<" dired-prev-dirline) ("j" dired-goto-file)
    ("M-}" dired-next-marked-file) ("* C-n" dired-next-marked-file)
    ("M-{" dired-prev-marked-file) ("* C-p" dired-prev-marked-file)
    ("RET" dired-find-file) ("e" dired-find-file) ("f" dired-find-file) ("o" dired-find-file-other-window)
    ("C-o" dired-display-file) ("v" dired-view-file) ("^" dired-up-directory) ("q" quit-window)
    ("m" dired-mark) ("* m" dired-mark) ("u" dired-unmark) ("* u" dired-unmark)
    ("DEL" dired-unmark-backward) ("* DEL" dired-unmark-backward)
    ("U" dired-unmark-all-marks) ("* !" dired-unmark-all-marks)
    ("M-DEL" dired-unmark-all-files) ("* ?" dired-unmark-all-files)
    ("t" dired-toggle-marks) ("* t" dired-toggle-marks)
    ("* *" dired-mark-executables) ("* /" dired-mark-directories) ("* @" dired-mark-symlinks)
    ("* %" dired-mark-files-regexp) ("% m" dired-mark-files-regexp) ("% d" dired-flag-files-regexp)
    ("% &" dired-flag-garbage-files)
    ("d" dired-flag-file-deletion) ("x" dired-do-flagged-delete) ("#" dired-flag-auto-save-files)
    ("~" dired-flag-backup-files) ("D" dired-do-delete) ("C" dired-do-copy) ("R" dired-do-rename)
    ("+" dired-create-directory) ("g" revert-buffer) ("l" dired-do-redisplay) ("k" dired-do-kill-lines)
    ("w" dired-copy-filename-as-kill)
    ("H" dired-do-hardlink) ("S" dired-do-symlink) ("Y" dired-do-relsymlink)
    ("M" dired-do-chmod) ("G" dired-do-chgrp) ("O" dired-do-chown) ("T" dired-do-touch)
    ("!" dired-do-shell-command) ("X" dired-do-shell-command) ("&" dired-do-async-shell-command)
    ("=" dired-diff) ("y" dired-show-file-type) ("s" dired-sort-toggle-or-edit)
    ("* N" dired-number-of-marked-files) ("* c" dired-change-marks) ("% g" dired-mark-files-containing-regexp)
    ("h" describe-mode) ("a" dired-find-alternate-file) ("W" browse-url-of-dired-file) ("E" dired-do-open) ("F" dired-do-find-marked-files)
    ("L" dired-do-load) ("B" dired-do-byte-compile) ("I" dired-do-info) ("N" dired-do-man) ("P" dired-do-print)
    ("Z" dired-do-compress) ("c" dired-do-compress-to) ("." dired-clean-directory)
    ("A" dired-do-find-regexp) ("Q" dired-do-find-regexp-and-replace)
    ("% R" dired-do-rename-regexp) ("% r" dired-do-rename-regexp) ("% C" dired-do-copy-regexp)
    ("% H" dired-do-hardlink-regexp) ("% S" dired-do-symlink-regexp) ("% Y" dired-do-relsymlink-regexp)
    ("% l" dired-downcase) ("% u" dired-upcase) ("?" dired-summary)
    ("i" dired-maybe-insert-subdir) ("$" dired-hide-subdir) ("M-$" dired-hide-all)
    ("C-M-n" dired-next-subdir) ("C-M-p" dired-prev-subdir) ("C-M-u" dired-tree-up) ("C-M-d" dired-tree-down)
    ("M-G" dired-goto-subdir) ("* s" dired-mark-subdir-files) ("(" dired-hide-details-mode) ("C-x C-q" dired-toggle-read-only)
    (": d" epa-dired-do-decrypt) (": e" epa-dired-do-encrypt) (": s" epa-dired-do-sign) (": v" epa-dired-do-verify)
    ("M-s a C-s" dired-do-isearch) ("M-s a C-M-s" dired-do-isearch-regexp)
    ("M-s f C-s" dired-isearch-filenames) ("M-s f C-M-s" dired-isearch-filenames-regexp)
    ("C-/" dired-undo) ("C-_" dired-undo) ("C-x u" dired-undo))
  "The keys of the Dired buffers (part of Emacs's `dired-mode-map').")

(define (dired--set-keys)
  "Give the current Dired buffer its keys.
The other printable characters are `undefined', and the digits and `-' make a prefix argument (like Emacs's `suppress-keymap')."
  (let loop ((code 33))
    (when (< code 127)
      (let ((key (char-to-string code)))
        (cond ((and (>= code 48) (<= code 57)) (local-set-key key 'digit-argument))
              ((equal? key "-") (local-set-key key 'negative-argument))
              ((not (or (assoc key dired--keys) (member key '("*" "%" ":"))))
               (local-set-key key 'undefined))))
      (loop (+ code 1))))
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) dired--keys))

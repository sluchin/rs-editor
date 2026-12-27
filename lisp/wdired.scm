;;; wdired.scm --- rename the files by editing a Dired buffer -*- scheme -*-

;; Emacs の wdired.el に当たるもの. Dired のバッファで `C-x C-q` を押すと, ファイルの名前 (と, シンボリックリンクの先) を
;; 書き換えられる. `C-c C-c` でその通りにファイルの名前を変え, `C-c ESC` (`C-c C-k`) で取り消す.
;; Emacs と違い, 名前の外 (印, 権限, 日付) は読み込み専用にしない. 書き換えても, 名前だけが使われる.
;; 権限は, `wdired-allow-to-change-permissions` が真のときだけ, 書き換えた通りに `chmod` する. `lisp/dired-aux.scm` の後に読む.

(define wdired--state '()
  "List of (BUFFER-NAME OLD-TEXT OLD-POINT OLD-MARKS OLD-FILES) of the buffers in WDired mode.
OLD-FILES is a list of (LINE-NUMBER NAME LINK-TARGET) of the lines that list a file.")

(define wdired-confirm-overwrite #t
  "Whether to ask before overwriting an existing file when it is renamed.")

(define wdired-create-parent-directories #t
  "If non-nil, create parent directories of destination files.")

(define wdired-keep-marker-rename #t
  "Controls marking of renamed files.  If true, the new files keep the marks of the old ones.")

(define wdired-allow-to-redirect-links #t
  "If non-nil, the target of the symbolic links can be changed also.")

(define wdired-allow-to-change-permissions #f
  "If non-nil, the permissions bits of the files can be changed too (with `chmod' when the edit is finished).")

(define wdired--mode-regexp "^.\\([-r]\\)\\([-w]\\)\\([-xsS]\\)\\([-r]\\)\\([-w]\\)\\([-xsS]\\)\\([-r]\\)\\([-w]\\)\\([-xtT]\\)$")

(define (wdired--mode-bits modes)
  "Return the number of the permission string MODES (like \"-rwxr-sr-T\"), or #f if it is not valid."
  (and modes
       (string-match wdired--mode-regexp modes)
       (let loop ((i 1) (bits 0))
         (if (= i 10)
             bits
             (let* ((c (substring modes i (+ i 1)))
                    (group (quotient (- i 1) 3))
                    (place (modulo (- i 1) 3))
                    (weight (* (list-ref (list 64 8 1) group) (list-ref (list 4 2 1) place)))
                    (special (list-ref (list 2048 1024 512) group)))
               (loop (+ i 1)
                     (+ bits
                        (cond ((equal? c "-") 0)
                              ((member c '("r" "w" "x")) weight)
                              ((member c '("s" "t")) (+ weight special))
                              (else special)))))))))

(define (wdired--entry) (assoc (buffer-name) wdired--state))

(define (wdired--mode-p) (and (wdired--entry) #t))

(define (wdired--link-target)
  "Return the target of the symbolic link listed on the current line, or #f."
  (and (not (dired--details-hidden-p))
       (equal? (dired--type) "l")
       (let* ((start (dired--filename-start))
              (name (buffer-substring start (line-end-position)))
              (arrow (string-match " -> " name)))
         (and arrow (substring name (+ arrow 4))))))

(define (wdired--files)
  "Return a list of (LINE-NUMBER NAME LINK-TARGET) of the lines that list a file."
  (save-excursion
    (goto-char (point-min))
    (let loop ((files '()))
      (if (eobp)
          (reverse files)
          (let ((name (dired--name-here)))
            (let ((next (if name (cons (list (line-number-at-pos) name (wdired--link-target) (dired--modes)) files) files)))
              (forward-line 1)
              (loop next)))))))

(define (wdired--restore-keys)
  (dired--set-keys))

(define-command (wdired-self-insert . args)
  "Insert the character typed; in the permission bits of a file line, replace the bit at point instead.
ARGS is ignored."
  (let ((char (format "%s" last-command-event))
        (column (- (point) (line-beginning-position))))
    (if (and (>= column 3) (< column 12) (dired--modes) (not (dired--details-hidden-p)))
        (begin
          (set-inhibit-read-only #t)
          (unwind-protect
              (begin (delete-char 1) (insert char))
            (set-inhibit-read-only #f)))
        (insert char)))
  #f)

(define (wdired--set-keys)
  "Give the current buffer the keys of WDired mode: the characters are inserted again."
  (let loop ((code 33))
    (when (< code 127)
      (local-set-key (char-to-string code) #f)
      (loop (+ code 1))))
  (local-set-key "SPC" #f)
  (when wdired-allow-to-change-permissions
    (for-each (lambda (key) (local-set-key key 'wdired-self-insert))
              '("r" "w" "x" "s" "S" "t" "T" "-")))
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("S-SPC" #f) ("DEL" delete-backward-char) ("M-DEL" backward-kill-word)
              ("M-}" forward-paragraph) ("M-{" backward-paragraph)
              ("C-M-n" forward-list) ("C-M-p" backward-list) ("C-M-u" backward-up-list) ("C-M-d" down-list)
              ("M-$" undefined) ("M-G" undefined) ("* C-n" undefined) ("* C-p" undefined)
              ("C-x C-s" wdired-finish-edit) ("C-c C-c" wdired-finish-edit) ("C-c C-k" wdired-abort-changes)
              ("C-c ESC" wdired-abort-changes) ("C-x C-q" wdired-exit)
              ("RET" undefined) ("C-j" undefined) ("C-o" undefined)
              ("C-p" wdired-previous-line) ("C-n" wdired-next-line)
              ("<up>" wdired-previous-line) ("<down>" wdired-next-line))))

(define (wdired--move-to-name)
  (let ((start (dired--filename-start)))
    (if start (goto-char start))))

(define-command (wdired-next-line . args)
  "Move down lines then position at the file name.
ARGS is optionally the prefix argument."
  (forward-line (simple--arg args))
  (wdired--move-to-name)
  #f)

(define-command (wdired-previous-line . args)
  "Move up lines then position at the file name.
ARGS is optionally the prefix argument."
  (forward-line (- (simple--arg args)))
  (wdired--move-to-name)
  #f)

(define-command (dired-toggle-read-only)
  "Edit Dired buffer with Wdired, or make it read-only.
Toggle between Dired and Wdired modes."
  (if (wdired--mode-p)
      (wdired-exit)
      (wdired-change-to-wdired-mode))
  #f)

(define (wdired--protect)
  "Protect the parts of each file line other than the file name.
They are the text before the name (the mark, the permissions and the date), the arrow and the target of a link (unless `wdired-allow-to-redirect-links' is true), and the last character of the buffer.
Like Emacs, the protection of a line begins after the first change of that line.  The text before the name is
front-sticky, so that nothing is inserted at the beginning of the line, and rear-nonsticky, so that the name can
be extended at its beginning.  The other lines (the headings and the empty lines) are not protected."
  (save-excursion
    (goto-char (point-min))
    (while (not (eobp))
      (let ((bol (line-beginning-position))
            (eol (line-end-position))
            (start (dired--filename-start))
            (name (dired--name-here)))
        (when (and start name (not (member (dired--base-name name) '("." ".."))))
          (put-read-only-text bol start #t #t #t)
          (when (and (not (dired--details-hidden-p)) (equal? (dired--type) "l") (not wdired-allow-to-redirect-links))
            (let ((arrow (string-match " -> " (buffer-substring start eol))))
              (when arrow (put-read-only-text (+ start arrow) eol #f #f #t))))
          #f))
      (forward-line 1)))
  (when (> (point-max) (point-min))
    (put-read-only-text (- (point-max) 1) (point-max) #f #f #t)))

(define-command (wdired-change-to-wdired-mode)
  "Put a Dired buffer in Writable Dired (WDired) mode.
In WDired mode, you can edit the names of the files in the buffer and the target of the links.
After typing \\[wdired-finish-edit], the editor modifies the files and directories to reflect your edits."
  (unless (assoc (buffer-name) dired--directories) (error "Not a Dired buffer"))
  (set! wdired--state (cons (list (buffer-name) (buffer-substring (point-min) (point-max)) (point)
                                  (dired--marks) (wdired--files))
                            (filter (lambda (e) (not (equal? (car e) (buffer-name)))) wdired--state)))
  (wdired--set-keys)
  (set-buffer-read-only #f)
  (wdired--protect)
  (set-buffer-modified-p #f)
  (message "Press C-c C-c when finished or C-c ESC to abort changes")
  #f)

(define (wdired--change-to-dired-mode)
  "Change the mode back to Dired."
  (unless (wdired--mode-p) (error "Not a Wdired buffer"))
  (remove-text-properties (point-min) (point-max) '(read-only nil))
  (set-buffer-read-only #t)
  (wdired--restore-keys)
  (set! wdired--state (filter (lambda (e) (not (equal? (car e) (buffer-name)))) wdired--state)))

(define-command (wdired-abort-changes)
  "Abort changes and return to `dired-mode'."
  (let ((entry (wdired--entry)))
    (unless entry (error "Not a Wdired buffer"))
    (set-buffer-read-only #f)
    (remove-text-properties (point-min) (point-max) '(read-only nil))
    (erase-buffer)
    (insert (list-ref entry 1))
    (goto-char (min (list-ref entry 2) (point-max)))
    (wdired--change-to-dired-mode)
    (set-buffer-modified-p #f)
    (message "Changes aborted")
    #f))

(define (wdired--do-renames renames)
  "Rename the files, RENAMES is a list of (OLD NEW) absolute names, in parallel.
Return (ERRORS SUCCESSFUL-NEWS)."
  (let loop ((renames renames) (residue '()) (progress #f) (errors 0) (done '()))
    (cond
     ((and (null? renames) (null? residue)) (list errors done))
     ((null? renames) (loop residue '() #f errors done))
     (else
      (let* ((rename (car renames))
             (rest (cdr renames))
             (new (cadr rename)))
        (cond
         ((let find ((l rest)) (cond ((null? l) #f) ((equal? (cadr (car l)) new) #t) (else (find (cdr l)))))
          (error "Trying to rename 2 files to the same name"))
         ((let find ((l rest)) (cond ((null? l) #f) ((equal? (car (car l)) new) #t) (else (find (cdr l)))))
          (loop rest (cons rename residue) progress errors done))
         ((and (let find ((l residue)) (cond ((null? l) #f) ((equal? (car (car l)) new) #t) (else (find (cdr l)))))
               (file-exists? new))
          (if (or progress (pair? rest))
              (loop rest (cons rename residue) progress errors done)
              (let ((tmp (string-append new "." (number->string (random 100000)))))
                (message "Circular renaming: using temporary file name")
                (loop (cons (list (car rename) tmp) rest) (cons (list tmp new) residue) progress errors done))))
         (else
          (let ((result
                 (condition-case err
                     (begin
                       (when (and wdired-create-parent-directories
                                  (not (file-exists? (or (file-name-directory new) "."))))
                         (message "Creating directory for file %s" new)
                         (make-directory (file-name-directory new) #t))
                       (if (and (file-exists? new) wdired-confirm-overwrite)
                           (if (y-or-n-p (format "File %s already exists; overwrite? " new))
                               (begin (delete-file new) (rename-file (car rename) new) #t)
                               (error "File already exists"))
                           (begin (rename-file (car rename) new) #t)))
                   (error (message "Rename `%s' to `%s' failed: %s" (car rename) new (error-message-string err)) #f))))
            (if result
                (loop rest residue #t errors (cons new done))
                (loop rest residue #t (+ errors 1) done))))))))))

(define (wdired--shell command directory)
  "Run the shell COMMAND in DIRECTORY, and signal an error if it fails."
  (let ((result (call-shell-command (string-append command " 2>&1") #f directory)))
    (unless (= (car result) 0) (error "%s" (string-trim (cadr result))))))

(define (wdired--ln-command target file)
  "Return the shell command that makes FILE a symbolic link to TARGET."
  (string-append "ln -s -- " (shell-quote-argument target) " " (shell-quote-argument file)))

(define-command (wdired-finish-edit)
  "Actually rename files based on your editing in the Dired buffer."
  (let ((entry (wdired--entry)))
    (unless entry (error "Not a Wdired buffer"))
    (let* ((old-files (list-ref entry 4))
           (old-marks (list-ref entry 3))
           (top (dired--directory))
           (changes #f)
           (errors 0)
           (renamed '())
           (deleted '()))
      (when (not (= (length (split-string (buffer-string) "\n")) (length (split-string (list-ref entry 1) "\n"))))
        (error "Lines were added or removed"))
      (for-each
       (lambda (old)
         (save-excursion
           (goto-char (point-min))
           (forward-line (- (car old) 1))
           (let* ((base (dired--base-here))
                  (dir (dired--current-directory))
                  (new (and base (not (equal? base "")) (dired--relname (dired--join dir base))))
                  (link (wdired--link-target))
                  (path (lambda (name) (expand-file-name name top))))
             ;; the permissions
             (when (and wdired-allow-to-change-permissions (list-ref old 3))
               (let ((bits (wdired--mode-bits (dired--modes))))
                 (when (and bits (not (equal? (dired--modes) (list-ref old 3))))
                   (set! changes #t)
                   (condition-case err
                       (wdired--shell (format "chmod %o -- %s" bits (shell-quote-argument (path (cadr old)))) top)
                     (error (set! errors (+ errors 1))
                            (message "Setting permissions of `%s' failed: %s" (cadr old) (error-message-string err)))))))
             ;; the target of a link
             (when (and wdired-allow-to-redirect-links (caddr old) link (not (equal? link (caddr old))))
               (set! changes #t)
               (condition-case err
                   (let ((file (path (cadr old))))
                     (delete-file file)
                     (condition-case failed
                         (wdired--shell (wdired--ln-command link file) top)
                       (error
                        ;; put the old link back
                        (wdired--shell (wdired--ln-command (caddr old) file) top)
                        (signal (car failed) (cdr failed)))))
                 (error (set! errors (+ errors 1))
                        (message "Link `%s' failed: %s" (cadr old) (error-message-string err)))))
             (cond ((and base (equal? new (cadr old))))
                   ((not base) #f)
                   ((equal? base "")
                    (set! changes #t)
                    (set! deleted (cons (cadr old) deleted)))
                   (else
                    (set! changes #t)
                    (set! renamed (cons (list (path (cadr old)) (path new)) renamed)))))))
       old-files)
      (let ((result (wdired--do-renames (reverse renamed))))
        (set! errors (+ errors (car result)))
        (let ((marks (if wdired-keep-marker-rename
                         (filter (lambda (m) (not (assoc (expand-file-name (car m) top) renamed))) old-marks)
                         '()))
              (moved (if wdired-keep-marker-rename
                         (filter (lambda (x) x)
                                 (map (lambda (r)
                                        (let ((old (assoc (dired--relname (car r)) old-marks)))
                                          (and old (member (cadr r) (cadr result))
                                               (list (dired--relname (cadr r)) (cadr old)))))
                                      renamed))
                         '())))
          (wdired--change-to-dired-mode)
          (if changes
              (begin
                (set-buffer-modified-p #f)
                (dired--revert)
                (dired--put-marks (append marks moved)))
              (begin
                (message "(No changes to be performed)")
                (dired--revert)))
          (for-each (lambda (name)
                      (when (dired--goto-file name) (dired--mark-line "D")))
                    (reverse deleted))
          (when (> errors 0) (message "%d actions failed" errors))
          (set-buffer-modified-p #f)
          #f)))))

(define-command (wdired-exit)
  "Exit wdired and return to Dired mode.
Just return to Dired mode if there are no changes.  Otherwise, ask a yes-or-no question whether to save
or cancel changes, and proceed depending on the answer."
  (if (buffer-modified-p)
      (if (y-or-n-p (format "Buffer %s modified; save changes? " (buffer-name)))
          (wdired-finish-edit)
          (wdired-abort-changes))
      (begin
        (wdired--change-to-dired-mode)
        (set-buffer-modified-p #f)
        (message "(No changes need to be saved)")))
  #f)

(provide 'wdired)

;;; wdired.scm ends here

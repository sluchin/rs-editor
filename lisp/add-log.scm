;;; add-log.scm --- change log entries -*- scheme -*-

;; Emacs の add-log.el のうち, ChangeLog に項目を足すコマンド (`C-x 4 a`). 起動のときに読む (core/src/scheme/loadup.rs).

(define user-full-name (or (getenv "USER") "")
  "The full name of the user, written in change log entries.")

(define user-mail-address
  (string-append (or (getenv "USER") "") "@localhost")
  "The mail address of the user, written in change log entries.")

(define change-log-default-name "ChangeLog"
  "The name of the change log file.")

(define (add-log--find-change-log directory)
  "Return the change log of DIRECTORY or of the nearest directory above it, or one in DIRECTORY."
  (let loop ((dir directory))
    (let ((file (string-append dir change-log-default-name))
          (up (file-name-directory (substring dir 0 (- (string-length dir) 1)))))
      (cond ((file-exists? file) file)
            ((or (not up) (equal? up dir)) (string-append directory change-log-default-name))
            (else (loop up))))))

(define (add-log--current-defun)
  "Return the name of the definition around point, or #f."
  (save-excursion
    (end-of-line)
    (and (re-search-backward "^\\((def[a-z-]*[ \t]+(?\\|\\(\\(pub\\|async\\) \\)*\\(fn\\|function\\) \\)\\([^ \t\n()<]+\\)" #f #t)
         (match-string 5))))

(define (add-log--add-item name defun)
  "Add an item for the file NAME and the definition DEFUN under the header at the start of the buffer."
  (goto-char (point-min))
  (forward-line 2)
  (if (and defun (looking-at (string-append "\t\\* " (regexp-quote name) "[ :]")))
      (begin
        ;; 同じファイルの項目の最後の行の次に足す
        (let loop ()
          (forward-line 1)
          (when (looking-at "\t[^*]") (loop)))
        (insert "\t(" defun "): \n")
        (backward-char 1))
      (begin
        (insert "\t* " name (if defun (string-append " (" defun ")") "") ": \n\n")
        (backward-char 2))))

(define-command (add-change-log-entry-other-window)
  "Add an entry to the change log for the current file and definition, in another window."
  (let* ((file (buffer-file-name))
         (name (if file (file-name-nondirectory file) (buffer-name)))
         (defun (add-log--current-defun))
         (log (add-log--find-change-log
               (file-name-as-directory
                (expand-file-name (or (buffer-default-directory) (dired--default-directory))))))
         (header (string-append (format-time-string "%Y-%m-%d") "  " user-full-name
                                "  <" user-mail-address ">")))
    (find-file-other-window log)
    (goto-char (point-min))
    (unless (looking-at (regexp-quote header))
      (insert header "\n\n"))
    (add-log--add-item name defun)
    #f))

(provide 'add-log)

;;; add-log.scm ends here

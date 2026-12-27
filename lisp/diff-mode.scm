;;; diff-mode.scm --- viewing unified diffs -*- scheme -*-

;; Emacs の diff-mode.el のうち, 見るための部分. 起動のときに読む (core/src/scheme/loadup.rs).

(define diff-font-lock-keywords
  '(("^(diff|index|\\+\\+\\+|---) .*$" "diff-header")
    ("^@@.*$" "diff-hunk-header")
    ("^\\+(?!\\+\\+ ).*$" "diff-added")
    ("^-(?!-- ).*$" "diff-removed"))
  "The regexps of the screen and the faces of a diff.")

(define (diff-mode--move regexp count)
  "Move to the COUNT-th match of REGEXP after point, or before it if COUNT is negative."
  (let ((start (point)))
    (if (> count 0) (end-of-line) (beginning-of-line))
    (if (if (> count 0)
            (re-search-forward regexp #f #t count)
            (re-search-backward regexp #f #t (- count)))
        (beginning-of-line)
        (begin (goto-char start) (message "No more differences")))))

(define-command (diff-hunk-next . args)
  "Move to the next hunk.  ARGS is optionally the number of hunks."
  (diff-mode--move "^@@" (simple--arg args)))

(define-command (diff-hunk-prev . args)
  "Move to the previous hunk.  ARGS is optionally the number of hunks."
  (diff-mode--move "^@@" (- (simple--arg args))))

(define-command (diff-file-next . args)
  "Move to the next file.  ARGS is optionally the number of files."
  (diff-mode--move "^--- " (simple--arg args)))

(define-command (diff-file-prev . args)
  "Move to the previous file.  ARGS is optionally the number of files."
  (diff-mode--move "^--- " (- (simple--arg args))))

(define (diff-mode--source-line)
  "Return (FILE LINE) for the line of point in the new version of the diff."
  (save-excursion
    (let ((target (line-number-at-pos)))
      (beginning-of-line)
      (end-of-line)
      (unless (re-search-backward "^@@ -[0-9,]+ \\+\\([0-9]+\\)" #f #t) (error "No hunk here"))
      (let ((line (string->number (match-string 1)))
            (header (line-number-at-pos)))
        (forward-line 1)
        (let loop ((n (+ header 1)))
          (when (< n target)
            (unless (looking-at "-") (set! line (+ line 1)))
            (forward-line 1)
            (loop (+ n 1))))
        (unless (re-search-backward "^\\+\\+\\+ \\(b/\\)?\\([^\t\n]+\\)" #f #t) (error "No file name here"))
        (list (match-string 2) line)))))

(define-command (diff-goto-source)
  "Visit the file of the hunk at point, at the line of point."
  (let* ((source (diff-mode--source-line))
         (file (car source))
         (root (if (equal? (buffer-name) "*vc-diff*") vc--dir (vc--root (vc--directory)))))
    (find-file-other-window (if (and root (not (file-exists? file))) (string-append root file) file))
    (goto-char (point-min))
    (forward-line (- (cadr source) 1))
    #f))

(define (diff-mode)
  "Set up the current buffer to show a diff: colors, read-only, and the keys n p N P RET q."
  (set-major-mode-name 'diff-mode)
  (for-each (lambda (k) (highlight-regexp (car k) (cadr k) 0 #t)) diff-font-lock-keywords)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("n" diff-hunk-next) ("p" diff-hunk-prev) ("N" diff-file-next) ("P" diff-file-prev)
              ("RET" diff-goto-source) ("q" quit-window)))
  (set-buffer-read-only #t))

(define-command (diff . args)
  "Show the differences between the files OLD and NEW in the *Diff* buffer.
ARGS is optionally OLD and NEW."
  (let* ((old (if (pair? args) (car args) (read-file-name "Diff original file: ")))
         (new (if (pair? args) (cadr args) (read-file-name "Diff new file: "))))
    (files--show-diff (expand-file-name old) (expand-file-name new))
    #f))

(provide 'diff-mode)

;;; diff-mode.scm ends here

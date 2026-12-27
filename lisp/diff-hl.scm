;;; diff-hl.scm --- mark the lines changed since the last commit -*- scheme -*-

;; GNU ELPA の diff-hl.el に当たるもの. 最後のコミットから変わった行の左の余白に, 印を出す.
;; 起動のときに読む (core/src/scheme/loadup.rs). 印は, バッファが本文の位置で覚える (`set-line-changes`).
;; 全てのバッファのモードは, 初めから入っている (core/src/editor.rs). 画面のアプリは, 入力を待つ間に, 1 秒ごとに `diff-hl-tick` を呼ぶ. 保存していないバッファの印は, 保存するまで行に付いて動く.

(define diff-hl--git-directories '()
  "List of (DIRECTORY GIT-DIRECTORY) for the directories known to be in a Git repository.")

(define diff-hl-updates-per-tick 5
  "The largest number of buffers whose marks `diff-hl-tick' computes at a time.")

(define (diff-hl--git directory words)
  "Run git with WORDS in DIRECTORY without taking its locks.  Return its output, or #f if it fails."
  (let ((result (vc--git-status directory (cons "--no-optional-locks" words))))
    (if (equal? (car result) 0) (cadr result) #f)))

(define (diff-hl--git-directory directory)
  "Return the Git directory of the repository of DIRECTORY, or #f."
  (let ((known (assoc directory diff-hl--git-directories)))
    (if known
        (cadr known)
        (let ((output (diff-hl--git directory '("rev-parse" "--absolute-git-dir"))))
          (and output
               (let ((found (string-trim output)))
                 (set! diff-hl--git-directories (cons (list directory found) diff-hl--git-directories))
                 found))))))

(define (diff-hl--key file git-directory)
  "Return a string that changes when FILE, or the last commit recorded in GIT-DIRECTORY, changes."
  (format "%s %s %s"
          (file-modification-time file)
          (file-modification-time (string-append git-directory "/index"))
          (file-modification-time (string-append git-directory "/logs/HEAD"))))

(define (diff-hl--hunk line)
  "Return (LINE COUNT KIND) for LINE, the header of a hunk of a diff without context, or #f."
  (let ((match (regexp-match "^@@ -[0-9]+(?:,([0-9]+))? \\+([0-9]+)(?:,([0-9]+))? @@" line)))
    (and match
         (let ((old (if (cadr match) (string->number (cadr match)) 1))
               (start (string->number (caddr match)))
               (new (if (list-ref match 3) (string->number (list-ref match 3)) 1)))
           (cond ((= new 0) (list (+ start 1) 1 'delete))
                 ((= old 0) (list start new 'insert))
                 (else (list start new 'change)))))))

(define (diff-hl--changes file)
  "Return the list of the changes of FILE since the last commit, each (LINE COUNT KIND)."
  (let ((output (diff-hl--git (file-name-directory file)
                              (list "diff" "--no-ext-diff" "--no-color" "-U0" "HEAD" "--" file))))
    (if output (filter (lambda (hunk) hunk) (map diff-hl--hunk (split-string output "\n"))) '())))

(define (diff-hl--on-p)
  "Return true if the current buffer visits an existing file and shows the marks."
  (and (buffer-file-name)
       (or (global-minor-mode-p 'diff-hl) (buffer-minor-mode-p 'diff-hl))
       (file-exists? (buffer-file-name))))

(define (diff-hl--stale-key)
  "Return the new key of the marks of the current buffer, or #f if its marks are up to date.
The marks of a modified buffer are left alone until it is saved."
  (let ((key (line-changes-key)))
    (and (not (buffer-modified-p))
         (not (equal? key "none"))
         (let* ((file (buffer-file-name))
                (git (diff-hl--git-directory (file-name-directory file)))
                (new (if git (diff-hl--key file git) "none")))
           (and (not (equal? key new)) new)))))

(define (diff-hl-update)
  "Compute the marks of the changed lines of the current buffer again, if they may have changed.
Return a list whose element is true if the marks changed, or #f if there was nothing to do."
  (if (diff-hl--on-p)
      (let ((key (diff-hl--stale-key)))
        (and key
             (list (set-line-changes key (if (equal? key "none") '() (diff-hl--changes (buffer-file-name)))))))
      (and (pair? (line-changes))
           (list (set-line-changes #f '())))))

(define (diff-hl-tick)
  "Update the marks of the changed lines of the buffers that visit a file.
Return the number of the buffers whose marks changed."
  (let loop ((names (buffer-list)) (left diff-hl-updates-per-tick) (count 0))
    (if (or (null? names) (= left 0))
        count
        (let ((result (and (buffer-file-name (car names))
                           (with-current-buffer (car names) (diff-hl-update)))))
          (loop (cdr names)
                (if result (- left 1) left)
                (if (and result (car result)) (+ count 1) count))))))

(define-command (diff-hl-mode . args)
  "Toggle the marks of the lines changed since the last commit in the current buffer.
ARGS is optionally the argument that turns the mode on or off."
  (let ((on (modes--command args 'diff-hl #f "Diff-Hl mode")))
    (diff-hl-update)
    on))

(define-command (global-diff-hl-mode . args)
  "Toggle the marks of the lines changed since the last commit in all buffers.
ARGS is optionally the argument that turns the mode on or off."
  (let ((on (modes--command args 'diff-hl #t "Global Diff-Hl mode")))
    (diff-hl-tick)
    on))

(define (diff-hl--go forward)
  "Go to the next changed part if FORWARD is true, else to the previous one."
  (diff-hl-update)
  (let* ((here (line-beginning-position))
         (starts (filter (lambda (start)
                           (and (>= start (point-min)) (<= start (point-max))
                                (if forward (> start here) (< start here))))
                         (map car (line-changes)))))
    (when (null? starts) (user-error "No further hunks found"))
    (goto-char (if forward (car starts) (car (reverse starts))))))

(define-command (diff-hl-next-hunk)
  "Go to the beginning of the next part changed since the last commit."
  (diff-hl--go #t))

(define-command (diff-hl-previous-hunk)
  "Go to the beginning of the previous part changed since the last commit."
  (diff-hl--go #f))

(global-set-key "C-x v ]" 'diff-hl-next-hunk)
(global-set-key "C-x v [" 'diff-hl-previous-hunk)

(provide 'diff-hl)

;;; diff-hl.scm ends here

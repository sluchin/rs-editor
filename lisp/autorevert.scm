;;; autorevert.scm --- revert buffers when their files change on disk -*- scheme -*-

;; Emacs の autorevert.el に当たるもの. `auto-revert-mode` (バッファ) と `global-auto-revert-mode` (全てのバッファ) が
;; 入っていると, ファイルが外で書き換わったときに, 書き換えていないバッファを読み直す.
;; 画面のアプリとターミナルのアプリは, 入力を待つ間に, 1 秒ごとに `auto-revert-tick` を呼ぶ.
;; `auto-revert-tick` は, `auto-revert-interval` 秒たったときだけ, `auto-revert-buffers` を動かす.

(define auto-revert-interval 5
  "Time, in seconds, between the checks of the files that Auto-Revert mode watches.")

(define auto-revert-verbose #t
  "When false, Auto-Revert mode shows no message when it reverts a buffer.")

(define global-auto-revert-non-file-buffers #f
  "When true, Global Auto-Revert mode also reverts the Dired buffers when their directory changes.")

(define auto-revert--last-check 0
  "The time of the last check made by `auto-revert-tick'.")

(define auto-revert--directory-times '()
  "List of (BUFFER-NAME TIME): the modification time of the directory of each Dired buffer when it was last seen.")

(define (auto-revert--after-mode on)
  "When the mode was turned ON, check the files at once, like Emacs does.  Return ON."
  (if on (auto-revert-buffers))
  on)

(define-command (auto-revert-mode . args)
  "Toggle reverting the buffer when its file changes on disk (Auto-Revert mode) in the current buffer.
A modified buffer is not reverted.  With a positive argument, turn it on; with zero or a negative one, turn it off.
ARGS is optionally the argument that turns the mode on or off."
  (auto-revert--after-mode (modes--command args 'auto-revert #f "Auto-Revert mode")))

(define-command (global-auto-revert-mode . args)
  "Toggle Auto-Revert mode in all buffers that visit a file.
With `global-auto-revert-non-file-buffers' true, it also reverts the Dired buffers.
ARGS is optionally the argument that turns the mode on or off."
  (auto-revert--after-mode (modes--command args 'auto-revert #t "Global Auto-Revert mode")))

(define (auto-revert--file-stale-p)
  "Return true if the current buffer is not modified and its file on disk is newer than its text."
  (let ((file (buffer-file-name)))
    (and file
         (file-exists? file)
         (not (buffer-modified-p))
         (not (verify-visited-file-modtime)))))

(define (auto-revert--dired-stale-p)
  "Return true if the current buffer is a Dired buffer whose directory changed since it was last seen.
The first time a Dired buffer is seen, it only remembers the time."
  (let ((entry (assoc (buffer-name) dired--directories)))
    (and entry
         (file-directory? (cadr entry))
         (let ((now (file-modification-time (cadr entry)))
               (seen (assoc (buffer-name) auto-revert--directory-times)))
           (set! auto-revert--directory-times
                 (cons (list (buffer-name) now)
                       (filter (lambda (e) (not (equal? (car e) (buffer-name)))) auto-revert--directory-times)))
           (and seen (not (equal? (cadr seen) now)))))))

(define (auto-revert--revert)
  "Revert the current buffer without asking, and say so unless `auto-revert-verbose' is false."
  (let ((name (buffer-name)))
    (revert-buffer #t #t)
    (if auto-revert-verbose (message "Reverting buffer `%s'." name))))

(define (auto-revert-buffers)
  "Revert the buffers that Auto-Revert mode watches and whose files (or directories) changed on disk.
Return the number of the buffers reverted."
  (let ((count 0))
    (for-each
     (lambda (name)
       (with-current-buffer name
         (let ((global (global-minor-mode-p 'auto-revert)))
           (when (or (buffer-minor-mode-p 'auto-revert) global)
             (cond ((buffer-file-name)
                    (when (auto-revert--file-stale-p)
                      (auto-revert--revert)
                      (set! count (+ count 1))))
                   ((and (or global-auto-revert-non-file-buffers (buffer-minor-mode-p 'auto-revert))
                         (auto-revert--dired-stale-p))
                    (auto-revert--revert)
                    (set! count (+ count 1))))))))
     (buffer-list))
    count))

(define (auto-revert-tick)
  "Call `auto-revert-buffers' if `auto-revert-interval' seconds have passed since the last check.
Return the number of the buffers reverted."
  (let ((now (current-time)))
    (if (>= (- now auto-revert--last-check) auto-revert-interval)
        (begin (set! auto-revert--last-check now)
               (auto-revert-buffers))
        0)))

(provide 'autorevert)

;;; autorevert.scm ends here

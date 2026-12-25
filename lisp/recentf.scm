;;; recentf.scm --- keep track of recently opened files -*- scheme -*-

;; Emacs の recentf.el に当たるもの (`recentf-mode`, `recentf-open`, `recentf-open-files`).
;; `kill-emacs-hook` が無いので, 一覧は変わるたびに `recentf-save-file` に書く.

(define recentf-max-saved-items 20
  "Maximum number of items of the recent list that are saved.")

(define recentf-save-file "~/.rseditor.d/recentf"
  "File in which to save the recent list.")

(define recentf-list '()
  "List of recently opened files, the most recent first.")

(define recentf--enabled #f
  "Non-nil while `recentf-mode' is on.")

(define (recentf--take items n)
  "Return the first N elements of ITEMS."
  (if (or (null? items) (<= n 0))
      '()
      (cons (car items) (recentf--take (cdr items) (- n 1)))))

(define (recentf-load-list)
  "Read the recent list from `recentf-save-file', leaving out the files that no longer exist."
  (let ((file (expand-file-name recentf-save-file)))
    (when (file-exists? file)
      (set! recentf-list (filter file-exists? (read (read-file-string file)))))))

(define-command (recentf-save-list)
  "Save the recent list in `recentf-save-file'."
  (let ((file (expand-file-name recentf-save-file)))
    (make-directory (file-name-directory file))
    (write-file-string file (format "%S\n" (recentf--take recentf-list recentf-max-saved-items)))))

(define (recentf-add-file filename)
  "Add FILENAME, or move it, to the beginning of the recent list, and save the list."
  (let ((file (expand-file-name filename)))
    (unless (and (pair? recentf-list) (equal? (car recentf-list) file))
      (set! recentf-list
            (recentf--take (cons file (filter (lambda (old) (not (equal? old file))) recentf-list))
                           recentf-max-saved-items))
      (recentf-save-list))))

(define (recentf-track-opened-file)
  "Add the file of the current buffer to the recent list."
  (when (buffer-file-name)
    (recentf-add-file (buffer-file-name))))

(define-command (recentf-mode . args)
  "Toggle keeping a list of the recently opened files (Recentf mode).
With a positive argument, turn it on; with zero or a negative one, turn it off.
The list is kept in `recentf-save-file' across sessions.
ARGS is optionally the argument that turns the mode on or off."
  (let ((on (if (null? args) (not recentf--enabled) (> (car args) 0))))
    (cond ((and on (not recentf--enabled))
           (recentf-load-list)
           (add-hook 'find-file-hook 'recentf-track-opened-file)
           (add-hook 'after-save-hook 'recentf-track-opened-file))
          ((and (not on) recentf--enabled)
           (recentf-save-list)
           (remove-hook 'find-file-hook 'recentf-track-opened-file)
           (remove-hook 'after-save-hook 'recentf-track-opened-file)))
    (set! recentf--enabled on)
    (message (if on "Recentf mode enabled" "Recentf mode disabled"))))

(define-command (recentf-open . args)
  "Visit FILE from the recent list, reading it in the minibuffer with completion.
Turn on `recentf-mode' if it is off.
ARGS is optionally the file name."
  (find-file
   (if (pair? args)
       (car args)
       (begin
         (unless recentf--enabled (recentf-mode 1))
         (completing-read "Open recent file: " recentf-list #f #t)))))

(define recentf--files '()
  "The files listed in the *Open Recent* buffer, from the top.")

;; 一覧の始めの行 (ファイルは, ここから 1 行に 1 つ)
(define recentf--first-line 4)

(define (recentf--visit file)
  "Close the *Open Recent* buffer and visit FILE."
  (kill-buffer "*Open Recent*")
  (find-file file))

(define-command (recentf-open-files-action)
  "Visit the file on the current line of the *Open Recent* buffer, or close it on [Cancel]."
  (let ((n (- (line-number-at-pos) recentf--first-line)))
    (cond ((and (>= n 0) (< n (length recentf--files))) (recentf--visit (list-ref recentf--files n)))
          ((string-prefix? "[Cancel]" (buffer-substring (line-beginning-position) (line-end-position)))
           (recentf-cancel-dialog)))))

(define-command (recentf-cancel-dialog)
  "Close the *Open Recent* buffer without opening a file."
  (kill-buffer "*Open Recent*")
  (message "Dialog canceled"))

(define-command (recentf-open-most-recent-file . args)
  "Visit the Nth most recent file of the list; 0 means the tenth.
Interactively, N is the digit that was typed.
ARGS is optionally the repeat count."
  (let* ((digit (if (pair? args) (car args) (simple--event-digit)))
         (n (if (= digit 0) 10 digit))
         (files (if (equal? (buffer-name) "*Open Recent*") recentf--files recentf-list)))
    (cond ((> n (length files)) (error "Not that many recent files"))
          ((equal? (buffer-name) "*Open Recent*") (recentf--visit (list-ref files (- n 1))))
          (else (find-file (list-ref files (- n 1)))))))

(define-command (recentf-open-files)
  "Show the recent list in the *Open Recent* buffer, to open one of the files.
Type the digit of a file, or move to its line and type RET; q cancels."
  (when (null? recentf-list)
    (error "There is no recent file to open"))
  (set! recentf--files recentf-list)
  (switch-to-buffer "*Open Recent*")
  (set-buffer-read-only #f)
  (erase-buffer)
  (insert "Click on a file, or type the corresponding digit key, to open it.\n")
  (insert "Click on Cancel or type q to cancel.\n\n")
  (let loop ((files recentf--files) (n 1))
    (when (pair? files)
      (insert (if (<= n 10) (format "  [%d] %s\n" (modulo n 10) (car files)) (format "  %s\n" (car files))))
      (loop (cdr files) (+ n 1))))
  (insert "\n[Cancel]")
  (goto-char (point-min))
  (forward-line (- recentf--first-line 1))
  (forward-char 2)
  (set-buffer-modified-p #f)
  (set-buffer-read-only #t)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("RET" recentf-open-files-action) ("q" recentf-cancel-dialog)
              ("n" next-line) ("p" previous-line)))
  (for-each (lambda (key) (local-set-key key 'recentf-open-most-recent-file))
            '("0" "1" "2" "3" "4" "5" "6" "7" "8" "9")))

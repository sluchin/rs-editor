;;; desktop.scm --- save the status of the editor between sessions -*- scheme -*-

;; Emacs の desktop.el に当たるもの (`desktop-save-mode`, `desktop-save`, `desktop-read`, `desktop-clear`, `desktop-remove`).
;; 保存するのは, ファイルと Dired のバッファ, ポイントの位置, 選んでいたバッファ, ウィンドウの分け方.
;; 保存する内容は Scheme のデータで, `read` で読む (Emacs のように, 評価はしない).

(define desktop-base-file-name ".rseditor.desktop"
  "Name of the file in which the desktop is saved, without directory.")

(define desktop-dirname #f
  "The directory of the desktop file in use, or #f when none has been read or saved.")

(define desktop--enabled #f
  "Non-#f while `desktop-save-mode' is on.")

(define-command (desktop-save-mode . args)
  "Toggle saving the buffers from one session to another (Desktop Save mode).
While the mode is on, the files being visited, the Dired buffers, the positions
and the current buffer are saved when the editor exits.  They are restored at
the next start if the init file has (desktop-save-mode 1).
With a positive argument, turn it on; otherwise turn it off.
ARGS is optionally that argument."
  (set! desktop--enabled (if (null? args) (not desktop--enabled) (> (car args) 0)))
  (message (if desktop--enabled "Desktop-Save mode enabled" "Desktop-Save mode disabled")))

(define (desktop--file dir)
  "Return the name of the desktop file in DIR."
  (expand-file-name desktop-base-file-name dir))

(define (desktop--directory dir)
  "Return DIR as an absolute directory name, ending in a slash."
  (let ((full (expand-file-name dir)))
    (if (string-suffix? "/" full) full (string-append full "/"))))

(define (desktop--entry name)
  "Return (FILE POSITION) for the buffer NAME, or #f if it is not saved."
  (let* ((dired (assoc name dired--directories))
         (file (if dired (cadr dired) (buffer-file-name name))))
    (and file (list file (with-current-buffer name (point))))))

(define (desktop--window-map state f)
  "Return the window state STATE with the buffer name of each window replaced by (F name)."
  (if (eq? (car state) 'window)
      (list 'window (f (cadr state)) (caddr state))
      (list (car state) (cadr state)
            (desktop--window-map (caddr state) f)
            (desktop--window-map (list-ref state 3) f))))

(define (desktop--data)
  "Return what is saved: the current file, the list of (FILE POSITION) and the windows.
A window of a buffer visiting a file is saved with the name of the file."
  (let ((current (desktop--entry (buffer-name))))
    (list (and current (car current))
          (filter (lambda (entry) entry) (map desktop--entry (buffer-list)))
          (desktop--window-map (window-state-get)
                               (lambda (name)
                                 (let ((entry (desktop--entry name)))
                                   (if entry (car entry) name)))))))

(define-command (desktop-save . args)
  "Save the state of the editor in a desktop file in directory DIRNAME.
Interactively, read DIRNAME in the minibuffer.
ARGS is optionally the directory and, if non-#f, not to show a message."
  (let* ((dirname (if (pair? args)
                      (car args)
                      (read-file-name "Directory to save desktop file in: "
                                      (or desktop-dirname user-emacs-directory))))
         (dir (desktop--directory dirname)))
    (unless (file-directory? dir)
      (make-directory dir))
    (write-file-string (desktop--file dir) (format "%S\n" (desktop--data)))
    (set! desktop-dirname dir)
    (unless (and (pair? args) (pair? (cdr args)) (cadr args))
      (message "Desktop saved in %s" dir))))

(define (desktop--restore-file entry)
  "Visit the file of ENTRY and move to its position.  Return #f if it is missing or cannot be read."
  (let ((file (car entry)))
    (and (file-exists? file)
         (condition-case err
             (let ((buffer (find-file-noselect file)))
               (with-current-buffer buffer (goto-char (cadr entry)))
               buffer)
           (error (message "Desktop: %s: %s" file (error-message-string err))
                  #f)))))

(define (desktop--report restored failed)
  "Tell how many buffers were RESTORED and how many FAILED."
  (cond ((= failed 0)
         (message (if (= restored 1) "Desktop: %d buffer restored." "Desktop: %d buffers restored.")
                  restored))
        (else
         (message (if (= restored 1)
                      "Desktop: %d buffer restored, %d failed to restore."
                      "Desktop: %d buffers restored, %d failed to restore.")
                  restored failed))))

(define-command (desktop-read . args)
  "Read the desktop file in directory DIRNAME and visit the files saved in it.
Without DIRNAME, look in `user-emacs-directory'.  Files that no longer exist are
left out.
ARGS is optionally the directory."
  (let* ((dir (desktop--directory (if (pair? args) (car args) user-emacs-directory)))
         (file (desktop--file dir)))
    (if (not (file-exists? file))
        (message "No desktop file.")
        (let* ((data (read (read-file-string file)))
               (current (car data))
               (windows (if (pair? (cddr data)) (caddr data) #f))
               (buffers '())
               (restored 0)
               (failed 0)
               (selected #f))
          (for-each (lambda (entry)
                      (let ((buffer (desktop--restore-file entry)))
                        (cond (buffer
                               (set! restored (+ restored 1))
                               (set! buffers (cons (list (car entry) buffer) buffers))
                               (when (equal? (car entry) current) (set! selected buffer)))
                              (else (set! failed (+ failed 1))))))
                    (cadr data))
          (when selected (switch-to-buffer selected))
          (when windows
            (window-state-put
             (desktop--window-map windows
                                  (lambda (saved)
                                    (let ((found (assoc saved buffers)))
                                      (if found (cadr found) saved))))))
          (set! desktop-dirname dir)
          (desktop--report restored failed)))))

(define-command (desktop-remove)
  "Delete the desktop file in `desktop-dirname', and forget the directory."
  (when desktop-dirname
    (let ((file (desktop--file desktop-dirname)))
      (set! desktop-dirname #f)
      (when (file-exists? file)
        (delete-file file)))))

(define-command (desktop-clear)
  "Kill all the buffers except *scratch* and *Messages*, and keep one window."
  (for-each (lambda (name)
              (unless (member name '("*scratch*" "*Messages*"))
                (kill-buffer name)))
            (buffer-list))
  (delete-other-windows))

(define (desktop--kill)
  "Save the desktop when the editor exits, if `desktop-save-mode' is on.
Ask first when there is no desktop file yet."
  (when desktop--enabled
    (let ((dir (or desktop-dirname (desktop--directory user-emacs-directory))))
      (when (or (file-exists? (desktop--file dir))
                (y-or-n-p "Save desktop? "))
        (desktop-save dir #t)))))

(add-hook 'kill-emacs-hook 'desktop--kill)

(define (desktop--after-init no-desktop)
  "Restore the desktop after the init file, or turn the mode off if NO-DESKTOP."
  (cond (no-desktop (set! desktop--enabled #f))
        ((and desktop--enabled
              (file-exists? (desktop--file user-emacs-directory)))
         (desktop-read))))

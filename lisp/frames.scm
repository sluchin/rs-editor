;;; frames.scm --- frames that take turns on the screen -*- scheme -*-

;; Emacs の frame.el のうち, フレームのコマンド (C-x 5). 端末版の Emacs と同じく, 1 度に 1 つのフレームを
;; 画面全体に出す. フレームは, ウィンドウの配置とタブの組. 起動のときに読む (core/src/scheme/loadup.rs).

(define frame--list '()
  "The frames, in order.  Each is (NAME CONFIGURATION TABS CURRENT-TAB); only NAME is up to date
for the selected frame.")

(define frame--current 0
  "The index (from 0) of the selected frame.")

(define frame--counter 1
  "The number in the name of the last frame made.")

(define frame--deleted '()
  "The deleted frames, newest first.")

(define (frame--ensure)
  "Make the entry of the first frame if there is none."
  (when (null? frame--list)
    (set! frame--list (list (list "F1" #f '() 0)))
    (set! frame--current 0)))

(define (frame--save)
  "Store the windows and the tabs of the selected frame."
  (frame--ensure)
  (set! frame--list
        (tab-bar--list-set frame--list frame--current
                           (list (car (tab-bar--list-ref frame--list frame--current))
                                 (current-window-configuration) tab-bar--tabs tab-bar--current))))

(define (frame--restore index)
  "Show the windows and the tabs of the frame INDEX, which becomes the selected one."
  (let ((frame (tab-bar--list-ref frame--list index)))
    (set! frame--current index)
    (set-window-configuration (cadr frame))
    (set! tab-bar--tabs (caddr frame))
    (set! tab-bar--current (list-ref frame 3))
    (tab-bar--update)
    (message "Frame %s" (car frame))))

(define (frame--select index)
  "Select the frame INDEX."
  (unless (= index frame--current)
    (frame--save)
    (frame--restore index)))

(define (frame--new)
  "Make a frame after the others, showing the current buffer in one window, and select it."
  (frame--save)
  (set! frame--counter (+ frame--counter 1))
  (let ((name (format "F%s" frame--counter)))
    (delete-other-windows)
    (set! tab-bar--tabs '())
    (set! tab-bar--current 0)
    (tab-bar--update)
    (set! frame--list (append frame--list (list (list name #f '() 0))))
    (set! frame--current (- (length frame--list) 1))
    (message "Frame %s" name)))

(define-command (make-frame-command)
  "Make a new frame that shows the current buffer, and select it."
  (frame--new)
  #f)

(define-command (clone-frame)
  "Make a new frame with the same windows as the selected one, and select it."
  (frame--save)
  (let ((windows (current-window-configuration)))
    (frame--new)
    (set-window-configuration windows))
  #f)

(define-command (other-frame . args)
  "Select the next frame, or the ARG-th one after the selected one (before it if negative).
ARGS is optionally ARG."
  (frame--ensure)
  (frame--select (modulo (+ frame--current (tab-bar--count-arg args)) (length frame--list)))
  #f)

(define (frame--delete index)
  "Delete the frame INDEX."
  (frame--save)
  (set! frame--deleted (cons (tab-bar--list-ref frame--list index) frame--deleted))
  (let ((selected (= index frame--current)))
    (set! frame--list (tab-bar--list-remove frame--list index))
    (cond (selected (frame--restore (min index (- (length frame--list) 1))))
          ((< index frame--current) (set! frame--current (- frame--current 1))))))

(define-command (delete-frame)
  "Delete the selected frame.  It is an error to delete the only one."
  (frame--ensure)
  (when (null? (cdr frame--list))
    (error "Attempt to delete the sole visible or iconified frame"))
  (frame--delete frame--current)
  #f)

(define-command (delete-other-frames)
  "Delete all the frames but the selected one."
  (frame--ensure)
  (let ((frame (tab-bar--list-ref frame--list frame--current)))
    (frame--save)
    (set! frame--deleted
          (append (filter (lambda (other) (not (equal? (car other) (car frame)))) frame--list)
                  frame--deleted))
    (set! frame--list (list (tab-bar--list-ref frame--list frame--current)))
    (set! frame--current 0))
  #f)

(define-command (undelete-frame)
  "Restore the most recently deleted frame."
  (if (null? frame--deleted)
      (message "No deleted frame to restore")
      (let ((frame (car frame--deleted)))
        (set! frame--deleted (cdr frame--deleted))
        (frame--save)
        (set! frame--list (append frame--list (list frame)))
        (frame--restore (- (length frame--list) 1))))
  #f)

(define-command (switch-to-buffer-other-frame . args)
  "Switch to the buffer NAME in a new frame.  ARGS is optionally NAME."
  (let ((name (window--default-buffer-name args "Switch to buffer in other frame")))
    (unless (equal? name "")
      (frame--new)
      (switch-to-buffer name))
    #f))

(define (frame--show buffer)
  "Show BUFFER in a new frame."
  (frame--new)
  (switch-to-buffer buffer)
  #f)

(define-command (find-file-other-frame . args)
  "Edit the file FILENAME in a new frame.  ARGS is optionally FILENAME."
  (frame--show
   (find-file-noselect (if (null? args) (read-file-name "Find file in other frame: ") (car args)))))

(define-command (find-file-read-only-other-frame . args)
  "Edit the file FILENAME in a new frame, without allowing changes.  ARGS is optionally FILENAME."
  (files--find-file-read-only find-file-other-frame
                              (if (null? args)
                                  (read-file-name "Find file read-only in other frame: ")
                                  (car args))))

(define-command (other-frame-prefix)
  "Display the buffer of the next command in a new frame."
  (window--override-next-command 'frame)
  (message "Display next command buffer in a new frame..."))

(define-command (project-other-frame-command)
  "Run the next project command and show its buffer in a new frame."
  (other-frame-prefix)
  (set-transient-map (list (list "f" 'project-find-file)
                           (list "F" 'project-or-external-find-file)
                           (list "b" 'project-switch-to-buffer)
                           (list "d" 'project-find-dir)
                           (list "D" 'project-dired))))

(define-command (xref-find-definitions-other-frame . args)
  "Like `xref-find-definitions' but in a new frame.  ARGS is optionally the name."
  (frame--new)
  (apply xref-find-definitions args))

;;; Moving tabs and windows to new frames

(define-command (tab-detach)
  "Move the current tab to a new frame."
  (tab-bar--ensure)
  (when (null? (cdr tab-bar--tabs))
    (error "Attempt to detach the sole tab in a frame"))
  (let ((name (buffer-name))
        (windows (current-window-configuration)))
    (tab-close)
    (frame--new)
    (set-window-configuration windows)
    #f))

(define-command (tab-window-detach)
  "Move the selected window to a new frame."
  (when (= (length (window-list)) 1)
    (error "Attempt to detach the sole window"))
  (let ((name (buffer-name)))
    (delete-window)
    (frame--new)
    (switch-to-buffer name)
    #f))

(define-command (tear-off-window)
  "Move the selected window to a new frame."
  (tab-window-detach))

(global-set-key "C-x 5 2" 'make-frame-command)
(global-set-key "C-x 5 c" 'clone-frame)
(global-set-key "C-x 5 o" 'other-frame)
(global-set-key "C-x 5 0" 'delete-frame)
(global-set-key "C-x 5 1" 'delete-other-frames)
(global-set-key "C-x 5 u" 'undelete-frame)
(global-set-key "C-x 5 b" 'switch-to-buffer-other-frame)
(global-set-key "C-x 5 f" 'find-file-other-frame)
(global-set-key "C-x 5 C-f" 'find-file-other-frame)
(global-set-key "C-x 5 r" 'find-file-read-only-other-frame)
(global-set-key "C-x 5 5" 'other-frame-prefix)
(global-set-key "C-x 5 p" 'project-other-frame-command)
(global-set-key "C-x 5 ." 'xref-find-definitions-other-frame)
(global-set-key "C-x t ^ f" 'tab-detach)
(global-set-key "C-x w ^ f" 'tear-off-window)
(global-set-key "C-x w ^ t" 'tab-window-detach)

(provide 'frames)

;;; frames.scm ends here

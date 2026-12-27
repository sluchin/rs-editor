;;; window.scm --- buffer and window commands -*- scheme -*-

;; Emacs の window.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).

(define (window--other-buffer)
  "Return the name of a buffer other than the current one, or #f if there is none."
  (let loop ((names (buffer-list)))
    (cond ((null? names) #f)
          ((equal? (car names) (buffer-name)) (loop (cdr names)))
          (else (car names)))))

(define (other-buffer . args)
  "Return the most recently selected buffer other than BUFFER (the first argument, default the current one).
Buffers whose names start with a space are not returned.  If there is no other buffer, return `*scratch*'.
ARGS is optionally the buffer name."
  (let ((except (if (and (pair? args) (car args)) (car args) (buffer-name))))
    (let loop ((names (buffer-list)))
      (cond ((null? names) "*scratch*")
            ((or (equal? (car names) except) (equal? (substring (car names) 0 1) " ")) (loop (cdr names)))
            (else (car names))))))

(define-command (switch-to-buffer . args)
  "Display buffer BUFFER-OR-NAME in the selected window.
If there is no buffer named BUFFER-OR-NAME, create one.
Interactively, read the name in the minibuffer with completion;
the default is another buffer.
If the selected window is strongly dedicated to its buffer, signal an error;
if it is dedicated in another way, stop dedicating it.
ARGS is optionally the buffer name."
  (if (and (null? args) (not window--override-next))
      (cond ((eq? (window-dedicated-p) #t)
             (user-error "Cannot switch buffers in a dedicated window"))
            ((window-dedicated-p) (set-window-dedicated-p (selected-window) #f))))
  (let ((name (if (null? args)
                  (let ((default (window--other-buffer)))
                    (completing-read (if default
                                         (format "Switch to buffer (default %s): " default)
                                         "Switch to buffer: ")
                                     (buffer-list) #f #f #f #f default))
                  (car args))))
    (unless (equal? name "")
      (pop-to-buffer-same-window name))))

(define window--display-buffer display-buffer)
(define window--pop-to-buffer-same-window pop-to-buffer-same-window)

;;; Displaying the buffer of the next command in another or the same window

(define window--override-next #f
  "How the next command displays a buffer: other (in another window), same (in the selected window), or #f.")

(define window--override-command #f
  "The command that set `window--override-next'.")

(define (window--override-post-command)
  "Forget the override of `other-window-prefix' or `same-window-prefix' after the next command."
  (unless (eq? this-command window--override-command)
    (window--override-clear)))

(define (window--override-clear)
  (set! window--override-next #f)
  (remove-hook 'post-command-hook 'window--override-post-command))

(define (window--override-next-command how)
  (set! window--override-next how)
  (set! window--override-command this-command)
  (add-hook 'post-command-hook 'window--override-post-command))

(define (window--display-overridden name)
  "Display buffer NAME as `other-window-prefix' or `same-window-prefix' asked, and forget the request.
Return #f if there is no such request."
  (let ((how window--override-next))
    (cond ((eq? how 'other)
           (window--override-clear)
           (get-buffer-create name)
           (window--pop-to-buffer-other-window-1 name)
           #t)
          ((eq? how 'frame)
           (window--override-clear)
           (get-buffer-create name)
           (make-frame-command)
           (window--pop-to-buffer-same-window name)
           #t)
          ((eq? how 'tab)
           (window--override-clear)
           (get-buffer-create name)
           (tab-new)
           (window--pop-to-buffer-same-window name)
           #t)
          ((eq? how 'same)
           (window--override-clear)
           (window--pop-to-buffer-same-window name)
           #t)
          (else #f))))

(define (pop-to-buffer-same-window name . args)
  "Display buffer NAME in the selected window and make it current.
After `other-window-prefix' or `same-window-prefix', display it as they asked.
ARGS is ignored."
  (or (window--display-overridden name)
      (window--pop-to-buffer-same-window name)))

(define-command (other-window-prefix . args)
  "Display the buffer of the next command in a new window.
The next buffer is the buffer displayed by the next command invoked
immediately after this command (ignoring reading from the minibuffer).
ARGS is ignored."
  (window--override-next-command 'other)
  (message "Display next command buffer in a new window..."))

(define-command (same-window-prefix . args)
  "Display the buffer of the next command in the same window.
The next buffer is the buffer displayed by the next command invoked
immediately after this command (ignoring reading from the minibuffer).
ARGS is ignored."
  (window--override-next-command 'same)
  (message "Display next command buffer in the same window..."))

;;; Dedicated windows

(define toggle-window-dedicated-flag 'interactive
  "What `toggle-window-dedicated' passes to `set-window-dedicated-p' by default.")

(define-command (toggle-window-dedicated . args)
  "Toggle whether WINDOW is dedicated to its current buffer.
WINDOW defaults to the selected one.  If FLAG is t (interactively, the
prefix argument), make the window \"strongly\" dedicated to its buffer.
If INTERACTIVE is true, print a message describing the dedication
status of WINDOW, after toggling it.
ARGS is optionally the window and the dedication flag."
  (let* ((window (if (and (pair? args) (car args)) (car args) (selected-window)))
         (flag (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                     ((null? args) (current-prefix-arg))
                     (else #f)))
         (interactive (if (and (pair? args) (pair? (cdr args)) (pair? (cddr args)))
                          (caddr args)
                          (null? args)))
         (flag (cond ((pair? flag) (if (eq? toggle-window-dedicated-flag #t) 'interactive #t))
                     ((not flag) toggle-window-dedicated-flag)
                     (else flag))))
    (if (window-dedicated-p window)
        (set-window-dedicated-p window #f)
        (set-window-dedicated-p window flag))
    (if interactive
        (message "Window is %s dedicated to buffer %s"
                 (let ((status (window-dedicated-p window)))
                   (cond ((not status) "no longer")
                         ((eq? status #t) "now strongly")
                         (else "now")))
                 (window-buffer window)))))

(define (window--other-window-for-scrolling)
  "Return the window after the selected one, the one the scrolling commands act on."
  (let ((windows (window-screen-list)) (selected (selected-window)))
    (if (null? (cdr windows)) (error "There is no other window"))
    (let loop ((rest windows))
      (cond ((null? rest) (car windows))
            ((= (car rest) selected) (if (null? (cdr rest)) (car windows) (cadr rest)))
            (else (loop (cdr rest)))))))

(define (window--call-in-window window thunk)
  "Call THUNK with WINDOW selected, then select the window that was selected before."
  (let ((old (selected-window)))
    (select-window window)
    (unwind-protect (thunk)
      (if (member old (window-screen-list)) (select-window old)))))

(define (window--pop-to-buffer-other-window name)
  "Show buffer NAME in another window (splitting if there is only one) and select that window.
After `other-window-prefix' or `same-window-prefix', display it as they asked."
  (or (window--display-overridden name)
      (window--pop-to-buffer-other-window-1 name)))

(define (window--pop-to-buffer-other-window-1 name)
  (window--display-buffer name)
  (let ((selected (selected-window)))
    (let loop ((windows (window-screen-list)))
      (cond ((null? windows) #f)
            ((and (not (= (car windows) selected)) (equal? (window-buffer (car windows)) name))
             (select-window (car windows)))
            (else (loop (cdr windows)))))))

(define (window--default-buffer-name args prompt)
  "Return the buffer name in ARGS, or read one (default: another buffer) with PROMPT."
  (if (pair? args)
      (car args)
      (let ((default (window--other-buffer)))
        (completing-read (if default (format "%s (default %s): " prompt default) (format "%s: " prompt))
                         (buffer-list) #f #f #f #f default))))

(define-command (switch-to-buffer-other-window . args)
  "Select the buffer BUFFER-OR-NAME in another window.
If there is only one window, split it.  If there is no buffer named BUFFER-OR-NAME, create one.
ARGS is optionally the buffer name."
  (let ((name (window--default-buffer-name args "Switch to buffer in other window")))
    (unless (equal? name "")
      (get-buffer-create name)
      (window--pop-to-buffer-other-window name))))

(define-command (display-buffer . args)
  "Show buffer BUFFER-OR-NAME in some window, without selecting it.
If there is only one window, split it.  Interactively, read the name in the minibuffer.
ARGS is optionally the buffer name and the rest of the arguments."
  (let ((name (window--default-buffer-name args "Display buffer")))
    (unless (equal? name "")
      (let ((how window--override-next))
        (cond ((eq? how 'other)
               (window--override-clear)
               (get-buffer-create name)
               (window--call-in-window (selected-window)
                                       (lambda () (window--pop-to-buffer-other-window-1 name))))
              ((eq? how 'same)
               (window--override-clear)
               (get-buffer-create name)
               (set-window-buffer (selected-window) name))
              (else
               (apply window--display-buffer name (if (pair? args) (cdr args) '()))))))))
(define (window--buffer-names)
  "Return the names of the buffers that `next-buffer' and `previous-buffer' may show, in the order they were created."
  (filter (lambda (name) (not (and (> (string-length name) 0) (equal? (substring name 0 1) " "))))
          (buffer-list-by-creation)))

(define (window--cycle-buffer step)
  (let* ((names (window--buffer-names))
         (count (length names)))
    (let loop ((i 0) (rest names))
      (cond ((null? rest) (error "No other buffer to show"))
            ((equal? (car rest) (buffer-name))
             (if (= count 1)
                 (error "No other buffer to show")
                 (window--pop-to-buffer-same-window (list-ref names (modulo (+ i step) count)))))
            (else (loop (+ i 1) (cdr rest)))))))

(define (window--history-buffer forward)
  ;; The live buffer to go to from the history of the selected window, or #f.
  (let ((current (buffer-name)))
    (let loop ((names (if forward (window-next-buffers (selected-window)) (window-prev-buffers (selected-window)))))
      (cond ((null? names) #f)
            ((and (not (equal? (car names) current)) (get-buffer (car names))) (car names))
            (else (loop (cdr names)))))))

(define (window--step-buffer forward)
  ;; Go one buffer forward or back: from the history of the window, else around the buffers.
  (let ((name (window--history-buffer forward)))
    (if name
        (begin
          (window-show-history-buffer (selected-window) name forward)
          (set-buffer name))
        (window--cycle-buffer (if forward 1 -1)))))

(define (window--step-buffers forward count)
  (when (> count 0)
    (window--step-buffer forward)
    (window--step-buffers forward (- count 1))))

(define-command (next-buffer . args)
  "In the selected window, switch to the next buffer in the buffer list.
With a numeric prefix argument N, switch N buffers forward.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (window--step-buffers (> n 0) (abs n))))

(define-command (previous-buffer . args)
  "In the selected window, switch to the previous buffer in the buffer list.
With a numeric prefix argument N, switch N buffers back.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (window--step-buffers (< n 0) (abs n))))

(define-command (delete-windows-on . args)
  "Delete all windows showing the buffer BUFFER-OR-NAME (default: the current buffer).
If it is the only window, show another buffer in it instead.
ARGS is optionally the buffer name."
  (let ((name (if (pair? args) (car args)
                  (let ((read (completing-read (format "Delete windows on (default %s): " (buffer-name))
                                               (buffer-list))))
                    (if (equal? read "") (buffer-name) read)))))
    (for-each (lambda (window)
                (if (and (member window (window-screen-list))
                         (equal? (window-buffer window) name))
                    (if (null? (cdr (window-screen-list)))
                        (let ((other (window--other-buffer-than name)))
                          (if other (window--show-buffer window other)))
                        (delete-window window))))
              (window-screen-list))))

(define (window--show-buffer window name)
  "Show buffer NAME in WINDOW; if WINDOW is the selected one, make the buffer current too."
  (if (= window (selected-window))
      (window--pop-to-buffer-same-window name)
      (set-window-buffer window name)))

(define (window--other-buffer-than name)
  (let loop ((names (filter (lambda (n) (not (equal? (substring n 0 1) " "))) (buffer-list))))
    (cond ((null? names) #f)
          ((equal? (car names) name) (loop (cdr names)))
          (else (car names)))))

(define window--kill-buffer kill-buffer)

;;; Locked buffers (Emacs's `emacs-lock-mode')

(define emacs-lock--buffers '())

(define (emacs-lock--locked-p name)
  "Return #t if the buffer NAME is locked against being killed."
  (and (member name emacs-lock--buffers) #t))

(define (emacs-lock--set name locked)
  (let ((rest (filter (lambda (other) (not (equal? other name))) emacs-lock--buffers)))
    (set! emacs-lock--buffers (if locked (cons name rest) rest))))

(define-command (emacs-lock-mode . args)
  "Toggle the lock of the current buffer.
A locked buffer cannot be killed, and the editor cannot exit while it exists.  With a positive argument lock it, else unlock it.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (and (pair? args) (car args)))
        (name (buffer-name)))
    (emacs-lock--set name (if (number? arg) (> arg 0) (not (emacs-lock--locked-p name))))
    (emacs-lock--locked-p name)))

;; Say that the locked buffer NAME stays, and return #f.
(define (emacs-lock--refuse name)
  (message "Buffer \"%s\" is locked and cannot be killed" name)
  #f)

(define (window--kill-buffer-with-hook name)
  "Kill the buffer NAME, running `kill-buffer-hook' in it first (unless it visits a modified file).
A locked buffer is not killed."
  (if (and (emacs-lock--locked-p name) (member name (buffer-list)))
      (emacs-lock--refuse name)
      (window--kill-unlocked-buffer name)))

(define (window--kill-unlocked-buffer name)
  (when (and (string? name) (member name (buffer-list)) (not (and (buffer-file-name name) (buffer-modified-p name))))
    (with-current-buffer name (run-hooks 'kill-buffer-hook)))
  (window--kill-buffer name))

(define-command (kill-buffer . args)
  "Kill the buffer named by the argument.  Interactively, read the name in the minibuffer.
The default is the current buffer.  Ask before killing a modified file buffer.
Called from Lisp with a name, kill the buffer without asking (an error if it visits a modified file).
ARGS is optionally the buffer name."
  (if (pair? args)
      (window--kill-buffer-with-hook (car args))
      (let* ((asked (completing-read (format "Kill buffer (default %s): " (buffer-name))
                                     (buffer-list)))
             (name (if (equal? asked "") (buffer-name) asked)))
        (when (and (not (emacs-lock--locked-p name))
                   (buffer-file-name name)
                   (buffer-modified-p name)
                   (not (yes-or-no-p (format "Buffer %s modified; kill anyway? " name))))
          (signal 'quit '()))
        (unless (emacs-lock--locked-p name)
          (with-current-buffer name (set-buffer-modified-p #f)))
        (window--kill-buffer-with-hook name))))

(define-command (kill-buffer-and-window . args)
  "Kill the current buffer and delete the selected window.
ARGS is ignored."
  (let ((window (selected-window)))
    (kill-buffer (buffer-name))
    (if (member window (window-screen-list))
        (delete-window window))))

(define-command (quit-window . args)
  "Quit the selected window and bury its buffer.
If `display-buffer' split the window off, delete it; otherwise show the buffer
the window showed before.
With a prefix argument, kill the buffer instead of burying it.
ARGS is optionally the prefix argument."
  (let ((name (buffer-name))
        (kill (simple--raw-arg args)))
    (if (and (pair? (cdr (window-screen-list)))
             (window-display-created-p (selected-window)))
        (delete-window (selected-window))
        (let ((window (selected-window))
              (other (or (window--prev-buffer-than name)
                         (window--other-buffer-than name))))
          (when other
            (window--pop-to-buffer-same-window other)
            (window-forget-prev-buffer window name))))
    (if (and kill (get-buffer name)) (kill-buffer name))))

(define-command (bury-buffer . args)
  "Put BUFFER at the end of the list of all buffers.
BUFFER is a buffer or a name; the current buffer if omitted.  When the buffer is shown in the
selected window and BUFFER was omitted, show another buffer there.
ARGS is optionally the buffer name."
  (let* ((arg (if (pair? args) (car args) #f))
         (name (cond ((string? arg) arg) (arg (buffer-name arg)) (else (buffer-name)))))
    (when (get-buffer name)
      (bury-buffer-internal name)
      (when (and (not arg) (equal? name (window-buffer (selected-window))))
        (let ((other (or (window--prev-buffer-than name) (window--other-buffer-than name))))
          (when other
            (set-window-buffer (selected-window) other)
            (set-buffer other)))))
    #f))

(define-command (unbury-buffer)
  "Switch to the last buffer in the buffer list."
  (let ((last (let loop ((names (reverse (filter (lambda (n) (not (equal? (substring n 0 1) " "))) (buffer-list)))))
                (cond ((null? names) #f)
                      ((equal? (car names) (buffer-name)) (loop (cdr names)))
                      (else (car names))))))
    (when last (switch-to-buffer last))
    #f))

(define (window--prev-buffer-than name)
  ;; The buffer the selected window showed before, other than NAME and still live; #f if none.
  (let loop ((names (window-prev-buffers (selected-window))))
    (cond ((null? names) #f)
          ((and (not (equal? (car names) name)) (get-buffer (car names))) (car names))
          (else (loop (cdr names))))))

(define-command (scroll-other-window . args)
  "Scroll next window upward ARG lines; or near full screen if no ARG.
A negative ARG scrolls downward, and `-' means a screenful downward.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (window--call-in-window
     (window--other-window-for-scrolling)
     (lambda ()
       (cond ((not arg) (scroll-up-command))
             ((eq? arg '-) (scroll-down-command))
             (else (let ((n (prefix-numeric-value arg)))
                     (if (> n 0)
                         (if (eobp) (signal 'end-of-buffer '()) (forward-line n))
                         (if (bobp) (signal 'beginning-of-buffer '()) (forward-line n))))))))))

(define-command (scroll-other-window-down . args)
  "Scroll the next window downward ARG lines; or near full screen if no ARG.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (window--call-in-window
     (window--other-window-for-scrolling)
     (lambda ()
       (cond ((not arg) (scroll-down-command))
             ((eq? arg '-) (scroll-up-command))
             (else (let ((n (prefix-numeric-value arg)))
                     (if (> n 0)
                         (if (bobp) (signal 'beginning-of-buffer '()) (forward-line (- n)))
                         (if (eobp) (signal 'end-of-buffer '()) (forward-line (- n)))))))))))

(define-command (beginning-of-buffer-other-window . args)
  "Move point to the beginning of the buffer in the next window.
With numeric argument N, put point N/10 of the way from the beginning.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (window--call-in-window (window--other-window-for-scrolling)
                            (lambda () (beginning-of-buffer arg)))))

(define-command (end-of-buffer-other-window . args)
  "Move point to the end of the buffer in the next window.
With numeric argument N, put point N/10 of the way from the end.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (window--call-in-window (window--other-window-for-scrolling)
                            (lambda () (end-of-buffer arg)))))

(define-command (recenter-other-window . args)
  "Call `recenter-top-bottom' in the next window.
ARGS is ignored."
  (window--call-in-window (window--other-window-for-scrolling)
                          (lambda () (recenter))))

;;; Window sizes

(define window-min-height 4
  "The minimum total height, in lines, of any window (the mode line included).")

(define window--balance-windows window-balance)

(define-command (split-root-window-below . args)
  "Split the whole screen into two windows, one above the other; the new one is at the bottom.
ARGS is ignored."
  (split-root-window 'below)
  #f)

(define-command (split-root-window-right . args)
  "Split the whole screen into two windows side by side; the new one is at the right.
ARGS is ignored."
  (split-root-window 'right)
  #f)

(define-command (balance-windows . args)
  "Make all windows the same height and width.
ARGS is ignored."
  (window--balance-windows)
  #f)

(define-command (enlarge-window . args)
  "Make the selected window ARG lines taller (negative: shorter).
Take the lines from the neighbouring window.
ARGS is optionally the prefix argument."
  (window-resize (selected-window) (simple--arg args))
  #f)

(define-command (shrink-window . args)
  "Make the selected window ARG lines shorter (negative: taller).
ARGS is optionally the prefix argument."
  (window-resize (selected-window) (- (simple--arg args)))
  #f)

(define-command (enlarge-window-horizontally . args)
  "Make the selected window ARG columns wider (negative: narrower).
ARGS is optionally the prefix argument."
  (window-resize (selected-window) (simple--arg args) #t)
  #f)

(define-command (shrink-window-horizontally . args)
  "Make the selected window ARG columns narrower (negative: wider).
ARGS is optionally the prefix argument."
  (window-resize (selected-window) (- (simple--arg args)) #t)
  #f)

(define (window--buffer-lines)
  "Return the number of lines of text in the current buffer."
  (let* ((text (buffer-string))
         (n (length (split-string text "\n"))))
    (if (and (> (string-length text) 0)
             (equal? (substring text (- (string-length text) 1)) "\n"))
        (- n 1)
        n)))

(define (window--fit-height)
  "Return the total height, in lines, that shows all the text of the current buffer."
  (max window-min-height (+ (window--buffer-lines) 1)))

(define-command (shrink-window-if-larger-than-buffer . args)
  "Shrink the selected window if it is taller than its buffer's text.
Do nothing if there is only one window.
ARGS is ignored."
  (let ((height (window-total-height))
        (fit (window--fit-height)))
    (if (and (pair? (cdr (window-screen-list))) (> height fit))
        (window-resize (selected-window) (- fit height)))
    #f))

(define-command (fit-window-to-buffer . args)
  "Adjust the height of the selected window to show all the text of its buffer.
Do nothing if there is only one window.
ARGS is ignored."
  (let ((height (window-total-height))
        (fit (window--fit-height)))
    (if (and (pair? (cdr (window-screen-list))) (not (= height fit)))
        (window-resize (selected-window) (- fit height)))
    #f))

(define window--line-position 0
  "Where `move-to-window-line-top-bottom' put point last: 0 middle, 1 top, 2 bottom.")

(define-command (move-to-window-line-top-bottom . args)
  "Position point relative to the window: the middle, then the top, then the bottom.
With a numeric argument N, put point at the beginning of line N of the window
(negative: counted from the bottom).
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (cond (arg (move-to-window-line (prefix-numeric-value arg)))
          (else
           (set! window--line-position
                 (if (eq? last-command this-command) (modulo (+ window--line-position 1) 3) 0))
           (cond ((= window--line-position 0) (move-to-window-line))
                 ((= window--line-position 1) (move-to-window-line 0))
                 (else (move-to-window-line -1)))))
    #f))

(define (reposition--lines start end)
  "Return the number of lines from START to END, or 0 if END precedes START (as Emacs counts them)."
  (max 0 (- (line-number-at-pos end) (line-number-at-pos start))))

(define-command (reposition-window . args)
  "Scroll the window to show the current definition and the comment before it.
Repeating it moves the definition to the top of the window, or shows the comment again.
With a prefix argument, point may move so that the definition is visible.
Lines are counted in the buffer, not on the screen.
ARGS is optionally the prefix argument."
  (let* ((arg (simple--raw-arg args))
         (here (point))
         (start (save-excursion (move-to-window-line 0) (point)))
         (height (- (window-body-height) 1))
         (line (reposition--lines start here))
         (comment-height
          (reposition--lines
           (save-excursion
             (if (not (eobp)) (forward-char 1))
             (goto-char (end-of-defun-position (point) -1 #f))
             (skip-chars-forward " \t\n")
             (point))
           here))
         (defun-height
           (reposition--lines
            (save-excursion
              (goto-char (end-of-defun-position (point) 1 #f))
              (goto-char (beginning-of-defun-position (point)))
              (point))
            here))
         (defun-depth
           (reposition--lines
            here
            (save-excursion (goto-char (end-of-defun-position (point) 1 #f)) (point))))
         (defun-line-onscreen (and (<= defun-height line) (<= (- line defun-height) height)))
         (to-defun (lambda ()
                     (goto-char (end-of-defun-position (point) 1 #f))
                     (goto-char (beginning-of-defun-position (point))))))
    (cond ((or (= comment-height line)
               (and (= line height) (> comment-height line) defun-line-onscreen))
           ;; the comment is shown: put the line of the defun at the top
           (if (and arg (> defun-depth (+ height 1)))
               (begin (to-defun) (recenter 0))
               (recenter (min height defun-height))))
          ((or (= defun-height line)
               (= line 0))
           ;; at the defun line or the top of the window: show the comment
           (cond ((= line height)
                  (if arg (to-defun))
                  (recenter 0))
                 ((and arg (< height comment-height))
                  (forward-line (- comment-height))
                  (recenter 0))
                 (else (recenter (min height comment-height)))))
          ((and (> (+ line defun-depth -1) height) defun-line-onscreen)
           ;; the defun runs off the bottom of the window: move it up
           (recenter (max 0 (+ 1 (- height defun-depth)) defun-height)))
          ((and arg (< height comment-height))
           (forward-line (- defun-height))
           (reposition-window arg))
          (else (recenter (min height comment-height))))
    #f))

(define project-tree-default-root #f
  "The directory used as the root of the project tree when it is shown.
If it is a non-empty string (\"~\" is the home directory), the tree starts there; if #f or \"\", the root is
`project-default-root' if that is set, and otherwise the root of the project of the current buffer
(the directory with .git).
Set it in the init file, for example (set! project-tree-default-root \"~/src\").")

(define (project-tree--default-root)
  (if (and (string? project-tree-default-root)
           (not (string=? project-tree-default-root "")))
      (expand-file-name project-tree-default-root)
      (or (and (fboundp 'project--configured-root) (project--configured-root)) "")))

(define (get-buffer-window name . args)
  "Return a window showing the buffer NAME, or #f.
ARGS is ignored."
  (let loop ((windows (window-list)))
    (cond ((null? windows) #f)
          ((equal? (window-buffer (car windows)) name) (car windows))
          (else (loop (cdr windows))))))

(define project-tree-in-window #f
  "Non-nil means that the project tree is shown in a window, as on the terminal.")

(define (project-tree--toggle mode directory)
  "Show or hide the project tree as MODE says with DIRECTORY as the root.
On the terminal, the tree is shown in a window instead of the side bar."
  (if project-tree-in-window
      (project-tree-text mode directory)
      (toggle-project-tree mode directory)))

(define-command (project-tree . args)
  "Show or hide the tree of the files of the project in the side bar.
ARGS is ignored."
  (project-tree--toggle 'toggle (project-tree--default-root)))

(define-command (project-tree-focus . args)
  "Show the project tree in the side bar if it is hidden, and move the focus to it.
In the tree, n and p move, RET opens, f and b open and close a directory,
g reads again, and q or C-g returns to the editor.
ARGS is ignored."
  (project-tree--toggle 'focus (project-tree--default-root)))

(define-command (project-tree-set-root . args)
  "Show the project tree in the side bar with DIRECTORY as its root.
Interactively, read DIRECTORY in the minibuffer; the default is the directory of the current buffer.
ARGS is optionally the directory."
  (let ((directory (if (null? args)
                       (read-file-name "Tree root: " (compile--default-directory))
                       (car args))))
    (project-tree--toggle 'set directory)
    #f))

(define (window-list . args)
  "Return a list of the windows, starting with WINDOW (the selected window if it is omitted or nil).
The arguments are (FRAME MINIBUF WINDOW); the windows follow in the cyclic order of `next-window'.
FRAME and MINIBUF are ignored: there is one frame and the minibuffer is not a window.
ARGS is optionally the minibuffer flag, the frame and the window."
  (let* ((windows (window-screen-list))
         (start (if (and (pair? args) (pair? (cdr args)) (pair? (cddr args)) (car (cddr args)))
                    (car (cddr args))
                    (selected-window)))
         (tail (member start windows)))
    (if tail
        (append tail (let loop ((rest windows) (head '()))
                       (if (equal? (car rest) start) (reverse head) (loop (cdr rest) (cons (car rest) head)))))
        windows)))

(define (next-window . args)
  "Return the window that follows WINDOW (the selected window if it is omitted or nil) in the cyclic order.
The other arguments (MINIBUF and ALL-FRAMES) are ignored: there is one frame and the minibuffer is not a window.
ARGS is optionally the window."
  (let ((windows (window-list #f #f (if (and (pair? args) (car args)) (car args) (selected-window)))))
    (if (null? (cdr windows)) (car windows) (cadr windows))))

(provide 'window)

;;; window.scm ends here

(define-command (suspend-frame)
  "Minimize the window, or suspend the editor on a terminal.
On a terminal, go back to the shell; resume with the `fg' command of the shell."
  (frame--suspend))

(define (text-scale--continue command)
  "Let +, -, = and 0 run COMMAND for the next key."
  (set-transient-map
   (map (lambda (key) (list key command)) (list "+" "=" "-" "0" "C-+" "C-=" "C--" "C-0")))
  (message "Use +, -, 0 for further adjustment"))

(define (text-scale--step inc)
  "Return the step for the key that called the command: INC, its negation, or 0 to reset."
  (let* ((event (format "%s" last-command-event))
         (key (substring event (- (string-length event) 1))))
    (cond ((equal? key "-") (- inc))
          ((equal? key "0") 0)
          (else inc))))

(define-command (text-scale-set level)
  "Set the size of the text of the current buffer to LEVEL steps.
Each step scales the font by 1.2; 0 is the default size."
  (cond ((> level 10) (user-error "Cannot increase the font size any further"))
        ((< level -8) (user-error "Cannot decrease the font size any further")))
  (text-scale--set level))

(define-command (text-scale-increase . args)
  "Make the text of the current buffer larger by INC steps; 0 resets the size.
On a terminal the size does not change.
ARGS is optionally the number of steps."
  (let ((inc (simple--arg args)))
    (text-scale-set (if (= inc 0) 0 (+ (text-scale--amount) inc)))))

(define-command (text-scale-decrease . args)
  "Make the text of the current buffer smaller by DEC steps.
ARGS is optionally the number of steps."
  (text-scale-increase (- (simple--arg args))))

(define-command (text-scale-adjust . args)
  "Adjust the size of the text of the current buffer.
The key that called the command decides: + or = is larger, - is smaller and
0 resets the size.  Those keys keep adjusting until another key is typed.
ARGS is optionally the number of steps."
  (text-scale-increase (text-scale--step (simple--arg args)))
  (text-scale--continue 'text-scale-adjust))

(define text-scale--global 0
  "Number of steps by which all the text of the screen is scaled.")

(define-command (global-text-scale-adjust . args)
  "Adjust the size of all the text of the screen, with +, = , - and 0 as in `text-scale-adjust'.
ARGS is optionally the number of steps."
  (let ((step (text-scale--step (simple--arg args))))
    (set! text-scale--global
          (if (= step 0) 0 (max -10 (min 40 (+ text-scale--global step)))))
    (frame--set-text-scale text-scale--global)
    (text-scale--continue 'global-text-scale-adjust)))

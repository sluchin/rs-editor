;;; tab-bar.scm --- frame-local tabs with named window configurations -*- scheme -*-

;; Emacs の tab-bar.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; タブごとに, ウィンドウの設定 (current-window-configuration) を持つ. 2 つ以上のタブがあるとき,
;; 画面がタブの行を出す (Emacs の tab-bar-show の 1 と同じ). タブの名前は, 付けなければ, 選んでいるウィンドウのバッファの名前.

(define tab-bar--tabs '()
  "The tabs, in order.
Each is (NAME CONFIGURATION CAPTION): NAME is the name given by `tab-rename' or #f, CONFIGURATION the window configuration saved when the tab
was left, and CAPTION the buffer name at that time.")

(define tab-bar--clock 0
  "A number that grows each time a tab is left.")

(define (tab-bar--time tab)
  "Return how recently TAB was left (0 if never)."
  (if (> (length tab) 3) (list-ref tab 3) 0))

(define (tab-bar--group tab)
  "Return the group of TAB, or #f."
  (if (> (length tab) 4) (list-ref tab 4) #f))

(define (tab-bar--recent-index)
  "Return the index of the most recently left tab."
  (let loop ((tabs tab-bar--tabs) (index 0) (best 0) (time -1))
    (cond ((null? tabs) best)
          ((> (tab-bar--time (car tabs)) time) (loop (cdr tabs) (+ index 1) index (tab-bar--time (car tabs))))
          (else (loop (cdr tabs) (+ index 1) best time)))))

(define tab-bar--current 0
  "The index (from 0) of the current tab.")

(define tab-bar--closed '()
  "The closed tabs, newest first.  Each is (INDEX TAB).")

(define (tab-bar--list-ref items index)
  "Return the element INDEX of ITEMS."
  (if (= index 0) (car items) (tab-bar--list-ref (cdr items) (- index 1))))

(define (tab-bar--list-set items index value)
  "Return ITEMS with the element INDEX replaced by VALUE."
  (if (= index 0)
      (cons value (cdr items))
      (cons (car items) (tab-bar--list-set (cdr items) (- index 1) value))))

(define (tab-bar--list-remove items index)
  "Return ITEMS without the element INDEX."
  (if (= index 0)
      (cdr items)
      (cons (car items) (tab-bar--list-remove (cdr items) (- index 1)))))

(define (tab-bar--list-insert items index value)
  "Return ITEMS with VALUE inserted before the element INDEX."
  (if (or (= index 0) (null? items))
      (cons value items)
      (cons (car items) (tab-bar--list-insert (cdr items) (- index 1) value))))

(define (tab-bar--ensure)
  "Make the first tab, for the current window configuration, if there is none."
  (when (null? tab-bar--tabs)
    (set! tab-bar--tabs (list (list #f #f (buffer-name))))
    (set! tab-bar--current 0)))

(define (tab-bar--save-current)
  "Store the window configuration of the current tab."
  (let ((tab (tab-bar--list-ref tab-bar--tabs tab-bar--current)))
    (set! tab-bar--tabs
          (tab-bar--list-set tab-bar--tabs tab-bar--current
                             (begin
                               (set! tab-bar--clock (+ tab-bar--clock 1))
                               (list (car tab) (current-window-configuration) (buffer-name)
                                     tab-bar--clock (tab-bar--group tab)))))))

(define (tab-bar--names)
  "Return the names shown for the tabs."
  (let loop ((tabs tab-bar--tabs) (index 0) (names '()))
    (if (null? tabs)
        (reverse names)
        (loop (cdr tabs) (+ index 1)
              (cons (or (car (car tabs))
                        (if (= index tab-bar--current) (buffer-name) (caddr (car tabs))))
                    names)))))

(define (tab-bar--shown-names)
  "Return the names of the tabs to show, or an empty list if there is only one tab."
  (if (pair? (cdr tab-bar--tabs)) (tab-bar--names) '()))

(define (tab-bar--update)
  "Tell the screen the names of the tabs and the current one."
  (set-tab-bar (tab-bar--shown-names) tab-bar--current))

(define (tab-bar--select index)
  "Make the tab INDEX (from 0) the current one."
  (unless (= index tab-bar--current)
    (tab-bar--save-current)
    (let ((tab (tab-bar--list-ref tab-bar--tabs index)))
      (set! tab-bar--current index)
      (set-window-configuration (cadr tab))))
  (tab-bar--update))

(define (tab-bar--count-arg args)
  "Return the count given in ARGS or by the prefix argument (1 if none)."
  (cond ((pair? args) (car args))
        (else (prefix-numeric-value (current-prefix-arg)))))

(define (tab-bar--wrap index)
  "Return INDEX wrapped into the range of the tabs."
  (modulo index (length tab-bar--tabs)))

(define-command (tab-new . args)
  "Create a new tab, right after the current one, that shows the *scratch* buffer in one window.
ARGS is ignored."
  (tab-bar--ensure)
  (tab-bar--save-current)
  (delete-other-windows)
  (switch-to-buffer "*scratch*")
  (let ((index (+ tab-bar--current 1)))
    (set! tab-bar--tabs
          (tab-bar--list-insert tab-bar--tabs index (list #f (current-window-configuration) (buffer-name))))
    (set! tab-bar--current index))
  (tab-bar--update)
  #f)

(define-command (tab-close . args)
  "Close the tab N (the current one if none; N counts from 1) and show the next one.
It is an error to close the only tab.
ARGS is optionally the tab number."
  (tab-bar--ensure)
  (let ((index (if (pair? args) (- (car args) 1) tab-bar--current)))
    (when (or (< index 0) (>= index (length tab-bar--tabs)))
      (error "No such tab"))
    (when (null? (cdr tab-bar--tabs))
      (error "Attempt to delete the sole tab in a frame"))
    (let ((was-current (= index tab-bar--current)))
      (when was-current (tab-bar--save-current))
      (set! tab-bar--closed (cons (list index (tab-bar--list-ref tab-bar--tabs index)) tab-bar--closed))
      (set! tab-bar--tabs (tab-bar--list-remove tab-bar--tabs index))
      (cond (was-current
             ;; 直前に使っていたタブへ (Emacs の `tab-bar-close-tab-select' の `recent')
             (set! tab-bar--current (tab-bar--recent-index))
             (set-window-configuration (cadr (tab-bar--list-ref tab-bar--tabs tab-bar--current))))
            ((< index tab-bar--current)
             (set! tab-bar--current (- tab-bar--current 1)))))
    (tab-bar--update)
    #f))

(define-command (tab-close-other . args)
  "Close all the tabs but the current one.
ARGS is ignored."
  (tab-bar--ensure)
  (tab-bar--save-current)
  (let loop ((tabs tab-bar--tabs) (index 0))
    (when (pair? tabs)
      (unless (= index tab-bar--current)
        (set! tab-bar--closed (cons (list index (car tabs)) tab-bar--closed)))
      (loop (cdr tabs) (+ index 1))))
  (set! tab-bar--tabs (list (tab-bar--list-ref tab-bar--tabs tab-bar--current)))
  (set! tab-bar--current 0)
  (tab-bar--update)
  #f)

(define-command (tab-next . args)
  "Switch to the next tab, or N tabs ahead (back if N is negative), wrapping around.
ARGS is optionally the prefix argument."
  (tab-bar--ensure)
  (tab-bar--select (tab-bar--wrap (+ tab-bar--current (tab-bar--count-arg args))))
  #f)

(define-command (tab-previous . args)
  "Switch to the previous tab, or N tabs back (ahead if N is negative), wrapping around.
ARGS is optionally the prefix argument."
  (tab-bar--ensure)
  (tab-bar--select (tab-bar--wrap (- tab-bar--current (tab-bar--count-arg args))))
  #f)

(define (tab-bar-select-tab number)
  "Switch to the tab NUMBER (from 1)."
  (tab-bar--ensure)
  (if (or (< number 1) (> number (length tab-bar--tabs)))
      (error "No such tab"))
  (tab-bar--select (- number 1))
  #f)

(define-command (tab-switch . args)
  "Switch to the tab named NAME.  Interactively, read the name in the minibuffer with completion.
ARGS is optionally the name."
  (tab-bar--ensure)
  (let* ((names (tab-bar--names))
         (name (if (pair? args) (car args) (completing-read "Switch to tab by name: " names #f #t)))
         (found (let loop ((names names) (index 0))
                  (cond ((null? names) #f)
                        ((equal? (car names) name) index)
                        (else (loop (cdr names) (+ index 1)))))))
    (if found
        (tab-bar--select found)
        (error "No tab with name `%s'" name))
    #f))

(define-command (tab-rename . args)
  "Give the current tab the name NAME.  An empty name gives it the buffer name again.
ARGS is optionally the name."
  (tab-bar--ensure)
  (let* ((name (if (pair? args) (car args) (read-string "Rename tab: ")))
         (tab (tab-bar--list-ref tab-bar--tabs tab-bar--current)))
    (set! tab-bar--tabs
          (tab-bar--list-set tab-bar--tabs tab-bar--current
                             (cons (if (equal? name "") #f name) (cdr tab))))
    (tab-bar--update)
    #f))

(define-command (tab-group . args)
  "Put the current tab in the group GROUP (no group if it is empty).
ARGS is optionally the group."
  (tab-bar--ensure)
  (tab-bar--save-current)
  (let ((group (if (pair? args) (car args) (read-string "Group name: ")))
        (tab (tab-bar--list-ref tab-bar--tabs tab-bar--current)))
    (set! tab-bar--tabs
          (tab-bar--list-set tab-bar--tabs tab-bar--current
                             (list (car tab) (cadr tab) (caddr tab) (tab-bar--time tab)
                                   (if (equal? group "") #f group))))
    #f))

(define-command (other-tab-prefix)
  "Display the buffer of the next command in a new tab."
  (window--override-next-command 'tab)
  (message "Display next command buffer in a new tab..."))

(define-command (project-other-tab-command)
  "Run the next project command and show its buffer in a new tab."
  (other-tab-prefix)
  (set-transient-map (list (list "f" 'project-find-file)
                           (list "F" 'project-or-external-find-file)
                           (list "b" 'project-switch-to-buffer)
                           (list "d" 'project-find-dir)
                           (list "D" 'project-dired))))

(define-command (tab-move . args)
  "Move the current tab N places ahead (back if N is negative), wrapping around.
ARGS is optionally the prefix argument."
  (tab-bar--ensure)
  (let* ((count (length tab-bar--tabs))
         (tab (tab-bar--list-ref tab-bar--tabs tab-bar--current))
         (target (modulo (+ tab-bar--current (tab-bar--count-arg args)) count)))
    (set! tab-bar--tabs
          (tab-bar--list-insert (tab-bar--list-remove tab-bar--tabs tab-bar--current) target tab))
    (set! tab-bar--current target)
    (tab-bar--update)
    #f))

(define (tab-bar--insert-and-select index tab)
  "Put TAB at INDEX (from 0) and make it the current one, showing its window configuration."
  (set! tab-bar--tabs (tab-bar--list-insert tab-bar--tabs index tab))
  (set! tab-bar--current index)
  (set-window-configuration (cadr tab))
  (tab-bar--update)
  #f)

(define (tab-bar--clamp index)
  "Return INDEX limited to the places where a tab can be inserted."
  (max 0 (min index (length tab-bar--tabs))))

(define-command (tab-undo . args)
  "Restore the most recently closed tab.
ARGS is ignored."
  (tab-bar--ensure)
  (if (null? tab-bar--closed)
      (message "No more closed tabs to undo")
      (let ((closed (car tab-bar--closed)))
        (tab-bar--save-current)
        (set! tab-bar--closed (cdr tab-bar--closed))
        (tab-bar--insert-and-select (tab-bar--clamp (car closed)) (cadr closed)))))

(define-command (tab-duplicate . args)
  "Clone the current tab to the right of it.
ARGS is ignored."
  (tab-bar--ensure)
  (tab-bar--save-current)
  (tab-bar--insert-and-select (+ tab-bar--current 1)
                              (tab-bar--list-ref tab-bar--tabs tab-bar--current)))

(define-command (tab-new-to . args)
  "Create a new tab at the place N (from 1).
ARGS is optionally the prefix argument."
  (tab-new)
  (tab-move-to (tab-bar--count-arg args)))

(define-command (tab-move-to . args)
  "Move the current tab to the place N (from 1; negative counts from the end).
ARGS is optionally the prefix argument."
  (tab-bar--ensure)
  (let* ((count (length tab-bar--tabs))
         (number (tab-bar--count-arg args))
         (place (if (< number 0) (+ count number 1) number)))
    (tab-bar-move-tab-to (+ tab-bar--current 1) (max 1 (min place count)))))

(define-command (switch-to-buffer-other-tab . args)
  "Switch to buffer BUFFER-OR-NAME in another tab.
ARGS is optionally the buffer name."
  (let ((name (window--default-buffer-name args "Switch to buffer in other tab")))
    (unless (equal? name "")
      (tab-new)
      (switch-to-buffer name))
    #f))

(define (tab-bar--show-in-new-tab buffer)
  "Make a new tab that shows BUFFER."
  (tab-new)
  (switch-to-buffer buffer)
  #f)

(define-command (find-file-other-tab . args)
  "Edit file FILENAME, in another tab.
ARGS is optionally the file name."
  (tab-bar--show-in-new-tab
   (find-file-noselect (if (null? args) (read-file-name "Find file in other tab: ") (car args)))))

(define-command (find-file-read-only-other-tab . args)
  "Edit file FILENAME in another tab, but don't allow changes.
ARGS is optionally the file name."
  (files--find-file-read-only find-file-other-tab
                              (if (null? args)
                                  (read-file-name "Find file read-only in other tab: ")
                                  (car args))))

(define-command (dired-other-tab . args)
  "\"Edit\" directory DIRNAME.  Like `dired' but selects in another tab.
ARGS is optionally the directory and the `ls' switches."
  (tab-bar--show-in-new-tab
   (dired-noselect (if (null? args)
                       (read-file-name "Dired in other tab (directory): " (dired--default-directory))
                       (car args)))))

;; 画面のタブの行で, タブをドラッグして並べ替えるときに呼ぶ (Input::MoveTab)
(define (tab-bar-move-tab-to from to)
  "Move the tab FROM (from 1) to the place TO (from 1), keeping the current tab current."
  (tab-bar--ensure)
  (tab-bar--save-current)
  (let ((count (length tab-bar--tabs)))
    (when (or (< from 1) (> from count) (< to 1) (> to count))
      (error "No such tab"))
    (let ((tab (tab-bar--list-ref tab-bar--tabs (- from 1)))
          (current tab-bar--current))
      (set! tab-bar--tabs
            (tab-bar--list-insert (tab-bar--list-remove tab-bar--tabs (- from 1)) (- to 1) tab))
      (set! tab-bar--current
            (cond ((= current (- from 1)) (- to 1))
                  ((and (< (- from 1) current) (>= (- to 1) current)) (- current 1))
                  ((and (> (- from 1) current) (<= (- to 1) current)) (+ current 1))
                  (else current)))
      (tab-bar--update)
      #f)))

;; バッファを切り替えると, 名前が変わるので, コマンドの後に, 画面へ知らせる
(add-hook 'post-command-hook
          (lambda () (if (and (pair? tab-bar--tabs) (pair? (cdr tab-bar--tabs))) (tab-bar--update))))

(global-set-key "C-x t 2" 'tab-new)
(global-set-key "C-x t 0" 'tab-close)
(global-set-key "C-x t 1" 'tab-close-other)
(global-set-key "C-x t o" 'tab-next)
(global-set-key "C-x t O" 'tab-previous)
(global-set-key "C-x t RET" 'tab-switch)
(global-set-key "C-x t r" 'tab-rename)
(global-set-key "C-x t m" 'tab-move)
(global-set-key "C-x t G" 'tab-group)
(global-set-key "C-x t t" 'other-tab-prefix)
(global-set-key "C-x t p" 'project-other-tab-command)
(global-set-key "C-x t M" 'tab-move-to)
(global-set-key "C-x t N" 'tab-new-to)
(global-set-key "C-x t n" 'tab-duplicate)
(global-set-key "C-x t u" 'tab-undo)
(global-set-key "C-x t b" 'switch-to-buffer-other-tab)
(global-set-key "C-x t f" 'find-file-other-tab)
(global-set-key "C-x t C-f" 'find-file-other-tab)
(global-set-key "C-x t C-r" 'find-file-read-only-other-tab)
(global-set-key "C-x t d" 'dired-other-tab)

(provide 'tab-bar)

;;; tab-bar.scm ends here

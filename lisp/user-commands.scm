;;; user-commands.scm --- marking, position history, line marks and menus -*- scheme -*-

;; よく使われる外のパッケージ (thingopt, point-undo, goto-chg, bm, open-junk-file) と,
;; 利用者の設定に多いコマンドに当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).

;;; 印を付ける

(define (user--skip-chars forward classes)
  "Skip the characters of the syntax CLASSES, forward if FORWARD is true."
  (if forward (skip-syntax-forward classes) (skip-syntax-backward classes)))

(define (user--mark-thing classes what)
  "Select the run of characters of the syntax CLASSES around point.  WHAT names it in the error."
  (let ((start (save-excursion (user--skip-chars #f classes) (point)))
        (end (save-excursion (user--skip-chars #t classes) (point))))
    (when (= start end) (user-error "No %s at point" what))
    (push-mark end #t #t)
    (goto-char start)))

(define-command (mark-symbol)
  "Select the symbol at point."
  (user--mark-thing "w_" "symbol"))

(define-command (mark-word*)
  "Select the word at point, from its beginning."
  (user--mark-thing "w" "word"))

(define-command (mark-string)
  "Select the string that point is in, with its quotes."
  (let ((state (syntax-ppss)))
    (unless (list-ref state 3) (user-error "Not in a string"))
    (let ((start (list-ref state 8)))
      (goto-char start)
      (push-mark (scan-sexps start 1) #t #t))))

(define-command (delete-mark-ring)
  "Delete the positions of the mark ring that are at point."
  (let ((count (delete-mark-ring-position (point))))
    (message "Deleted marks: %d" count)))

(define-command (clear-mark-ring)
  "Delete all the positions of the mark ring."
  (delete-mark-ring-position #f)
  (message "The mark ring is empty"))

(define-command (comment-or-uncomment-region)
  "Comment the region, or uncomment it if it is all comments."
  (unless (mark) (user-error "The mark is not set now, so there is no region"))
  (simple--check-mark-active)
  (comment-dwim-op (mark) comment-column indent-tabs-mode)
  (set-deactivate-mark #t))

(define-command (cua-set-rectangle-mark)
  "Set the mark at point and start to select a rectangle."
  (rectangle-mark-mode 1))

(define-command (goto-matching-paren . args)
  "Go to the parenthesis that matches the one before or after point.
Without a parenthesis there, insert the key that was typed.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (cond ((and (not (bobp)) (equal? (char-syntax (char-before)) ")")) (backward-list n))
          ((and (not (eobp)) (equal? (char-syntax (char-after)) "(")) (forward-list n))
          (else
           (let ((key (format "%s" last-command-event)))
             (when (= (string-length key) 1)
               (let loop ((n n))
                 (when (> n 0)
                   (insert key)
                   (loop (- n 1))))))))))

(define-command (other-window-or-split)
  "Select the next window, splitting the only window first."
  (when (= (length (window-list)) 1) (split-window-below))
  (other-window 1))

;;; 使い捨てのファイル

(define open-junk-file-format "~/junk/%Y/%m/%d-%H%M%S."
  "The name, in the format of `format-time-string', offered by `open-junk-file'.")

(define-command (open-junk-file . args)
  "Open a new file for trying things, named after the time.
ARGS is optionally the file name."
  (let ((file (if (pair? args)
                  (car args)
                  (read-file-name "Junk Code (Enter extension): "
                                  (format-time-string open-junk-file-format)))))
    (make-directory (file-name-directory (expand-file-name file)))
    (find-file-other-window file)))

(define-command (insert-date)
  "Insert the date, like 2026-01-31."
  (insert (format-time-string "%Y-%m-%d")))

(define-command (insert-date-time)
  "Insert the date and the time, like 2026-01-31 13:05:00."
  (insert (format-time-string "%Y-%m-%d %H:%M:%S")))

;;; ポイントの履歴

(define point-undo--history '()
  "A list of (BUFFER-NAME UNDO REDO): the positions of point before the commands, newest first.")

(define point-undo--limit 100
  "The number of positions that `point-undo' remembers in each buffer.")

(define (point-undo--entry)
  "Return the entry of the current buffer in `point-undo--history'."
  (or (assoc (buffer-name) point-undo--history) (list (buffer-name) '() '())))

(define (point-undo--store undo redo)
  "Keep the positions UNDO and REDO for the current buffer."
  (set! point-undo--history
        (cons (list (buffer-name) undo redo)
              (filter (lambda (entry) (not (equal? (car entry) (buffer-name)))) point-undo--history))))

(define (point-undo--record)
  "Remember where point is before a command."
  (unless (member this-command '(point-undo point-redo))
    (let ((undo (cadr (point-undo--entry))))
      (unless (and (pair? undo) (= (car undo) (point)))
        (point-undo--store (cons (point) (if (< (length undo) point-undo--limit)
                                             undo
                                             (reverse (cdr (reverse undo)))))
                           '())))))

(define point-undo-record-hook '(point-undo--record)
  "Hook that the command loop runs before each command, to remember where point is.")

(define (point-undo--move undo)
  "Go back in the positions of point if UNDO is true, else forward again."
  (let* ((entry (point-undo--entry))
         (from (let skip ((positions (if undo (cadr entry) (caddr entry))))
                 (if (and (pair? positions) (= (car positions) (point)))
                     (skip (cdr positions))
                     positions)))
         (other (if undo (caddr entry) (cadr entry))))
    (when (null? from) (user-error (if undo "No further point to undo" "No further point to redo")))
    (let ((here (cons (point) other)))
      (if undo
          (point-undo--store (cdr from) here)
          (point-undo--store here (cdr from))))
    (goto-char (min (car from) (point-max)))))

(define-command (point-undo)
  "Go back to where point was before the last commands."
  (point-undo--move #t))

(define-command (point-redo)
  "Go again to where point was before `point-undo'."
  (point-undo--move #f))

;;; 変更した位置の履歴

(define goto-last-change--index 0
  "The change that `goto-last-change' visited last, 0 for the newest one.")

(define (goto-last-change--shift position changes)
  "Return POSITION moved by the later CHANGES, a list of (KIND START LENGTH), oldest first."
  (let loop ((position position) (changes changes))
    (if (null? changes)
        position
        (let ((kind (car (car changes)))
              (start (cadr (car changes)))
              (size (caddr (car changes))))
          (loop (cond ((and (eq? kind 'insert) (>= position start)) (+ position size))
                      ((and (eq? kind 'delete) (> position start)) (max start (- position size)))
                      (else position))
                (cdr changes))))))

(define (goto-last-change--positions)
  "Return the positions of the changes of the current buffer, one for each undo group, newest first."
  (let loop ((entries (buffer-undo-list)) (later '()) (positions '()) (new-group #t))
    (if (null? entries)
        (reverse positions)
        (let ((entry (car entries)))
          (cond ((not (pair? entry))
                 (loop (cdr entries) later positions (or new-group (not entry))))
                (else
                 (let* ((insert (number? (car entry)))
                        (start (if insert (car entry) (abs (cadr entry))))
                        (size (if insert (- (cadr entry) start) (string-length (car entry))))
                        (place (goto-last-change--shift (if insert (cadr entry) start) later)))
                   (loop (cdr entries)
                         (cons (list (if insert 'insert 'delete) start size) later)
                         (if new-group (cons place positions) positions)
                         #f))))))))

(define-command (goto-last-change)
  "Go to the last change of the buffer; again, to the change before it."
  (let ((positions (goto-last-change--positions))
        (index (if (eq? last-command 'goto-last-change) (+ goto-last-change--index 1) 0)))
    (when (null? positions) (user-error "Buffer has not been changed"))
    (when (>= index (length positions)) (user-error "No further change information"))
    (set! goto-last-change--index index)
    (goto-char (min (list-ref positions index) (point-max)))))

;;; 行の目印

(define-command (bm-toggle)
  "Set a mark on the current line, or remove it."
  (message (if (toggle-line-mark (line-beginning-position)) "Bookmark added" "Bookmark removed")))

(define (bm--go forward)
  "Go to the next marked line if FORWARD is true, else to the previous one, wrapping around."
  (let* ((marks (line-marks))
         (here (line-beginning-position))
         (further (filter (lambda (position) (if forward (> position here) (< position here))) marks)))
    (when (null? marks) (user-error "No bookmarks"))
    (goto-char (cond ((pair? further) (if forward (car further) (car (reverse further))))
                     (forward (car marks))
                     (else (car (reverse marks)))))))

(define-command (bm-next)
  "Go to the next marked line."
  (bm--go #t))

(define-command (bm-previous)
  "Go to the previous marked line."
  (bm--go #f))

;;; 1 つのキーで選ぶメニュー

(define (user--choose prompt choices)
  "Read a key with PROMPT and run the command of CHOICES, a list of (KEY LABEL COMMAND)."
  (let* ((key (read-key (string-append prompt
                                       (string-join (map cadr choices) " ")
                                       " ")))
         (found (assoc key choices)))
    (if found
        (begin
          (set! this-command (caddr found))
          (call-interactively (caddr found)))
        (message "%s is not a choice" key))))

(define-command (bookmark-choice)
  "Choose a bookmark command by a key."
  (user--choose "bookmark: "
                '(("m" "set(m)" bookmark-set) ("l" "list(l)" bookmark-bmenu-list) ("b" "jump(b)" bookmark-jump)
                  ("s" "save(s)" bookmark-save-command) ("f" "load(f)" bookmark-load))))

(define-command (bookmark-save-command)
  "Write the bookmarks to `bookmark-default-file'."
  (bookmark-maybe-load-default-file)
  (bookmark-save)
  (message "Bookmarks saved"))

(define-command (bookmark-load)
  "Read the bookmarks of `bookmark-default-file' again."
  (set! bookmark-alist-loaded #f)
  (bookmark-maybe-load-default-file)
  (message "Bookmarks loaded"))

(define-command (calendar-datetime-choice)
  "Choose what to insert by a key: the date or the date and time."
  (user--choose "Insert: " '(("t" "date(t)" insert-date) ("T" "datetime(T)" insert-date-time))))

(define-command (file-cache-choice)
  "Choose a file cache command by a key."
  (user--choose "filecache: "
                '(("a" "add dir(a)" file-cache-add-directory-recursively)
                  ("f" "add dirs(f)" file-cache-add-dir-from-file)
                  ("s" "save(s)" file-cache-save-to-file)
                  ("r" "recovery(r)" file-cache-recovery-from-file)
                  ("d" "clear(d)" file-cache-clear-cache)
                  ("o" "open(o)" file-cache-find-file))))

(define-command (org-choice)
  "Choose an Org command by a key."
  (require 'org)
  (user--choose "org-mode: "
                '(("a" "agenda(a)" org-agenda) ("r" "capture(r)" org-capture)
                  ("c" "coding(c)" org-capture-code-reading) ("f" "feed(f)" org-find-file-feed)
                  ("s" "storelink(s)" org-store-link) ("i" "switchb(i)" org-switchb)
                  ("d" "dired(d)" org-dired) ("k" "kill(k)" kill-org-all-buffer))))

(define-command (org-capture-code-reading)
  "Capture a note on the code at point into code-reading.org of `org-directory'."
  (require 'org)
  (let ((templates org-capture-templates))
    (unwind-protect
        (begin
          (set! org-capture-templates
                (list (list "r" "Code Reading" 'entry
                            (list 'file+headline
                                  (string-append org-directory "/code-reading.org")
                                  "Code Reading")
                            "* %U\n%a\n%i%?\n")))
          (org-capture #f "r"))
      (set! org-capture-templates templates))))

(define-command (org-find-file-feed)
  "Open feeds.org of `org-directory'."
  (require 'org)
  (find-file (string-append org-directory "/feeds.org")))

(define-command (org-dired)
  "List `org-directory' in Dired."
  (require 'org)
  (dired (expand-file-name org-directory)))

(define-command (kill-org-all-buffer)
  "Kill all the buffers that visit Org files."
  (require 'org)
  (let ((buffers (org-buffer-list)))
    (for-each kill-buffer buffers)
    (message "Killed %d buffers" (length buffers))))

(define-command (vc-choice)
  "Choose a version control command by a key."
  (user--choose "vc: "
                '(("d" "status(d)" vc-dir) ("l" "log(l)" vc-print-log) ("=" "diff(=)" vc-diff)
                  ("v" "commit(v)" vc-next-action) ("+" "update(+)" vc-update) ("i" "add(i)" vc-register)
                  ("u" "revert(u)" vc-revert) ("g" "blame(g)" vc-annotate)
                  ("~" "cat(~)" vc-revision-other-window))))

(define-command (occur-by-moccur . args)
  "Show the lines of the buffer matching a regexp, like `occur'.
ARGS is optionally the regexp."
  (apply occur args))

(global-set-key "C-x %" 'goto-matching-paren)
(global-set-key "C-RET" 'cua-set-rectangle-mark)
(global-set-key "<f7>" 'point-undo)
(global-set-key "S-<f7>" 'point-redo)

(provide 'user-commands)

;;; user-commands.scm ends here

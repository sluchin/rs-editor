;;; simple.scm --- basic editing commands -*- scheme -*-

;; Emacs の simple.el に当たるもの. ターミナルのアプリ (tui/) が読む.
;; コマンドは, 前置引数 (C-u, M-数字) があれば N に使う (Emacs の interactive "p" に当たる).
;; コマンドループは, 動かす前に変数 last-command (前のコマンド) と this-command を決める.

(define last-command #f
  "The name (a symbol) of the previous command.
A command can look at it, for example to append a kill to the previous one.")

(define this-command #f
  "The name (a symbol) of the running command.
A command can set it, so that the next command sees it as last-command.")

(define temporary-goal-column 0
  "The column that next-line and previous-line try to stay in.")

(define pending-undo-list #f
  "The undo records that are not undone yet, while undo is repeated.")

(define simple--interactive #f
  "True while a command is run from the keyboard (the terminal app sets it), like called-interactively-p.")

(define (simple--allow-extend args)
  "Return the ALLOW-EXTEND argument of a mark command: the second of ARGS, or true when called from the keyboard."
  (if (and (pair? args) (pair? (cdr args))) (cadr args) simple--interactive))

;; Like Emacs, call-interactively runs the command as if it was typed.
(define simple--call-interactively call-interactively)

(define (call-interactively command)
  "Call COMMAND as if it was typed with a key (the commands then act as called interactively)."
  (let ((saved simple--interactive))
    (set! simple--interactive #t)
    (unwind-protect
        (simple--call-interactively command)
      (set! simple--interactive saved))))

(define (simple--arg args)
  "Return the first of ARGS, or the numeric value of the prefix argument if ARGS is empty."
  (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args)))

;;; Moving

(define goal-column #f
  "The goal column of next-line and previous-line, or #f.
If it is a number, those commands move to that column of the line they move to.")

(define (simple--raw-arg args)
  "Return the first of ARGS, or the raw prefix argument (#f, a number, - or a list like (4)) if ARGS is empty."
  (if (null? args) (current-prefix-arg) (car args)))

(define simple--forward-char forward-char)
(define simple--backward-char backward-char)
(define simple--goto-char goto-char)

(define (simple--match-around regexp)
  "Return #t if a match for REGEXP in the line contains point, and set the match data.
(This is like thing-at-point-looking-at)."
  (let ((pt (point))
        (found #f))
    (save-excursion
      (goto-char (line-beginning-position))
      (let loop ()
        (when (re-search-forward regexp (line-end-position) #t)
          (cond ((> (match-beginning 0) pt) #f)
                ((>= (match-end 0) pt) (set! found #t))
                (else (loop))))))
    found))

(define (number-at-point)
  "Return the number at point, or #f if none is found.
Decimal numbers like \"14\" or \"-14.5\", as well as hex numbers like \"0xBEEF09\" or \"#xBEEF09\", are recognized."
  (cond ((simple--match-around "\\(0x\\|#x\\)\\([a-fA-F0-9]+\\)") (string->number (match-string 2) 16))
        ((simple--match-around "-?[0-9]+\\.?[0-9]*") (string->number (match-string 0)))
        (else #f)))

(define (simple--read-natnum prompt)
  "Return the numeric prefix argument, or read a number with PROMPT (like goto-char--read-natnum-interactive).
The number at point, if it is a natural number, is the default."
  (let ((arg (current-prefix-arg)))
    (if (and arg (not (pair? arg)))
        (prefix-numeric-value arg)
        (let ((n (number-at-point)))
          (read-number prompt (list (and n (integer? n) (>= n 0) n) (point)))))))

(define-command (goto-char . args)
  "Set point to POSITION, a number.
Interactively, POSITION is the numeric prefix argument, or read in the minibuffer;
the default is the natural number at point, and M-n also offers point.
ARGS is optionally the position."
  (simple--goto-char (if (pair? args) (car args) (simple--read-natnum "Go to char: "))))

(define shift-select-mode #t
  "Non-nil means a motion command with a shifted key (S-<right>, C-S-f and so on) starts or extends the region.
A motion without shift then deactivates a region started this way.")

(define-command (forward-char . args)
  "Move point N characters forward (backward if N is negative).
N is the prefix argument, or 1.  Signal an error at the end of the buffer.
ARGS is optionally the prefix argument."
  (simple--forward-char (simple--arg args)))

(define-command (backward-char . args)
  "Move point N characters backward (forward if N is negative).
N is the prefix argument, or 1.  Signal an error at the beginning of the buffer.
ARGS is optionally the prefix argument."
  (simple--backward-char (simple--arg args)))

(define-command (left-char . args)
  "Move point N characters to the left (to the right if N is negative).
The text is written from left to right, so this is backward-char.
ARGS is optionally the prefix argument."
  (backward-char (simple--arg args)))

(define-command (right-char . args)
  "Move point N characters to the right (to the left if N is negative).
The text is written from left to right, so this is forward-char.
ARGS is optionally the prefix argument."
  (forward-char (simple--arg args)))

;; After moving by a line: if the newline before point is invisible, go on to the line beyond (the lines
;; joined by an invisible newline are one line for `next-line', as for Emacs's `line-move').
(define (simple--skip-invisible-lines forward)
  (let skip ()
    (when (and (> (point) (point-min)) (invisible-p (- (point) 1))
               (or (not forward) (< (line-end-position) (point-max))))
      (forward-line (if forward 1 -1))
      (skip)))
  ;; 隠れた改行の後ろが, バッファの終わりなら, その手前 (最後の行の終わり) に留まる
  (when (and forward (eobp) (> (point) (point-min)) (invisible-p (- (point) 1)))
    (backward-char 1)))

(define (simple--visual-line-p)
  "Return #t if Visual Line mode is on in the current buffer."
  (or (buffer-minor-mode-p 'visual-line) (global-minor-mode-p 'visual-line)))

(define (simple--row-end starts)
  "Return the last position of the screen line that starts at the first of STARTS, the rows of the current line."
  (if (null? (cdr starts)) (line-end-position) (- (cadr starts) 1)))

(define (simple--rows-from-point)
  "Return the starts of the screen lines of the current line, beginning with that of point."
  (let loop ((starts (visual-row-starts (window-width))))
    (if (and (pair? (cdr starts)) (<= (cadr starts) (point)))
        (loop (cdr starts))
        starts)))

(define (simple--move-row forward goal)
  "Move point to the next screen line if FORWARD, else to the previous one, GOAL characters from its start.
Signal an error at the last or the first one."
  (let* ((current (car (simple--rows-from-point)))
         (all (visual-row-starts (window-width)))
         (go (lambda (starts) (goto-char (min (+ (car starts) goal) (simple--row-end starts))))))
    (if forward
        (let ((rest (cdr (member current all))))
          (cond ((pair? rest) (go rest))
                (else
                 (when (= (line-end-position) (point-max))
                   (goto-char (point-max))
                   (signal 'end-of-buffer '()))
                 (forward-line 1)
                 (simple--skip-invisible-lines #t)
                 (go (visual-row-starts (window-width))))))
        (let ((before (filter (lambda (start) (< start current)) all)))
          (unless (pair? before)
            (when (= (line-beginning-position) (point-min))
              (goto-char (point-min))
              (signal 'beginning-of-buffer '()))
            (forward-line -1)
            (simple--skip-invisible-lines #f)
            (set! before (visual-row-starts (window-width))))
          ;; 前の画面の行は, 手前の始めのうち最後のもの
          (goto-char (car (reverse before)))
          (go (simple--rows-from-point))))))

(define (simple--move-visual-line n)
  "Move point N screen lines, keeping the distance from the start of the screen line."
  (if (not (member last-command '(next-line previous-line)))
      (set! temporary-goal-column (- (point) (car (simple--rows-from-point)))))
  (let loop ((left (abs n)))
    (when (> left 0)
      (simple--move-row (> n 0) temporary-goal-column)
      (loop (- left 1)))))

(define (simple--move-line n)
  "Move point N lines, one line at a time, and to the goal column.
Signal an error if there are not N lines: point is then at the end of the buffer
(moving down) or at the beginning of the buffer (moving up)."
  (if (not (member last-command '(next-line previous-line)))
      (set! temporary-goal-column (current-column)))
  (let loop ((left (abs n)))
    (cond ((= left 0) (move-to-column (or goal-column temporary-goal-column)))
          ((> n 0)
           (when (= (line-end-position) (point-max))
             (goto-char (point-max))
             (signal 'end-of-buffer '()))
           (forward-line 1)
           (simple--skip-invisible-lines #t)
           (loop (- left 1)))
          (else
           (when (= (line-beginning-position) (point-min))
             (goto-char (point-min))
             (signal 'beginning-of-buffer '()))
           (forward-line -1)
           (simple--skip-invisible-lines #f)
           (loop (- left 1))))))

(define-command (next-line . args)
  "Move point to the next line, staying in the same column if possible.
If goal-column is a number, move to that column instead.  Signal an error at the last line.
In Visual Line mode, the lines are those of the screen.
ARGS is optionally the prefix argument."
  (if (and (simple--visual-line-p) (not goal-column))
      (simple--move-visual-line (simple--arg args))
      (simple--move-line (simple--arg args))))

(define-command (previous-line . args)
  "Move point to the previous line, staying in the same column if possible.
If goal-column is a number, move to that column instead.  Signal an error at the first line.
In Visual Line mode, the lines are those of the screen.
ARGS is optionally the prefix argument."
  (if (and (simple--visual-line-p) (not goal-column))
      (simple--move-visual-line (- (simple--arg args)))
      (simple--move-line (- (simple--arg args)))))

(define-command (beginning-of-visual-line . args)
  "Move point to the beginning of the current screen line.
With argument N other than 1, move forward N - 1 screen lines first.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (if (not (= n 1))
        (let loop ((left (abs (- n 1))))
          (when (> left 0)
            (simple--move-row (> n 1) 0)
            (loop (- left 1)))))
    (goto-char (car (simple--rows-from-point)))))

(define-command (end-of-visual-line . args)
  "Move point to the end of the current screen line.
With argument N other than 1, move forward N - 1 screen lines first.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (if (not (= n 1))
        (let loop ((left (abs (- n 1))))
          (when (> left 0)
            (simple--move-row (> n 1) 0)
            (loop (- left 1)))))
    (goto-char (simple--row-end (simple--rows-from-point)))))

(define-command (kill-visual-line . args)
  "Kill the rest of the screen line; at the end of the line, kill the newline.
With an argument N, kill to the start of the Nth screen line after this one.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args))
        (start (point)))
    (cond (arg
           (let ((n (prefix-numeric-value arg)))
             (let loop ((left (abs n)))
               (when (> left 0)
                 (simple--move-row (> n 0) 0)
                 (loop (- left 1))))))
          (else
           (if (eobp) (signal 'end-of-buffer '()))
           (let ((starts (simple--rows-from-point)))
             (cond ((= (point) (line-end-position)) (forward-char 1))
                   ((pair? (cdr starts)) (goto-char (cadr starts)))
                   (else (goto-char (line-end-position)))))))
    (simple--kill start (point))))

(define disabled-command-function #t
  "Non-nil means that a disabled command asks before it runs.  Answering ! turns this off for the session.")

(define disabled-commands '(upcase-region downcase-region set-goal-column scroll-left narrow-to-region narrow-to-page
                                          erase-buffer)
  "The commands that ask before they run when they are invoked from a key or M-x (Emacs marks them disabled).")

(define (simple--disabled-ok command)
  "Return #t if COMMAND may run now.
A disabled command invoked from a key or M-x asks first: n or C-g cancels it, y enables it for the session, SPC runs it once, ! enables all disabled commands."
  (if (and simple--interactive disabled-command-function (member command disabled-commands))
      (let loop ()
        (let ((key (read-key (format "You have invoked the disabled command %s.  Use this command? (n, y, SPC or !) " command) #t)))
          (cond ((member key '("n" "C-g")) #f)
                ((equal? key "y")
                 (set! disabled-commands (filter (lambda (c) (not (eq? c command))) disabled-commands))
                 #t)
                ((equal? key " ") #t)
                ((equal? key "!") (set! disabled-command-function #f) #t)
                (else (loop)))))
      #t))

(define-command (set-goal-column . args)
  "Set the current column as the goal column of next-line and previous-line.
With an argument, clear the goal column.
ARGS is optionally the prefix argument."
  (when (simple--disabled-ok 'set-goal-column)
    (if (simple--raw-arg args)
        (begin
          (set! goal-column #f)
          (message "No goal column"))
        (begin
          (set! goal-column (current-column))
          (message "Goal column %d (use set-goal-column with an arg to unset it)" goal-column)))))

(define-command (move-beginning-of-line . args)
  "Move point to the beginning of the line.
With argument N other than 1, move forward N - 1 lines first.
In Visual Line mode, C-a moves to the beginning of the screen line.
ARGS is optionally the prefix argument."
  (if (and (equal? this-command 'move-beginning-of-line) (simple--visual-line-p))
      (apply beginning-of-visual-line args)
      (let ((n (simple--arg args)))
        (if (not (= n 1)) (forward-line (- n 1)))
        (goto-char (line-beginning-position)))))

(define-command (move-end-of-line . args)
  "Move point to the end of the line.
With argument N other than 1, move forward N - 1 lines first.
If there are not that many lines above, go to the beginning of the buffer.
In Visual Line mode, C-e moves to the end of the screen line.
ARGS is optionally the prefix argument."
  (if (and (equal? this-command 'move-end-of-line) (simple--visual-line-p))
      (apply end-of-visual-line args)
      (let ((n (simple--arg args)))
        (if (and (not (= n 1)) (< (forward-line (- n 1)) 0))
            (goto-char (point-min))
            (goto-char (line-end-position))))))

(define-command (back-to-indentation . args)
  "Move point to the first non-whitespace character on this line.
ARGS is ignored."
  (goto-char (line-beginning-position))
  (looking-at "\\s-*")
  (goto-char (min (match-end 0) (line-end-position)))
  (backward-prefix-chars))

(define-command (beginning-of-buffer . args)
  "Move point to the beginning of the buffer.
With numeric argument N, put point N/10 of the way from the beginning.
Push the mark at the previous position, unless the argument is a list like (4)
or the mark is active.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (or (pair? arg) (region-active-p) (push-mark (point)))
    (let ((size (- (point-max) (point-min))))
      (goto-char (if (and arg (not (pair? arg)))
                     (+ (point-min) 1 (quotient (* size (prefix-numeric-value arg)) 10))
                     (point-min))))
    (if (and arg (not (pair? arg))) (forward-line 1))))

(define-command (end-of-buffer . args)
  "Move point to the end of the buffer.
With numeric argument N, put point N/10 of the way from the end.
Push the mark at the previous position, unless the argument is a list like (4)
or the mark is active.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (or (pair? arg) (region-active-p) (push-mark (point)))
    (let ((size (- (point-max) (point-min))))
      (goto-char (if (and arg (not (pair? arg)))
                     (- (point-max) (quotient (* size (prefix-numeric-value arg)) 10))
                     (point-max))))
    (if (and arg (not (pair? arg))) (forward-line 1))))

(define-command (forward-word . args)
  "Move point forward over N words (backward if N is negative).
Where a word ends is decided as in Emacs: Japanese kanji followed by kana make one word,
and so do other runs of characters of the same script.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (goto-char (forward-word-position (point) n))))

(define-command (backward-word . args)
  "Move point backward over N words (forward if N is negative).
ARGS is optionally the prefix argument."
  (forward-word (- (simple--arg args))))

(define-command (left-word . args)
  "Move point N words to the left (to the right if N is negative).
The text is written from left to right, so this is backward-word.
ARGS is optionally the prefix argument."
  (backward-word (simple--arg args)))

(define-command (right-word . args)
  "Move point N words to the right (to the left if N is negative).
The text is written from left to right, so this is forward-word.
ARGS is optionally the prefix argument."
  (forward-word (simple--arg args)))

(define (simple--goto-line args prompt relative)
  "Go to the line given by ARGS (or the prefix argument, or read with PROMPT).
If RELATIVE, count from the beginning of the accessible part; otherwise widen first, then
widen the buffer for good if the line is outside the accessible part."
  (let ((n (cond ((pair? args) (car args))
                 ((current-prefix-arg) (prefix-numeric-value (current-prefix-arg)))
                 (else (string->number (read-string prompt))))))
    (or (region-active-p) (push-mark (point)))
    (let ((pos (save-restriction
                 (if (not relative) (widen))
                 (goto-char (point-min))
                 (forward-line (- n 1))
                 (point))))
      (if (and (not relative) (buffer-narrowed-p)
               (not (and (<= (point-min) pos) (<= pos (point-max)))))
          (widen))
      (goto-char pos))))

(define-command (goto-line . args)
  "Go to line N, counting from line 1 at the beginning of the buffer.
N is the argument or the numeric prefix argument; otherwise read it in the minibuffer.
Push the mark at the previous position, unless the mark is active.
If the line is outside the narrowed part, widen the buffer.
ARGS is optionally the line number."
  (simple--goto-line args "Goto line: " #f))

(define-command (goto-line-relative . args)
  "Go to line N, counting from the line at the beginning of the accessible part.
N is the argument or the numeric prefix argument; otherwise read it in the minibuffer.
ARGS is optionally the line number."
  (simple--goto-line args "Goto line relative: " #t))

(define-command (scroll-up-command . args)
  "Scroll the text of the window up ARG lines; or near full screen if no ARG.
If ARG is `-', scroll downward.  If point would go out of the window, move it into the window.
Signal an error if the end of the buffer is already shown.
ARGS is optionally the prefix argument."
  (scroll-up (simple--raw-arg args)))

(define-command (scroll-down-command . args)
  "Scroll the text of the window down ARG lines; or near full screen if no ARG.
If ARG is `-', scroll upward.  If point would go out of the window, move it into the window.
Signal an error if the beginning of the buffer is already shown.
ARGS is optionally the prefix argument."
  (scroll-down (simple--raw-arg args)))

(define (make-string length char . multibyte)
  "Return a newly created string of length LENGTH, with CHAR in each element.
MULTIBYTE is ignored."
  (let ((one (char-to-string char)))
    (let loop ((i 0) (parts '()))
      (if (>= i length) (apply string-append parts) (loop (+ i 1) (cons one parts))))))

(define (window-width . window)
  "Return the width of WINDOW (the selected window if omitted) in columns."
  (apply window-total-width window))

(define (window-body-width . window)
  "Return the width of the text area of WINDOW (the selected window if omitted) in columns."
  (apply window-total-width window))

(define-command (scroll-left . args)
  "Scroll the selected window to the left by N columns (nearly a window width without an argument).
Return the new number of columns the window is scrolled.  This is a disabled command.
ARGS is optionally the argument used instead of the prefix argument."
  (when (simple--disabled-ok 'scroll-left)
    (let ((arg (if (null? args) (current-prefix-arg) (car args))))
      (set-window-hscroll #f (+ (window-hscroll #f)
                                (if arg (prefix-numeric-value arg) (- (window-width) 2)))))))

(define-command (scroll-right . args)
  "Scroll the selected window to the right by N columns (nearly a window width without an argument).
Return the new number of columns the window is scrolled.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (null? args) (current-prefix-arg) (car args))))
    (set-window-hscroll #f (- (window-hscroll #f)
                              (if arg (prefix-numeric-value arg) (- (window-width) 2))))))

(define left-margin 0
  "Column for the default `indent-line-function' and the margin of the centering commands.")

(define (simple--center-current-line)
  "Center the text of the current line between `left-margin' and `fill-column'."
  (save-excursion
    (goto-char (line-beginning-position))
    (simple--delete-space " \t" #f)
    (goto-char (line-end-position))
    (simple--delete-space " \t" #f)
    (let ((line-length (current-column)))
      (when (> (- fill-column left-margin line-length) 0)
        (indent-line-to (+ left-margin (quotient (- fill-column left-margin line-length) 2)))))))

(define-command (center-line . args)
  "Center the line point is on, within the width specified by `fill-column'.
This means adding spaces to the beginning of the line so that all the text
is centered between the left margin and `fill-column'.
With a prefix argument N, center N lines (backward when negative).
ARGS is optionally the prefix argument."
  (let ((nlines (let ((arg (simple--raw-arg args))) (and arg (prefix-numeric-value arg)))))
    (let loop ()
      (unless (eqv? nlines 0)
        (simple--center-current-line)
        (cond ((not nlines) (set! nlines 0))
              ((> nlines 0) (set! nlines (- nlines 1)) (unless (eobp) (forward-line 1)))
              ((< nlines 0) (set! nlines (+ nlines 1)) (unless (bobp) (forward-line -1))))
        (loop))))
  #f)

(define-command (center-region . args)
  "Center each nonblank line starting in the region (FROM and TO).
ARGS is optionally the start and the end."
  (let* ((from (if (pair? args) (car args) (region-beginning)))
         (to (if (pair? args) (cadr args) (region-end)))
         (low (min from to))
         (high (max from to)))
    (save-excursion
      (save-restriction
        (narrow-to-region low high)
        (goto-char low)
        (while (not (eobp))
          (unless (save-excursion (skip-chars-forward " \t") (eolp))
            (simple--center-current-line))
          (forward-line 1)))))
  #f)

(define-command (center-paragraph)
  "Center each nonblank line in the paragraph at or after point."
  (save-excursion
    (forward-paragraph 1)
    (unless (bolp) (newline 1))
    (let ((end (point)))
      (backward-paragraph 1)
      (center-region (point) end)))
  #f)

(define recenter-positions '(middle top bottom)
  "The places where successive calls of `recenter-top-bottom' put the line of point.
Each element is `middle', `top', `bottom', or a number of lines from the top of the window.")

(define simple--recenter-last #f)

(define (simple--recenter-next last)
  "Return the place in `recenter-positions' after LAST (the first place if LAST is the last or not there)."
  (let loop ((places recenter-positions))
    (cond ((null? places) (car recenter-positions))
          ((not (equal? (car places) last)) (loop (cdr places)))
          ((pair? (cdr places)) (car (cdr places)))
          (else (car recenter-positions)))))

(define-command (recenter-top-bottom . args)
  "Scroll the window so that the line of point is in the middle, then at the top, then at the bottom.
Successive calls cycle through the places in `recenter-positions'.
With a prefix argument ARG, put the line of point on line ARG of the window (negative counts from the bottom).
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (if arg
        (begin (set! simple--recenter-last #f) (recenter (prefix-numeric-value arg)))
        (let ((next (if (eq? last-command 'recenter-top-bottom)
                        (simple--recenter-next simple--recenter-last)
                        (car recenter-positions))))
          (set! simple--recenter-last next)
          (cond ((eq? next 'middle) (recenter))
                ((eq? next 'top) (recenter 0))
                ((eq? next 'bottom) (recenter -1))
                (else (recenter next)))))))

;;; Inserting and deleting

(define indent-tabs-mode #t
  "Non-nil means indentation can use tab characters.")

(define fill-prefix #f
  "The string that is inserted after a line break in filled text, or #f.")

(define (simple--spaces n)
  "Return a string of N spaces (the empty string if N is not positive)."
  (let loop ((n n) (result ""))
    (if (> n 0) (loop (- n 1) (string-append result " ")) result)))

(define (simple--indent-to column)
  "Insert tabs (if indent-tabs-mode) and spaces so that point gets to COLUMN."
  (let loop ()
    (let* ((current (current-column))
           (next-tab (* (+ (quotient current 8) 1) 8)))
      (cond ((and indent-tabs-mode (<= next-tab column))
             (insert "\t")
             (loop))
            ((< current column)
             (insert (simple--spaces (- column current))))))))

(define simple--move-to-column move-to-column)

(define-command (move-to-column . args)
  "Move point to column COLUMN in the current line, and return the column where it ends up.
The column of a tab or a wide character can be beyond COLUMN.
If the optional second argument FORCE is #t and the line is too short, add spaces (and tabs if
indent-tabs-mode) at the end of the line to reach COLUMN.  If FORCE is another true value and COLUMN
is in the middle of a tab, change the tab into spaces.
Interactively, COLUMN is the numeric prefix argument, or read in the minibuffer.
ARGS is optionally the column and the flag to insert spaces up to the column."
  (let* ((column (cond ((pair? args) (car args))
                       ((current-prefix-arg) (prefix-numeric-value (current-prefix-arg)))
                       (else (read-number "Move to column: "))))
         (force (and (pair? args) (pair? (cdr args)) (cadr args)))
         (reached (simple--move-to-column column)))
    (when (and force (> reached column) (equal? (char-before) "\t"))
      (backward-char 1)
      (let ((previous (current-column)))
        (if (< previous column)
            (begin
              ;; タブの前に桁までの空白を入れ, タブを消して, 元の桁まで字下げし直す
              (insert (simple--spaces (- column previous)))
              (delete-char 1)
              (let ((goal (point)))
                (simple--indent-to reached)
                (goto-char goal)
                (set! reached column)))
            (forward-char 1))))
    (when (and (< reached column) (eq? force #t))
      (simple--indent-to column)
      (set! reached column))
    reached))

(define delete-selection--on #f
  "True while `delete-selection-mode' is on.")

(define (delete-selection--active-p)
  "Return true if an active, non-empty region should be replaced by what the command inserts."
  (and delete-selection--on (region-active-p) (mark) (not (= (point) (mark)))
       (not (rectangle-mark-p))))

(define (delete-selection--delete)
  "Delete the active region for `delete-selection-mode', and return true if there was one."
  (and (delete-selection--active-p)
       (begin (delete-region (region-beginning) (region-end))
              #t)))

(define (delete-selection--before-insert)
  "Delete the active region before a typed character is inserted (`delete-selection-mode')."
  (delete-selection--delete))

(define-command (newline . args)
  "Insert N newlines.  N is the prefix argument, or 1.
Signal an error if N is negative.
ARGS is optionally the repeat count."
  (let ((n (simple--arg args)))
    (if (< n 0) (error "Repetition argument has to be non-negative"))
    (if (and simple--interactive (null? args)) (delete-selection--delete))
    (if (and simple--interactive (null? args) (= n 1) (global-minor-mode-p 'electric-indent))
        ;; キーから 1 つ入れるときは, electric-indent-mode のように字下げする
        (newline-and-indent-op indent-tabs-mode)
        (let loop ((n n))
          (when (> n 0)
            (insert "\n")
            (loop (- n 1)))))))

(define-command (open-line . args)
  "Insert N newlines and leave point before them.  N is the prefix argument, or 1.
In `rectangle-mark-mode', blank out the rectangle instead, like `open-rectangle'.
ARGS is optionally the prefix argument."
  (if (simple--rectangle-region-p)
      (begin (open-rectangle) (simple--rectangle-done))
      (let ((n (simple--arg args))
            (location (point)))
        (newline n)
        (goto-char location))))

(define-command (split-line . args)
  "Split the current line, moving the part beyond point to a new line below.
The new line gets the same indentation as the column of point.
ARGS is optionally the prefix argument."
  (skip-chars-forward " \t")
  (let ((column (current-column))
        (here (point))
        (prefix (cond ((string? (simple--raw-arg args)) (simple--raw-arg args))
                      ((simple--raw-arg args) #f)
                      (else fill-prefix))))
    (let ((has-prefix (and prefix
                           (save-excursion
                             (goto-char (line-beginning-position))
                             (looking-at (regexp-quote prefix))))))
      (newline 1)
      (if has-prefix (insert prefix))
      (simple--indent-to column)
      (goto-char here))))

(define-command (indent-for-tab-command . args)
  "Indent the current line or the region, or insert whitespace at point.
In a Lisp buffer, fix the indentation of the line; with an active region, indent the region.
Elsewhere, move to the next indent point of the previous line (indent-relative).
ARGS is ignored."
  (if (use-region-p)
      (indent-region (region-beginning) (region-end))
      (indent-for-tab-op indent-tabs-mode)))

(define-command (indent-region . args)
  "Indent each nonblank line in the region (the lines from START to END).
Without arguments, the region is used.  With a third argument COLUMN, indent every nonblank line to COLUMN.
ARGS is optionally the start, the end and the column."
  (cond ((null? args) (indent-region (region-beginning) (region-end)))
        ((and (pair? (cddr args)) (caddr args))
         ;; COLUMN: 空でない行を, 全て COLUMN に字下げする
         (let ((column (prefix-numeric-value (caddr args)))
               (tail (- (point-max) (max (car args) (cadr args)))))
           (save-excursion
             (goto-char (min (car args) (cadr args)))
             (unless (bolp) (forward-line 1))
             (let loop ()
               (when (< (point) (- (point-max) tail))
                 (delete-region (point) (begin (skip-chars-forward " \t") (point)))
                 (unless (eolp) (indent-to column 0))
                 (forward-line 1)
                 (loop))))
           (set-deactivate-mark #t)))
        (else
         (indent-region-op (car args) (cadr args) indent-tabs-mode)
         (set-deactivate-mark #t)
         (message "Indenting region...done"))))

(define-command (indent-sexp . args)
  "Indent each line of the list starting just after point (Lisp buffers only).
ARGS is ignored."
  (indent-sexp-op indent-tabs-mode))

(define-command (indent-rigidly . args)
  "Indent all lines starting in the region by ARG columns (the prefix argument, default 1).
Without START and END, the region is used.
ARGS is optionally the start, the end and the argument used instead of the prefix argument."
  (let* ((raw (simple--raw-arg (if (> (length args) 2) (cddr args) '())))
         (n (prefix-numeric-value raw))
         (start (if (null? args) (region-beginning) (car args)))
         (end (if (null? args) (region-end) (cadr args))))
    ;; 点は, 字下げの中なら, 新しい字下げの終わりへ. そうでなければ, 本文と一緒に動かす
    (let ((target (point)))
      (goto-char start)
      (if (not (bolp)) (forward-line 1))
      (let loop ((end end))
        (when (< (point) end)
          (let ((size (buffer-size))
                (bol (point)))
            (looking-at "[ \t]*")
            (let* ((space-end (match-end 0))
                   (blank (begin (goto-char space-end) (eolp)))
                   (indent (current-column)))
              (delete-region bol space-end)
              (goto-char bol)
              (if (not blank)
                  (simple--indent-to (max 0 (+ indent n))))
              (let ((delta (- (- (point) bol) (- space-end bol))))
                (cond ((> target space-end) (set! target (+ target delta)))
                      ((>= target bol) (set! target (point))))))
            (forward-line 1)
            (loop (+ end (- (buffer-size) size))))))
      (goto-char target))))

(define-command (tab-to-tab-stop . args)
  "Insert whitespace at point, then move to the next tab stop (a multiple of 8 columns).
ARGS is ignored."
  (let ((next (* (+ (quotient (current-column) 8) 1) 8)))
    (simple--delete-space " \t" #t)
    (simple--indent-to next)))

(define-command (set-fill-prefix . args)
  "Set the fill prefix to the current line up to point.
At the beginning of a line, cancel the fill prefix.
ARGS is ignored."
  (let ((prefix (buffer-substring (line-beginning-position) (point))))
    (set! fill-prefix (if (equal? prefix "") #f prefix))
    (if fill-prefix
        (message "fill-prefix: \"%s\"" fill-prefix)
        (message "fill-prefix canceled"))))

;; Emacs's lisp--fill-line-simple: break a long line of code before the sexp that crosses the fill column.
(define (simple--fill-line-simple)
  (save-excursion
    (save-restriction
      (narrow-to-region (line-beginning-position) (line-end-position))
      (goto-char (point-min))
      (let loop ()
        (when (and (not (eobp)) (re-search-forward "\\_>" #f #t))
          (when (> (current-column) fill-column)
            (let ((start (point)))
              (backward-sexp)
              (if (and (> (point) (point-min)) (member (char-before) '("(" "[")))
                  (goto-char start)
                  (begin
                    (skip-chars-backward " \t")
                    (insert "\n")
                    (forward-sexp)))))
          (when (not (eobp)) (forward-char 1))
          (loop))))))

;; Emacs's lisp-fill-paragraph: fill a comment, the docstring around point, or break a line of code.
(define (simple--fill-lisp)
  (let ((here (syntax-ppss))
        (at-end (syntax-ppss (line-end-position))))
    (cond ((or (list-ref here 4) (list-ref at-end 4))
           (fill-paragraph-op fill-column fill-prefix indent-tabs-mode))
          ((list-ref here 3)
           (let* ((open (list-ref here 8))
                  (start (+ open 1))
                  (end (condition-case e
                           (save-excursion (goto-char open) (forward-sexp 1) (- (point) 1))
                         (error (point-max)))))
             ;; The first line of a string is filled by itself, the rest as one text.
             (if (<= (line-beginning-position) start)
                 (fill-text-op start (min (line-end-position) end) fill-column fill-prefix indent-tabs-mode)
                 (fill-text-op (save-excursion (goto-char start) (forward-line 1) (point))
                               end fill-column fill-prefix indent-tabs-mode))))
          (else (simple--fill-line-simple)))))

(define-command (fill-paragraph . args)
  "Fill the paragraph at or after point.
With an active region (from the keyboard), fill each paragraph of the region.
In a Lisp buffer, fill the comment or the docstring around point, or break a long line of code.
ARGS is ignored."
  (cond ((and simple--interactive (use-region-p) (not (= (region-beginning) (region-end))))
         (fill-region))
        ((eq? (syntax-dialect) 'fundamental)
         (fill-paragraph-op fill-column fill-prefix indent-tabs-mode))
        (else (simple--fill-lisp)))
  #f)

(define-command (fill-region . args)
  "Fill each of the paragraphs in the region.
Called from Lisp with FROM and TO, fill the paragraphs between them.
ARGS is optionally the start, the end and the justification."
  (let* ((from (min (if (null? args) (region-beginning) (car args))
                    (if (null? args) (region-end) (cadr args))))
         (to (max (if (null? args) (region-beginning) (car args))
                  (if (null? args) (region-end) (cadr args))))
         (tail (- (point-max) to))
         (text? (not (eq? (syntax-dialect) 'fundamental))))
    (save-excursion
      (goto-char from)
      (let loop ()
        (skip-chars-forward "\n \t")
        (when (< (point) (- (point-max) tail))
          (if text?
              (fill-text-op from (- (point-max) tail) fill-column fill-prefix indent-tabs-mode)
              (fill-paragraph-op fill-column fill-prefix indent-tabs-mode))
          (forward-paragraph)
          (loop))))
    #f))

(define comment-column 40
  "Column to indent a comment to.")

(define-command (comment-dwim . args)
  "Comment or uncomment the region, or insert a comment or move to the one on this line.
ARGS is ignored."
  (let ((region (use-region-p)))
    (comment-dwim-op (and region (mark)) comment-column indent-tabs-mode)
    (if region (set-deactivate-mark #t))))

(define-command (comment-line . args)
  "Comment or uncomment the current line, then move to the next line.
With an active region, comment or uncomment the lines it covers instead.
ARGS is ignored."
  (if (use-region-p)
      (let ((from (save-excursion (goto-char (region-beginning)) (line-beginning-position)))
            (to (region-end)))
        (comment-region-op from to indent-tabs-mode)
        (set-deactivate-mark #t))
      (let ((from (line-beginning-position))
            (to (min (+ (line-end-position) 1) (+ (buffer-size) 1))))
        (comment-region-op from to indent-tabs-mode)
        (forward-line 1)
        (back-to-indentation))))

(define (comment--region-lines add)
  "Add, with ADD, or remove the comments of the lines of the region."
  (unless (mark) (user-error "The mark is not set now, so there is no region"))
  (let ((from (save-excursion (goto-char (region-beginning)) (line-beginning-position))))
    (comment-force-op from (region-end) add indent-tabs-mode))
  (set-deactivate-mark #t))

(define-command (comment-region)
  "Comment each line of the region, even a line that is already a comment."
  (comment--region-lines #t))

(define-command (uncomment-region)
  "Remove the comment from each line of the region."
  (comment--region-lines #f))

(define-command (comment-set-column . args)
  "Set the comment column to the argument, or to the current column.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (set! comment-column (if (number? arg) arg (current-column)))
    (message "Comment column set to %d" comment-column)))

(define-command (default-indent-new-line . args)
  "Break the line at point and delete the spaces around the break.
The new line is not indented yet: indentation comes with the indentation commands.
ARGS is ignored."
  (newline 1)
  (save-excursion
    (backward-char 1)
    (simple--delete-space " \t" #f))
  (simple--delete-space " \t" #f))

(define simple--delete-char delete-char)

(define-command (delete-char . args)
  "Delete the following N characters (previous if N is negative).
Optional second arg KILLFLAG non-nil means to kill (save in kill ring) instead of delete.
Interactively, N is the prefix argument, and KILLFLAG is true if there is a prefix argument.
ARGS is optionally the repeat count and the flag to save the text in the kill ring."
  (let ((n (simple--arg args))
        (kill (if (and (pair? args) (pair? (cdr args))) (cadr args) (and (null? args) (current-prefix-arg)))))
    (if (and simple--interactive (not kill) (delete-selection--delete))
        #f
        (if kill
            (let ((target (+ (point) n)))
              (if (or (< target (point-min)) (> target (point-max)))
                  (signal 'args-out-of-range (list (string->symbol (format "#<buffer %s>" (buffer-name))) (point) target))
                  (simple--kill (point) target)))
            (simple--delete-char n)))
    #f))

(define-command (delete-forward-char . args)
  "Delete the N characters after point (the N characters before point if N is negative).
ARGS is optionally the prefix argument."
  (delete-char (simple--arg args)))

(define-command (delete-backward-char . args)
  "Delete the N characters before point (the N characters after point if N is negative).
ARGS is optionally the prefix argument."
  (delete-char (- (simple--arg args))))

(define (simple--delete-space chars backward-only)
  "Delete the characters of CHARS around point (only before point if BACKWARD-ONLY is true)."
  (let* ((original (point))
         (end (if backward-only
                  original
                  (begin (skip-chars-forward chars) (point))))
         (start (begin (skip-chars-backward chars) (point))))
    (delete-region start end)))

(define-command (delete-horizontal-space . args)
  "Delete all spaces and tabs around point.
With an argument, delete them only before point.
ARGS is optionally the prefix argument."
  (simple--delete-space " \t" (simple--raw-arg args)))

(define (simple--fixup-whitespace)
  "Fix up white space between objects around point: leave no space or one space."
  (save-excursion
    (simple--delete-space " \t" #f)
    (if (or (looking-at "^\\|$\\|\\s)")
            (save-excursion
              (backward-char 1)
              (looking-at "$\\|\\s(\\|\\s'")))
        #f
        (insert " "))))

(define-command (just-one-space . args)
  "Delete all spaces and tabs around point, leaving one space (or N spaces).
If N is negative, delete newlines as well, leaving -N spaces.
ARGS is optionally the prefix argument."
  (let* ((n (simple--arg args))
         (chars (if (< n 0) " \t\n\r" " \t")))
    (skip-chars-backward chars)
    (let* ((count (- (abs n) (skip-chars-forward " " (+ (abs n) (point)))))
           (middle (point))
           (end (begin (skip-chars-forward chars) (point))))
      (delete-region middle end)
      (insert (simple--spaces count)))))

(define simple--cycle-context #f
  "The state of cycle-spacing: (original-point whitespace-string n last-action).")

(define (simple--cycle-restore)
  "Put back the white space cycle-spacing found."
  (simple--delete-space " \t\n\r" #f)
  (insert (list-ref simple--cycle-context 1))
  (goto-char (list-ref simple--cycle-context 0)))

(define-command (cycle-spacing . args)
  "Manipulate the white space around point in a cycle.
The first call leaves one space (just-one-space), the second deletes all the
white space, and the third restores it.  Repeat the command to cycle.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (when (or (not (equal? last-command 'cycle-spacing)) (not simple--cycle-context))
      (let ((original (point)))
        (save-excursion
          (skip-chars-backward " \t\n\r")
          (let ((start (point)))
            (skip-chars-forward " \t\n\r")
            (set! simple--cycle-context
                  (list original (buffer-substring start (point)) n #f))))))
    (let* ((actions '(just-one-space delete-all-space restore))
           (last (list-ref simple--cycle-context 3))
           (action (cond ((not last) (car actions))
                         ((eq? last 'just-one-space) 'delete-all-space)
                         ((eq? last 'delete-all-space) 'restore)
                         (else 'just-one-space))))
      (simple--cycle-restore)
      (cond ((eq? action 'just-one-space) (just-one-space n))
            ((eq? action 'delete-all-space) (simple--delete-space " \t\n\r" #f)))
      (set! simple--cycle-context (list (list-ref simple--cycle-context 0)
                                        (list-ref simple--cycle-context 1)
                                        (list-ref simple--cycle-context 2)
                                        action)))))

(define-command (delete-indentation . args)
  "Join this line to the previous one and fix up the white space at the join.
With an argument, join the current line to the following line.
When BEG and END are given, join all lines in the region they define.
Interactively, BEG and END are the start and the end of the region if it is
active (the region is ignored if there is a prefix argument).
ARGS is optionally the argument used instead of the prefix argument, the start and the end."
  (set-deactivate-mark #t)
  (let* ((interactive (null? args))
         (arg (simple--raw-arg args))
         (beg (if interactive
                  (and (use-region-p) (region-beginning))
                  (and (pair? args) (pair? (cdr args)) (cadr args))))
         (end (if interactive
                  (and (use-region-p) (region-end))
                  (and beg (pair? (cddr args)) (caddr args)))))
    (if (and beg (not arg))
        (begin
          (goto-char beg)
          (if (> end (line-end-position)) (goto-char end)))
        (begin
          (set! beg (- (line-beginning-position (if arg 2 1)) 1))
          (if arg (forward-line 1))))
    (let loop ()
      (when (and (> (line-beginning-position) beg)
                 (forward-line 0)
                 (equal? (char-before) "\n"))
        (delete-char -1)
        (simple--fixup-whitespace)
        (loop)))))

(define-command (delete-blank-lines . args)
  "On a blank line, delete all the surrounding blank lines, leaving just one.
On an isolated blank line, delete that one.
On a nonblank line, delete any blank lines that follow it.
ARGS is ignored."
  (let ((this-blank #f) (single-blank #f))
    (save-excursion
      (goto-char (line-beginning-position))
      (set! this-blank (looking-at "[ \t]*$"))
      (set! single-blank
            (and this-blank
                 (not (looking-at "[ \t]*\n[ \t]*$"))
                 (or (bobp)
                     (begin (forward-line -1)
                            (not (looking-at "[ \t]*$")))))))
    (when this-blank
      (goto-char (line-beginning-position))
      (if single-blank (forward-line 1))
      (let ((from (point)))
        (delete-region from
                       (if (re-search-backward "[^ \t\n]" #f #t)
                           (begin (forward-line 1) (point))
                           (point-min)))))
    (when (not (and this-blank single-blank))
      (save-excursion
        (goto-char (line-end-position))
        (forward-line 1)
        (let ((from (point)))
          (delete-region from
                         (if (re-search-forward "[^ \t\n]" #f #t)
                             (begin (goto-char (line-beginning-position)) (point))
                             (point-max))))))
    (when (looking-at "^[ \t]*\n\\'")
      (delete-region (point) (point-max)))))

;;; Killing and yanking

(define select-enable-clipboard #t
  "Non-nil means kills also go to the clipboard, and a yank uses the clipboard text if another program changed it.
The terminal app and the batch mode have no clipboard (like Emacs in a terminal).")

(define simple--last-selected-text #f
  "The text that this editor put on the clipboard last.")

(define (simple--gui-set-selection text)
  "Put TEXT on the clipboard if select-enable-clipboard (Emacs's interprogram-cut-function)."
  (when select-enable-clipboard
    (set! simple--last-selected-text text)
    (condition-case e (gui-set-selection text) (error #f))))

(define (simple--gui-selection-value)
  "Return the clipboard text if select-enable-clipboard and another program changed it.
Otherwise return #f.  (Emacs's interprogram-paste-function)."
  (let ((text (and select-enable-clipboard (condition-case e (gui-selection-value) (error #f)))))
    (and (string? text)
         (not (equal? text ""))
         (not (equal? text simple--last-selected-text))
         (begin (set! simple--last-selected-text text) text))))

(define simple--kill-new kill-new)
(define simple--kill-append kill-append)
(define simple--current-kill current-kill)

(define (kill-new string . rest)
  "Make STRING the latest kill in the kill ring, and put it on the clipboard (see select-enable-clipboard).
If REPLACE (the optional second argument) is true, replace the latest kill instead.
REST is optionally the flag to replace the last kill."
  (apply simple--kill-new string rest)
  (simple--gui-set-selection string)
  #f)

(define (kill-append string before-p)
  "Append STRING to the end of the latest kill (to the beginning if BEFORE-P), and put the kill on the clipboard."
  (simple--kill-append string before-p)
  (simple--gui-set-selection (simple--current-kill 0 #t))
  #f)

(define (current-kill n . rest)
  "Rotate the yanking point by N places, and return that kill.
If N is zero and another program put text on the clipboard, push that text as the latest kill, and return it.
If DO-NOT-MOVE (the optional second argument) is true, do not rotate the yanking point.
REST is optionally the flag not to move the yank pointer."
  (let ((pasted (and (= n 0) (simple--gui-selection-value))))
    (if pasted
        (begin
          (simple--kill-new pasted)
          pasted)
        (apply simple--current-kill n rest))))

(define (simple--with-clipboard command args)
  "Run COMMAND (interactively if ARGS is empty) with select-enable-clipboard set."
  (let ((saved select-enable-clipboard))
    (set! select-enable-clipboard #t)
    (unwind-protect
        (if (null? args) (call-interactively command) (apply (eval command) args))
      (set! select-enable-clipboard saved))))

(define-command (clipboard-kill-ring-save . args)
  "Copy the region to the kill ring and to the clipboard (kill-ring-save with select-enable-clipboard).
ARGS is optionally the start and the end."
  (simple--with-clipboard 'kill-ring-save args))

(define-command (clipboard-kill-region . args)
  "Kill the region, and put it on the clipboard (kill-region with select-enable-clipboard).
ARGS is optionally the start and the end."
  (simple--with-clipboard 'kill-region args))

(define-command (clipboard-yank . args)
  "Insert the clipboard text, or the latest kill (yank with select-enable-clipboard).
ARGS is optionally the argument used instead of the prefix argument."
  (simple--with-clipboard 'yank args))

(define (simple--kill from to)
  "Delete the text between FROM and TO and save it in the kill ring.
If the previous command was a kill, append the text to its kill."
  (let ((text (buffer-substring from to)))
    (condition-case err
        (delete-region from to)
      (text-read-only
       ;; like Emacs, copy the read-only text to the kill ring, and name the buffer in the error
       (kill-new text)
       (set! this-command 'kill-region)
       (signal 'text-read-only (list (string->symbol (format "#<buffer %s>" (buffer-name)))))))
    (if (equal? last-command 'kill-region)
        (kill-append text (< to from))
        (kill-new text))
    (set! this-command 'kill-region)
    (set-deactivate-mark #t)))

(define (simple--rectangle-region-p)
  "Return true if the active region is a rectangle."
  (and (rectangle-mark-p) (region-active-p)))

(define (simple--yank-rectangle)
  "Insert the last killed rectangle at the upper left corner of the active rectangle."
  (let* ((column (min (current-column) (save-excursion (goto-char (mark)) (current-column))))
         (top (min (point) (mark))))
    (simple--rectangle-done)
    (goto-char top)
    (move-to-column column #t)
    (yank-rectangle)))

(define (simple--rectangle-done)
  "Leave `rectangle-mark-mode' after a command used the rectangle."
  (set-rectangle-mark #f)
  (set-deactivate-mark #t))

;; 核の region-beginning と region-end に, マークを使わない状態での確認を足す. kill-region など, リージョンを使う
;; コマンドの全てに効く.

(define mark-even-if-inactive #t
  "Non-nil means you can use the mark even when inactive.
When it is non-nil, deactivation of the mark turns off region highlighting, but commands that use
the region behave as if the mark were still active.  When it is nil, they signal an error.
Unlike Emacs, the function `mark' returns the mark even when this is nil.")

(define simple--region-beginning region-beginning)
(define simple--region-end region-end)

(define (simple--check-mark-active)
  "Signal an error if the mark is inactive and `mark-even-if-inactive' is nil."
  (unless (or mark-even-if-inactive (region-active-p)) (signal 'mark-inactive '())))

(define (region-beginning)
  "Return the integer value of point or mark, whichever is smaller."
  (simple--check-mark-active)
  (simple--region-beginning))

(define (region-end)
  "Return the integer value of point or mark, whichever is larger."
  (simple--check-mark-active)
  (simple--region-end))

(define-command (kill-region . args)
  "Kill the text between point and the mark, or between the two positions FROM and TO.
The killed text is saved in the kill ring.
In `rectangle-mark-mode', kill the rectangle instead, like `kill-rectangle'.
ARGS is optionally the start and the end."
  (cond ((and (null? args) (simple--rectangle-region-p))
         (kill-rectangle)
         (simple--rectangle-done))
        ((null? args) (simple--kill (region-beginning) (region-end)))
        (else (simple--kill (car args) (cadr args)))))

(define-command (kill-ring-save . args)
  "Save the region in the kill ring, without killing it.
Called from Lisp with START and END, save the text between them.
In `rectangle-mark-mode', save the rectangle instead, like `copy-rectangle-as-kill'.
ARGS is optionally the start and the end."
  (if (and (null? args) (simple--rectangle-region-p))
      (begin (copy-rectangle-as-kill) (simple--rectangle-done))
      (let ((start (if (null? args) (region-beginning) (car args)))
            (end (if (null? args) (region-end) (cadr args))))
        (kill-new (buffer-substring (min start end) (max start end)))
        (set-deactivate-mark #t))))

(define-command (kill-line . args)
  "Kill the rest of the line; if there are no nonblanks there, kill through the newline.
With an argument N, kill that many lines from point; a negative N kills backward,
and 0 kills the text before point on the line.  Signal an error at the end of the buffer.
In Visual Line mode, C-k kills the screen line (`kill-visual-line').
ARGS is optionally the prefix argument."
  (if (and (equal? this-command 'kill-line) (simple--visual-line-p))
      (apply kill-visual-line args)
      (let ((arg (simple--raw-arg args))
            (start (point)))
        (if arg
            (forward-line (prefix-numeric-value arg))
            (begin
              (if (eobp) (signal 'end-of-buffer '()))
              (let ((end (line-end-position)))
                (if (save-excursion (skip-chars-forward " \t" end) (= (point) end))
                    (forward-line 1)
                    (goto-char end)))))
        (simple--kill start (point)))))

(define (simple--marker position from to)
  "Return where POSITION is after the text from FROM to TO was deleted."
  (let ((low (min from to)) (high (max from to)))
    (cond ((<= position low) position)
          ((>= position high) (- position (- high low)))
          (else low))))

(define-command (kill-whole-line . args)
  "Kill the current line, with its newline.
With an argument N, kill that many lines from the current line; a negative N kills
backward, also killing the preceding newline.  With 0, kill the line without its newline.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (null? args) (prefix-numeric-value (current-prefix-arg)) (or (car args) 1))))
    (if (and (> arg 0) (eobp) (save-excursion (forward-line 0) (eobp)))
        (signal 'end-of-buffer '()))
    (if (and (< arg 0) (bobp) (save-excursion (goto-char (line-end-position)) (bobp)))
        (signal 'beginning-of-buffer '()))
    (when (not (equal? last-command 'kill-region))
      (kill-new "")
      (set! last-command 'kill-region))
    (let* ((begin-position (point))
           (end-position
            (cond ((= arg 0)
                   (let ((p (save-excursion (forward-line 0) (point))))
                     (goto-char (line-end-position))
                     p))
                  ((< arg 0)
                   (let ((p (save-excursion (goto-char (line-end-position)) (point))))
                     (forward-line (+ 1 arg))
                     (if (not (bobp)) (backward-char 1))
                     p))
                  (else
                   (let ((p (save-excursion (forward-line 0) (point))))
                     (forward-line arg)
                     p)))))
      (kill-region begin-position end-position)
      (kill-region (simple--marker begin-position begin-position end-position) (point)))))

;;; Keyboard macros

(define simple--start-kbd-macro start-kbd-macro)
(define last-kbd-macro #f
  "Last kbd macro defined, as a list of key names (nil if none).")

(define executing-kbd-macro #f
  "Non-nil while a keyboard macro is executing.")

(define simple--end-kbd-macro-op end-kbd-macro)

(define (simple--end-kbd-macro)
  "Finish defining a keyboard macro and remember it in `last-kbd-macro'."
  (simple--end-kbd-macro-op)
  (let ((keys (kbd-macro-last)))
    (set! last-kbd-macro (if (null? keys) #f keys))))

(define-command (start-kbd-macro . args)
  "Record subsequent keyboard input, defining a keyboard macro.
The commands are recorded even as they are executed.
With a prefix argument (or APPEND), append to the last macro instead of starting a new one.
ARGS is optionally the argument used instead of the prefix argument."
  (simple--start-kbd-macro (if (null? args) (current-prefix-arg) (car args)))
  #f)

(define-command (end-kbd-macro . args)
  "Finish defining a keyboard macro.
The definition was started by start-kbd-macro.  The macro is now available for use with
call-last-kbd-macro.  With numeric arg, repeat the macro now that many times, counting the
definition just completed as the first repetition.  An argument of zero means repeat until error.
ARGS is optionally the argument used instead of the prefix argument."
  (simple--end-kbd-macro)
  (let ((n (cond ((null? args) (prefix-numeric-value (current-prefix-arg)))
                 ((car args) (prefix-numeric-value (car args)))
                 (else 1))))
    (cond ((= n 0) (execute-kbd-macro last-kbd-macro 0))
          ((> n 1) (execute-kbd-macro last-kbd-macro (- n 1)))))
  #f)

(define-command (call-last-kbd-macro . args)
  "Call the last keyboard macro that you defined.
A prefix argument serves as a repeat count.  Zero means repeat until error.
ARGS is optionally the repeat count."
  (if (kbd-macro-defining-p)
      (begin (simple--end-kbd-macro) (execute-kbd-macro last-kbd-macro 1))
      (if (not last-kbd-macro)
          (error "No kbd macro has been defined")
          (execute-kbd-macro last-kbd-macro
                             (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args)))))
  #f)

;;; Keyboard macros (kmacro)

(define kmacro-counter 0 "Current keyboard macro counter.")
(define kmacro-last-counter 0 "Last counter inserted by `kmacro-insert-counter'.")
(define kmacro-counter-format "%d" "Format to use when inserting the keyboard macro counter.")

(define-command (kmacro-start-macro . args)
  "Record subsequent keyboard input, defining a keyboard macro.
Without a prefix argument, the counter is reset to 0.  With a numeric prefix argument, the
counter is set to it.  With C-u, append to the last macro and keep the counter.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (null? args) (current-prefix-arg) (car args))))
    (if (kbd-macro-defining-p)
        (message "Already defining keyboard macro.")
        (begin
          (if (not (pair? arg)) (kmacro--push-last))
          (if (not (pair? arg))
              (begin (set! kmacro-last-counter kmacro-counter)
                     (set! kmacro-counter (if arg (prefix-numeric-value arg) 0))))
          (simple--start-kbd-macro (pair? arg)))))
  #f)

(define-command (kmacro-insert-counter . args)
  "Insert the next value of the keyboard macro counter and increment it.
With a numeric prefix argument, increment by that amount.  With C-u, insert the previous
value without incrementing.
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (if (null? args) (current-prefix-arg) (car args))))
    (if (pair? arg)
        (insert (format kmacro-counter-format kmacro-last-counter))
        (begin
          (insert (format kmacro-counter-format kmacro-counter))
          (set! kmacro-last-counter kmacro-counter)
          (set! kmacro-counter (+ kmacro-counter (prefix-numeric-value arg)))
          ;; 実行中のキーボードマクロでなければ, 新しい値を知らせる
          (message "New macro counter value: %s (%d)"
                   (format kmacro-counter-format kmacro-counter) kmacro-counter))))
  #f)

(define-command (kmacro-start-macro-or-insert-counter . args)
  "Start defining a keyboard macro, or insert the counter if one is being defined.
ARGS is ignored."
  (if (or (kbd-macro-defining-p) (executing-kbd-macro-p))
      (kmacro-insert-counter)
      (kmacro-start-macro))
  #f)

(define-command (kmacro-end-macro . args)
  "Finish defining a keyboard macro.
With numeric arg, repeat the macro now that many times, counting the definition just
completed as the first repetition.  An argument of zero means repeat until error.
ARGS is optionally the repeat count."
  ;; マクロを動かしている間は, マクロを終えるキーを無視する (Emacs と同じ)
  (when (not executing-kbd-macro)
    (if (not (kbd-macro-defining-p))
        (error "Not defining keyboard macro")
        (begin
          (end-kbd-macro (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args)))
          (if (not last-kbd-macro) (message "Ignore empty macro")))))
  #f)

(define-command (kmacro-end-and-call-macro . args)
  "Call the last keyboard macro, ending the definition first if one is in progress.
A prefix argument serves as a repeat count; zero means repeat until error.
ARGS is optionally the repeat count."
  (if (kbd-macro-defining-p) (kmacro-end-macro 1))
  (if (not last-kbd-macro)
      (error "No kbd macro has been defined")
      (execute-kbd-macro last-kbd-macro
                         (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args))))
  #f)

(define-command (kmacro-end-or-call-macro . args)
  "End the keyboard macro being defined, or call the last one.
ARGS is ignored."
  (if (kbd-macro-defining-p)
      (kmacro-end-macro)
      (call-last-kbd-macro))
  #f)

(define-command (kmacro-name-last-macro . args)
  "Assign a name to the last keyboard macro defined.
ARGS is optionally the name."
  (if (not last-kbd-macro)
      (error "No keyboard macro defined")
      (let ((name (if (null? args) (read-string "Name for last kbd macro: ") (car args))))
        (if (equal? name "")
            (error "No command name given")
            (eval (list 'define-command (list (string->symbol name))
                        "Keyboard macro."
                        (list 'execute-kbd-macro (list 'quote last-kbd-macro) 1)
                        #f)))))
  #f)

;;; Case

(define (simple--casify-region mode args)
  "Convert the text between point and the mark, or between the two positions in ARGS, with MODE."
  (if (null? args)
      (casify-region mode (region-beginning) (region-end))
      (casify-region mode (car args) (cadr args)))
  #f)

(define (simple--casify-word mode args)
  "Convert the N words after point (before point if N is negative) with MODE.
Point moves to the end of the converted text, except for a negative N.
ARGS is optionally the prefix argument."
  (let* ((start (point))
         (far (save-excursion (forward-word (simple--arg args)) (point))))
    (goto-char (casify-region mode start far))
    #f))

(define-command (upcase-region . args)
  "Convert the region to upper case.
Called from Lisp with the two positions BEG and END, convert the text between them.
ARGS is optionally the start and the end."
  (and (simple--disabled-ok 'upcase-region) (simple--casify-region "upcase" args)))

(define-command (downcase-region . args)
  "Convert the region to lower case.
Called from Lisp with the two positions BEG and END, convert the text between them.
ARGS is optionally the start and the end."
  (and (simple--disabled-ok 'downcase-region) (simple--casify-region "downcase" args)))

(define-command (upcase-initials-region . args)
  "Upcase the initial of each word in the region.
Subsequent letters of each word are not changed.
Called from Lisp with the two positions BEG and END, convert the text between them.
ARGS is optionally the start and the end."
  (simple--casify-region "upcase-initials" args))

(define-command (capitalize-region . args)
  "Convert the region to capitalized form.
Capitalized form means each word's first character is upper case and the rest lower case.
Called from Lisp with the two positions BEG and END, convert the text between them.
ARGS is optionally the start and the end."
  (simple--casify-region "capitalize" args))

(define-command (upcase-word . args)
  "Convert to upper case from point to end of word, moving over.
With argument N, do this to that many words; a negative N converts the words before point
and leaves point where it is.
ARGS is optionally the repeat count."
  (simple--casify-word "upcase" args))

(define-command (downcase-word . args)
  "Convert to lower case from point to end of word, moving over.
With argument N, do this to that many words; a negative N converts the words before point
and leaves point where it is.
ARGS is optionally the repeat count."
  (simple--casify-word "downcase" args))

(define-command (capitalize-word . args)
  "Capitalize from point to the end of word, moving over.
With argument N, capitalize that many words; a negative N converts the words before point
and leaves point where it is.
ARGS is optionally the repeat count."
  (simple--casify-word "capitalize" args))

(define-command (kill-word . args)
  "Kill the characters forward until the end of a word.
With argument N, kill that many words.
ARGS is optionally the prefix argument."
  (let ((start (point)))
    (forward-word (simple--arg args))
    (simple--kill start (point))))

(define-command (backward-kill-word . args)
  "Kill the characters backward until the beginning of a word.
With argument N, kill that many words.
ARGS is optionally the prefix argument."
  (let ((start (point)))
    (backward-word (simple--arg args))
    (simple--kill start (point))))

(define-command (zap-to-char . args)
  "Kill up to and including the Nth occurrence of CHAR.
Interactively, N is the prefix argument and CHAR is read as a key.
ARGS is optionally the repeat count and the character."
  (let ((n (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args)))
        (char (if (or (null? args) (null? (cdr args)))
                  (let ((key (read-key "Zap to char: ")))
                    (if (equal? key "Enter") "\n" key))
                  (cadr args)))
        (start (point)))
    (simple--kill start (search-forward char #f #f n))))

(define-command (append-next-kill . args)
  "Cause the following command, if it is a kill, to append to the previous kill.
Interactively, it takes effect after this command.
ARGS is optionally the argument used instead of the prefix argument."
  (if (or (null? args) (car args))
      (begin
        (set! this-command 'kill-region)
        (message "If the next command is a kill, it will append"))
      (set! last-command 'kill-region)))

(define-command (ignore-preserving-kill-region . args)
  "Do nothing, but keep the kill that the previous command made for the next kill.
ARGS is ignored."
  (if (equal? last-command 'kill-region) (set! this-command 'kill-region)))

(define-command (yank . args)
  "Insert the most recent kill at point, and leave the mark at the start of the text.
With a plain prefix argument (C-u), leave point at the start and the mark at the end.
With a number N, insert the Nth most recent kill; with -, the second most recent.
In `rectangle-mark-mode', insert the last killed rectangle at the upper left corner of the
rectangle instead, like `yank-rectangle'.
ARGS is optionally the argument used instead of the prefix argument."
  (if (simple--rectangle-region-p)
      (simple--yank-rectangle)
      (begin
        (delete-selection--delete)
        (simple--yank args))))

(define (simple--yank args)
  "Yank the kill ring for `yank', with ARGS."
  (let ((arg (simple--raw-arg args)))
    (set! this-command #t)
    (push-mark (point))
    (insert-for-yank (current-kill (cond ((or (not arg) (pair? arg)) 0)
                                         ((eq? arg '-) -2)
                                         (else (- arg 1)))))
    (when (pair? arg)
      (let ((old (mark)))
        (set-mark-position (point))
        (goto-char old)))
    (if (eq? this-command #t) (set! this-command 'yank))))

(define-command (yank-pop . args)
  "Replace the text just yanked with the previous kill in the kill ring.
With an argument N, use the Nth previous kill.  If the previous
command was not a yank, read a kill from the kill ring in the minibuffer.
ARGS is optionally the prefix argument."
  (if (not (equal? last-command 'yank))
      ;; 直前が yank でなければ, kill-ring から選んで入れる (Emacs 28 以降と同じ)
      (let ((count (kill-ring-length)))
        (if (= count 0) (error "Kill ring is empty"))
        (let ((choice (completing-read "Yank from kill-ring: "
                                       (let loop ((i 0) (items '()))
                                         (if (< i count)
                                             (loop (+ i 1) (cons (current-kill i #t) items))
                                             (reverse items))))))
          (push-mark (point))
          (insert-for-yank choice)
          #f))
      (let ((n (simple--arg args)))
        (set! this-command 'yank)
        (let ((before (< (point) (mark))))
          (if before
              (delete-region (point) (mark))
              (delete-region (mark) (point)))
          (set-mark-position (point))
          (insert-for-yank (current-kill n))
          (when before
            (let ((old (mark)))
              (set-mark-position (point))
              (goto-char old)))))))

(define-command (insert-buffer . args)
  "Insert after point the contents of BUFFER, and leave point before it and the mark after it.
Interactively, read the name of BUFFER in the minibuffer.
ARGS is optionally the buffer name."
  (let* ((name (if (null? args)
                   (completing-read "Insert buffer: " (buffer-list) #f #t)
                   (car args)))
         (text (with-current-buffer name (buffer-string))))
    (push-mark (save-excursion (insert text) (point)))))

(define (simple--transpose mover arg)
  "Transpose the objects that MOVER moves over, as transpose-chars, transpose-words and transpose-lines do.
ARG is the number of times to move the object."
  (simple--transpose-pairs
   (lambda (x)
     (let* ((first (begin (mover x) (point)))
            (second (begin (mover (- x)) (point))))
       (list first second)))
   arg))

(define (simple--transpose-pairs aux arg)
  "Transpose the objects whose start and end AUX returns (a list of two positions) for a direction.
ARG is the number of times to move the object."
  (let ()
    (cond ((= arg 0)
           (let ((pos1 #f) (pos2 #f))
             (save-excursion
               (set! pos1 (aux 1))
               (goto-char (or (mark) (error "No mark set in this buffer")))
               (set! pos2 (aux 1))
               (simple--transpose-1 pos1 pos2))
             (exchange-point-and-mark #f)))
          ((> arg 0)
           (let* ((pos1 (aux -1)) (pos2 (aux arg)))
             (simple--transpose-1 pos1 pos2)
             (goto-char (car pos2))))
          (else
           (let ((pos1 (aux -1)))
             (goto-char (car pos1))
             (let ((pos2 (aux arg)))
               (simple--transpose-1 pos1 pos2)
               (goto-char (+ (car pos2) (- (cadr pos1) (car pos1))))))))))

(define (simple--transpose-1 pos1 pos2)
  "Swap the text of the two regions POS1 and POS2, each a list (start end), keeping the markers at their ends."
  (let* ((a (if (> (car pos1) (cadr pos1)) (list (cadr pos1) (car pos1)) pos1))
         (b (if (> (car pos2) (cadr pos2)) (list (cadr pos2) (car pos2)) pos2))
         (first (if (> (car a) (car b)) b a))
         (second (if (> (car a) (car b)) a b)))
    (if (> (cadr first) (car second)) (error "Don’t have two things to transpose"))
    (let* ((word (buffer-substring (car second) (cadr second)))
           (len1 (- (cadr first) (car first)))
           (len2 (string-length word))
           (boundary (save-excursion (goto-char (car second)) (point-marker))))
      (goto-char (cadr first))
      (insert-before-markers word)
      (let ((moved (buffer-substring (car first) (+ (car first) len1))))
        (delete-region (car first) (+ (car first) len1))
        (goto-char (marker-position boundary))
        (insert moved))
      (goto-char (+ (marker-position boundary) len1))
      (delete-region (point) (+ (point) len2))
      (marker-release boundary))))

(define-command (transpose-chars . args)
  "Interchange the characters around point, and move point forward over them.
At the end of a line, the previous two characters are interchanged.
With argument N, drag the character before point forward over N other characters.
In `rectangle-mark-mode', replace the rectangle contents with a string, like `string-rectangle'.
ARGS is optionally the prefix argument."
  (if (simple--rectangle-region-p)
      (begin (string-rectangle) (simple--rectangle-done))
      (begin
        (when (and (eolp) (not (bobp)))
          (backward-char 1))
        (simple--transpose forward-char (simple--arg args)))))

(define-command (transpose-words . args)
  "Interchange the words around point, and move point over the second.
With argument N, drag the word before or around point forward over N other words.
ARGS is optionally the prefix argument."
  (simple--transpose forward-word (simple--arg args)))

(define-command (transpose-lines . args)
  "Exchange the current line and the previous line, and leave point after both.
With argument N, move the previous line past N lines.
ARGS is optionally the prefix argument."
  (simple--transpose
   (lambda (n)
     (if (> n 0)
         (let ((short (forward-line n)))
           (if (not (equal? (char-before) "\n")) (set! short (+ short 1)))
           (if (> short 0) (newline short)))
         (forward-line n)))
   (simple--arg args)))

;; The code of the character that KEY stands for when quoted: C-x is 24, M-a is 225, RET is 13.
(define (simple--quoted-code key)
  (let loop ((rest key) (control #f) (meta #f))
    (cond ((and (> (string-length rest) 2) (equal? (substring rest 0 2) "C-"))
           (loop (substring rest 2 (string-length rest)) #t meta))
          ((and (> (string-length rest) 2) (equal? (substring rest 0 2) "M-"))
           (loop (substring rest 2 (string-length rest)) control #t))
          (else
           (let* ((named (cond ((equal? rest "Enter") 13) ((equal? rest "TAB") 9)
                               ((equal? rest "Escape") 27) ((equal? rest "Backspace") 127) ((equal? rest "SPC") 32)
                               (else #f)))
                  (code (or named (and (= (string-length rest) 1) (string-to-char rest))))
                  (ctl (cond ((not control) code)
                             ((not code) #f)
                             ((and (>= code 97) (<= code 122)) (- code 96))
                             ((and (>= code 64) (<= code 95)) (- code 64))
                             ((= code 63) 127)
                             ((= code 32) 0)
                             (else #f)))
                  (full (and ctl (if meta (and (< ctl 128) (+ ctl 128)) ctl))))
             (or full (error "Cannot insert %s" key)))))))

(define-command (quoted-insert . args)
  "Read a character and insert it as it is, N times.
A control key inserts its control character (C-x inserts ^X), a Meta key the character with the
eighth bit set (M-a inserts the character 225), RET inserts a carriage return.
ARGS is optionally the prefix argument."
  (let ((char (char-to-string (simple--quoted-code (read-key "C-q-")))))
    (let loop ((n (simple--arg args)))
      (when (> n 0)
        (insert char)
        (loop (- n 1))))))

;;; The mark

(define set-mark-command-repeat-pop #f
  "Non-nil means that repeating set-mark-command after popping a mark pops another one.")

(define-command (push-mark-command . args)
  "Set the mark at point; with an argument, set it even if it is already there.
If the mark is already at point, activate it instead.  The second argument
NOMSG, if true, suppresses the message.
ARGS is optionally the argument used instead of the prefix argument and the flag to suppress the message."
  (let ((arg (simple--raw-arg args))
        (nomsg (and (pair? args) (pair? (cdr args)) (cadr args)))
        (old (mark)))
    (if (or arg (not old) (not (= old (point))))
        (push-mark (point) nomsg #t)
        (begin
          (activate-mark)
          (if (not nomsg) (message "Mark activated"))))))

(define-command (pop-to-mark-command . args)
  "Jump to the mark, and pop a new position for the mark off the mark ring.
ARGS is ignored."
  (if (not (mark))
      (error "No mark set in this buffer")
      (begin
        (if (= (point) (mark)) (message "Mark popped"))
        (goto-char (mark))
        (pop-mark))))

(define-command (pop-global-mark . args)
  "Pop off the global mark ring and jump to the top location.
ARGS is ignored."
  (let* ((entry (global-mark-pop))
         (name (car entry))
         (position (cadr entry)))
    (switch-to-buffer name)
    (goto-char position)))

(define-command (set-mark-command . args)
  "Set the mark where point is, and activate it; or jump to the mark.
With a plain prefix argument (C-u), jump to the mark and pop the mark ring.
With C-u C-u, set the mark and activate it without the special cases.
Repeated, it activates or deactivates the mark.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (cond
     ((and (pair? arg) (> (prefix-numeric-value arg) 4))
      (push-mark-command #f))
     ((not (eq? this-command 'set-mark-command))
      (if arg
          (pop-to-mark-command)
          (push-mark-command #t)))
     ((and set-mark-command-repeat-pop (eq? last-command 'pop-global-mark) (not arg))
      (set! this-command 'pop-global-mark)
      (pop-global-mark))
     ((or (and set-mark-command-repeat-pop (eq? last-command 'pop-to-mark-command)) arg)
      (set! this-command 'pop-to-mark-command)
      (pop-to-mark-command))
     ((eq? last-command 'set-mark-command)
      (if (region-active-p)
          (begin (deactivate-mark) (message "Mark deactivated"))
          (begin (activate-mark) (message "Mark activated"))))
     (else (push-mark-command #f)))))

(define-command (exchange-point-and-mark . args)
  "Put the mark where point is now, and point where the mark is now.
The mark is activated, unless there is an argument (which deactivates it).
In `rectangle-mark-mode', move point and the mark to the other pair of corners, on their own lines,
so that the rectangle stays the same; with an argument, exchange them as usual.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args))
        (old (mark)))
    (if (not old) (error "No mark set in this buffer"))
    (if (and (not arg) (simple--rectangle-region-p))
        (simple--rotate-rectangle old)
        (begin
          (set-mark (point))
          (goto-char old)
          (simple--exchange-activation arg)))))

(define (simple--rotate-rectangle old)
  "Move point to the column of the mark, and the mark (at OLD) to the column of point."
  (let* ((point-column (current-column))
         (mark-column (save-excursion (goto-char old) (current-column)))
         (here (point-marker)))
    (goto-char old)
    (move-to-column point-column #t)
    (let ((new-mark (point-marker)))
      (goto-char (marker-position here))
      (move-to-column mark-column #t)
      (set-mark (marker-position new-mark))
      (marker-release new-mark))
    (marker-release here)))

(define (simple--exchange-activation arg)
  "Set the activation of the mark after `exchange-point-and-mark' with ARG."
  (if (not (eq? (and arg #t) (not (region-active-p))))
      (deactivate-mark)
      (activate-mark)))

(define-command (mark-whole-buffer . args)
  "Put point at the beginning and the mark at the end of the buffer.
ARGS is ignored."
  (push-mark (point))
  (push-mark (point-max) #f #t)
  (goto-char (point-min)))

(define-command (mark-word . args)
  "Set the mark at the end of the next word, or extend the region by a word.
With argument N, do it for N words (backward if N is negative).
ARGS is optionally the argument used instead of the prefix argument and the flag to extend the region."
  (let ((arg (simple--raw-arg args))
        (allow-extend (simple--allow-extend args)))
    (cond ((and allow-extend
                (or (and (equal? last-command this-command) (mark))
                    (region-active-p)))
           (let ((n (if arg
                        (prefix-numeric-value arg)
                        (if (< (mark) (point)) -1 1))))
             (set-mark (save-excursion
                         (goto-char (mark))
                         (forward-word n)
                         (point)))))
          (else
           (push-mark (save-excursion
                        (forward-word (prefix-numeric-value arg))
                        (point))
                      #f #t)))))

(define-command (keyboard-quit . args)
  "Deactivate the mark and cancel the running command by signaling a quit.
ARGS is ignored."
  (deactivate-mark)
  (signal 'quit '()))

(define-command (keyboard-escape-quit . args)
  "Exit the current mode in a general sense.
That is, deactivate the region, clear a prefix argument, or go back to just one window.
ARGS is ignored."
  (cond ((equal? last-command 'mode-exited) #f)
        ((region-active-p) (deactivate-mark))
        ((current-prefix-arg) #f)
        ((> (length (window-screen-list)) 1) (delete-other-windows))
        (else #f)))

;;; Prefix arguments

(define prefix-arg #f
  "The prefix argument for the next command: #f, a number, the symbol -, or a list like (4).")

(define last-command-event #f
  "The key (a string such as \"5\" or \"M-5\") that ran the command.")

(define universal-argument-mode #f
  "True while the keys 0-9, - and C-u make up a prefix argument (the universal-argument-map).")

(define (simple--prefix-state)
  "Pass the prefix command state to the next command: it will see the previous last-command."
  (set! this-command last-command))

(define (simple--event-digit)
  "Return the digit of the key that ran the command (the last character of last-command-event)."
  (let ((key (format "%s" last-command-event)))
    (string->number (substring key (- (string-length key) 1)))))

(define-command (universal-argument . args)
  "Begin a numeric argument for the following command.
Digits or minus sign following it make up the numeric argument.
C-u without digits or minus sign provides 4 as argument.
ARGS is ignored."
  (simple--prefix-state)
  (set! prefix-arg (list 4))
  (set! universal-argument-mode #t))

(define-command (universal-argument-more . args)
  "Multiply the prefix argument by 4 (C-u after C-u), or end the argument after digits.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (simple--prefix-state)
    (set! prefix-arg (cond ((pair? arg) (list (* 4 (car arg))))
                           ((eq? arg '-) (list -4))
                           (else arg)))
    (if (pair? prefix-arg) (set! universal-argument-mode #t))))

(define-command (digit-argument . args)
  "Part of the numeric argument for the next command: add the digit of the key.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args))
        (digit (simple--event-digit)))
    (simple--prefix-state)
    (set! prefix-arg (cond ((number? arg)
                            (+ (* arg 10) (if (< arg 0) (- digit) digit)))
                           ((eq? arg '-) (if (= digit 0) '- (- digit)))
                           (else digit)))
    (set! universal-argument-mode #t)))

(define-command (undefined)
  "Beep to tell the user this binding is undefined."
  (ding)
  (message "%s is undefined" last-command-event))

(define-command (negative-argument . args)
  "Begin a negative numeric argument for the next command, or negate it.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (simple--prefix-state)
    (set! prefix-arg (cond ((number? arg) (- arg))
                           ((eq? arg '-) #f)
                           (else '-)))
    (set! universal-argument-mode #t)))

;;; Information

(define (simple--single-key-description char)
  "Return how Emacs writes the ASCII character CHAR as a key, such as C-a or SPC."
  (let ((code (string-to-char char)))
    (cond ((= code 32) "SPC")
          ((= code 9) "TAB")
          ((= code 13) "RET")
          ((= code 27) "ESC")
          ((= code 127) "DEL")
          ((< code 32) (string-append "C-" (char-to-string (+ code 96))))
          (else char))))

(define-command (what-cursor-position . args)
  "Print information about the cursor position in the echo area.
It is the character after point with its codes, the position, and the column.
In a narrowed buffer, also show the accessible range as <BEG-END>.
ARGS is ignored."
  (let* ((total (buffer-size))
         (pos (point))
         (percent (simple--round-percent (- pos 1) (max 1 total)))
         (column (current-column))
         (range (if (and (= (point-min) 1) (= (point-max) (+ total 1)))
                    ""
                    (format " <%d-%d>" (point-min) (point-max)))))
    (if (eobp)
        (if (equal? range "")
            (message "%s" (format "point=%d of %d (EOB) column=%d" pos total column))
            (message "%s" (format "point=%d of %d (%d%%)%s column=%d" pos total percent range column)))
        (let* ((char (char-after))
               (code (string-to-char char))
               (shown (if (< code 128) (simple--single-key-description char) char))
               (encoding (if (>= code 128)
                             (format "(%d, #o%o, #x%x, file ...)" code code code)
                             (format "(%d, #o%o, #x%x)" code code code))))
          (message "%s" (format "Char: %s %s point=%d of %d (%d%%)%s column=%d"
                                shown encoding pos total percent range column))))))

(define (simple--round-percent n total)
  "Return 100 * N / TOTAL rounded to the nearest integer, ties to even (like Emacs round)."
  (let* ((numerator (* 100 n))
         (q (quotient numerator total))
         (r (remainder numerator total)))
    (cond ((> (* 2 r) total) (+ q 1))
          ((= (* 2 r) total) (if (even? q) q (+ q 1)))
          (else q))))

(define (simple--count-lines start end)
  "Return the number of lines between START and END."
  (let ((text (buffer-substring start end)))
    (if (equal? text "")
        0
        (let loop ((i 0) (n 0))
          (cond ((>= i (string-length text))
                 (if (equal? (substring text (- (string-length text) 1) (string-length text)) "\n") n (+ n 1)))
                ((equal? (substring text i (+ i 1)) "\n") (loop (+ i 1) (+ n 1)))
                (else (loop (+ i 1) n)))))))

(define (simple--count-words start end)
  "Return the number of words between START and END."
  (save-excursion
    (goto-char (min start end))
    (let ((limit (max start end)))
      (let loop ((words 0))
        (if (and (re-search-forward "\\W*\\w+" limit #t))
            (loop (+ words 1))
            words)))))

(define (simple--count-sentences start end)
  "Return the number of sentences between START and END, as Emacs's `count-sentences' does."
  (save-excursion
    (save-restriction
      (narrow-to-region (min start end) (max start end))
      (goto-char (point-min))
      (let ((sentences 0))
        (let loop ((prev (point)) (next (begin (forward-sentence 1) (point))))
          (when (and next (not (= prev next)))
            (set! sentences (+ sentences 1))
            (loop next (condition-case err (begin (forward-sentence 1) (point)) (error #f)))))
        (when (not (= (skip-chars-backward " \t\n") 0))
          (set! sentences (- sentences 1)))
        sentences))))

(define (simple--count-words-format label start end)
  "Return the message about the lines, sentences, words and characters between START and END.
LABEL is the word that starts the message."
  (let ((lines (simple--count-lines start end))
        (sentences (simple--count-sentences start end))
        (words (simple--count-words start end))
        (chars (- end start)))
    (format "%s has %d line%s, %d sentence%s, %d word%s, and %d character%s"
            label
            lines (if (= lines 1) "" "s")
            sentences (if (= sentences 1) "" "s")
            words (if (= words 1) "" "s")
            chars (if (= chars 1) "" "s"))))

(define-command (count-words-region . args)
  "Print the number of lines, sentences, words and characters in the region.
With a prefix argument, report on the whole buffer.
ARGS is optionally the start and the end."
  (if (and (pair? args) (pair? (cdr args)))
      (simple--count-words (car args) (cadr args))
      (if (current-prefix-arg)
          (message (simple--count-words-format (if (buffer-narrowed-p) "Narrowed part of buffer" "Buffer") (point-min) (point-max)))
          (message (simple--count-words-format "Region" (region-beginning) (region-end))))))

(define fill-column 70
  "The column beyond which automatic line breaking should happen.")

(define truncate-lines #f
  "Non-nil means do not display continuation lines: give each line one row, cut at the window edge.")

(define selective-display #f
  "A number N means that lines indented by N columns or more are not displayed.")

(define-command (set-fill-column . args)
  "Set fill-column to the argument.  With C-u, use the current column.
Interactively without a prefix argument, read the column in the minibuffer (the current column is the default).
ARGS is optionally the argument used instead of the prefix argument."
  (let ((arg (cond ((pair? args) (car args))
                   ((current-prefix-arg) (current-prefix-arg))
                   (else (read-number (format "Change fill-column from %s to: " fill-column) (current-column))))))
    (if (pair? arg) (set! arg (current-column)))
    (if (not (number? arg))
        (error "set-fill-column requires an explicit argument")
        (begin
          (message "Fill column set to %d (was %d)" arg fill-column)
          (set! fill-column arg)))))

(define-command (toggle-truncate-lines . args)
  "Toggle truncating of long lines for the current buffer.
With a positive argument, truncate; with zero or a negative one, wrap.
ARGS is optionally the prefix argument."
  (let* ((arg (simple--raw-arg args))
         (on (if (not arg)
                 (not truncate-lines)
                 (> (prefix-numeric-value arg) 0))))
    (set-buffer-display-setting 'truncate-lines on)
    (message "Truncate long lines %s" (if on "enabled" "disabled"))))

(define-command (toggle-debug-on-error . args)
  "Toggle `debug-on-error'.
When it is non-nil, a command that fails shows the error and the forms being evaluated in the `*Backtrace*' buffer.
ARGS is ignored."
  (set! debug-on-error (not debug-on-error))
  (message "Debug on Error %s globally" (if debug-on-error "enabled" "disabled")))

(define-command (set-selective-display . args)
  "Set selective-display of the current buffer to the argument; clear it if there is none.
When it is a number, lines indented by that many columns or more are not displayed.
ARGS is optionally the prefix argument."
  (let* ((arg (simple--raw-arg args))
         (value (and arg (prefix-numeric-value arg))))
    (set-buffer-display-setting 'selective-display value)
    (message "selective-display set to %s." (if value value "nil"))))

;;; Undoing

(define simple--undo-equiv '()
  "Which undo lists were made by undo: a list of (length value).
The value is what is left to undo (a list, #t or empty).  It is keyed by the length of the undo list.")

(define (simple--skip-boundaries ul)
  "Return the undo list UL without the boundaries (#f) at its front."
  (if (and (pair? ul) (not (car ul)))
      (simple--skip-boundaries (cdr ul))
      ul))

(define (simple--equiv-ref ul)
  "Return what undo recorded for the undo list UL, or #f."
  (let ((entry (assoc (length ul) simple--undo-equiv)))
    (and entry (cadr entry))))

(define (simple--equiv-set ul value)
  "Record VALUE for the undo list UL."
  (set! simple--undo-equiv
        (cons (list (length ul) value)
              (filter (lambda (entry) (not (equal? (car entry) (length ul))))
                      simple--undo-equiv))))

(define (simple--last-change-was-undo-p undo-list)
  "Return what undo recorded if the last change in UNDO-LIST was made by undo, else #f."
  (simple--equiv-ref (simple--skip-boundaries undo-list)))

;; Undoing in the region (Emacs `undo-make-selective-list').  A record is a position,
;; (BEGIN END) for inserted text, (TEXT POSITION) for deleted text, or a boundary.
;; A delta is (POSITION LENGTH), LENGTH being negative for inserted text.

(define simple--undo-in-region #f
  "Non-nil while the consecutive undo commands undo only the changes in the region.")

(define (simple--undo-delta record)
  "Return how undoing RECORD is offset from the positions of the older records."
  (cond ((not (pair? record)) '(0 0))
        ((string? (car record)) (list (abs (cadr record)) (string-length (car record))))
        (else (list (car record) (- (car record) (cadr record))))))

(define (simple--undo-adjust-pos pos deltas strict)
  "Return POS moved by DELTAS.  With STRICT, a delta at POS itself does not move it."
  (if (null? deltas)
      pos
      (let ((at (car (car deltas)))
            (len (cadr (car deltas))))
        (simple--undo-adjust-pos (if (if strict (< at pos) (<= at pos))
                                     (max at (- pos len))
                                     pos)
                                 (cdr deltas) strict))))

(define (simple--undo-adjust record deltas)
  "Return the undo RECORD with its positions moved by DELTAS."
  (cond ((number? record) (simple--undo-adjust-pos record deltas #f))
        ((string? (car record))
         (let ((pos (cadr record)))
           (list (car record)
                 (* (if (< pos 0) -1 1) (simple--undo-adjust-pos (abs pos) deltas #f)))))
        (else (let ((beg (simple--undo-adjust-pos (car record) deltas #f)))
                (list beg (max beg (simple--undo-adjust-pos (cadr record) deltas #t)))))))

(define (simple--undo-in-region-p record start end)
  "Return non-nil if the undo RECORD is entirely between START and END."
  (cond ((number? record) (<= start record end))
        ((string? (car record)) (<= start (abs (cadr record)) end))
        (else (and (>= (car record) start) (<= (cadr record) end)))))

(define (simple--undo-selective-list start end)
  "Return the records of the undo list for the changes between START and END."
  (let loop ((rest (buffer-undo-list)) (end end) (selected '(#f)) (deltas '()))
    (if (null? rest)
        (reverse selected)
        (let ((record (car rest)))
          (if (not record)
              (loop (cdr rest) end (if (car selected) (cons #f selected) selected) deltas)
              (let ((adjusted (simple--undo-adjust record deltas)))
                (if (simple--undo-in-region-p adjusted start end)
                    (loop (cdr rest)
                          (+ end (cadr (simple--undo-delta adjusted)))
                          (cons adjusted selected)
                          deltas)
                    (let ((delta (simple--undo-delta record)))
                      (loop (cdr rest) end selected
                            (if (= (cadr delta) 0) deltas (cons delta deltas)))))))))))

(define (simple--undo-more n)
  "Undo N more groups of changes from the pending undo list."
  (if (not (list? pending-undo-list))
      (error (if simple--undo-in-region
                 "No further undo information for region"
                 "No further undo information")))
  (set! pending-undo-list (primitive-undo n pending-undo-list))
  (if (null? pending-undo-list) (set! pending-undo-list #t)))

(define (simple--drop-point-records ul)
  "Return the undo list UL without the position records that undo made in its newest group."
  (let scan ((rest ul) (kept '()))
    (cond ((or (null? rest) (not (car rest))) ul)
          ((number? (car rest))
           (let ((position (car rest)))
             (let drop ((tail (cdr rest)) (kept kept))
               (cond ((or (null? tail) (not (car tail))) (append (reverse kept) tail))
                     ((equal? (car tail) position) (drop (cdr tail) kept))
                     (else (drop (cdr tail) (cons (car tail) kept)))))))
          (else (scan (cdr rest) (cons (car rest) kept))))))

(define-command (undo . args)
  "Undo some previous changes.  Repeat the command to undo more.
With a number N, undo N groups of changes.  After the other commands, the
undo starts again from the newest change, so undoing an undo redoes the change.
When the mark is active, or with \\[universal-argument] alone, undo only the changes
in the region.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args)))
    (set! this-command 'undo-start)
    (when (not (and (equal? last-command 'undo)
                    (or (eq? pending-undo-list #t)
                        (simple--last-change-was-undo-p (buffer-undo-list)))))
      (set! simple--undo-in-region (or (region-active-p) (and arg (not (number? arg)))))
      (set! pending-undo-list
            (if (and simple--undo-in-region (not (= (region-beginning) (region-end))))
                (simple--undo-selective-list (region-beginning) (region-end))
                (buffer-undo-list)))
      (simple--undo-more 1))
    (set! this-command 'undo)
    (let ((redo (and (not simple--undo-in-region)
                     (list? pending-undo-list)
                     (simple--equiv-ref pending-undo-list))))
      (simple--undo-more (if (number? arg) (prefix-numeric-value arg) 1))
      (let* ((ul (simple--skip-boundaries (buffer-undo-list)))
             (value (cond (simple--undo-in-region 'undo-in-region)
                          ((and (list? pending-undo-list)
                                (= (length ul) (length pending-undo-list)))
                           (or (simple--equiv-ref ul) 'empty))
                          (else pending-undo-list))))
        ;; the position records made by the undo are dropped, so the key is the list without them
        (set-buffer-undo-list (simple--drop-point-records (buffer-undo-list)))
        (simple--equiv-set (simple--skip-boundaries (buffer-undo-list)) value))
      (message (string-append (if redo "Redo" "Undo")
                              (if simple--undo-in-region " in region" ""))))))

(define-command (undo-redo . args)
  "Undo the last N undos, that is redo the last N changes that were undone.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (if (not (simple--last-change-was-undo-p (buffer-undo-list)))
        (error "No undone changes to redo")
        (let* ((undo-list (simple--skip-boundaries (buffer-undo-list)))
               (new-list (primitive-undo n undo-list))
               (new-pending (simple--last-change-was-undo-p new-list)))
          (message (if simple--undo-in-region "Redo in region" "Redo"))
          (set! this-command 'undo)
          (set! pending-undo-list (or new-pending '()))
          (set-buffer-undo-list new-list)))))

;;; Windows and buffers

(define simple--delete-window delete-window)
(define simple--delete-other-windows delete-other-windows)
(define simple--other-window other-window)

(define-command (split-window-below . args)
  "Split the selected window into two windows, one above the other.
ARGS is ignored."
  (split-window 'below))

(define-command (split-window-right . args)
  "Split the selected window into two windows side by side.
ARGS is ignored."
  (split-window 'right))

(define-command (delete-window . args)
  "Delete the selected window, or the window given as the argument.
ARGS is optionally the window."
  (apply simple--delete-window args))

(define-command (delete-other-windows . args)
  "Make the selected window fill the screen.
ARGS is ignored."
  (simple--delete-other-windows))

(define-command (other-window . args)
  "Select another window.  With argument N, select the Nth window after this one.
ARGS is optionally the prefix argument."
  (simple--other-window (simple--arg args)))

(define (simple--modified-file-buffers)
  "Return the names of the buffers that visit a file and are modified."
  (filter (lambda (name) (and (buffer-file-name name) (buffer-modified-p name)))
          (buffer-list)))

(define-command (save-buffers-kill-terminal . args)
  "Offer to save the modified buffers, and exit the editor.
Ask once more if modified buffers remain.
In a frame made for a client of the server, or if the editor is a daemon, just close the frame.
ARGS is ignored."
  (unless (server--kill-terminal) (save-buffers-kill-emacs)))

(define-command (save-buffers-kill-emacs . args)
  "Offer to save the modified buffers, and exit the editor, even if it is a daemon.
Ask once more if modified buffers remain, or if clients of the server wait.
ARGS is ignored."
  (let ((locked (filter (lambda (name) (emacs-lock--locked-p name)) (buffer-list))))
    (if (pair? locked)
        (error "Emacs cannot exit because buffer \"%s\" is locked" (car locked))))
  (save-some-buffers)
  (when (and (or (null? (simple--modified-file-buffers))
                 (yes-or-no-p "Modified buffers exist; exit anyway? "))
             (server--exit-p))
    (kill-emacs)))

;;; Transposing sexps, sentences and paragraphs

(define (simple--symbol-constituent-at pos)
  "True if the character at POS has word or symbol syntax (Emacs \\sw\\|\\s_)."
  (and (< pos (point-max)) (member (syntax-class-at pos) (list "w" "_")) #t))

(define (simple--transpose-sexps-pair arg)
  "Return the start and end of the sexp to transpose in the direction ARG (Emacs transpose-sexps-default-function)."
  (if (if (> arg 0)
          (simple--symbol-constituent-at (point))
          (and (not (bobp)) (simple--symbol-constituent-at (- (point) 1))))
      (begin
        (if (> arg 0) (skip-syntax-backward "w_") (skip-syntax-forward "w_"))
        (list (save-excursion (simple--forward-sexp arg) (point)) (point)))
      (begin
        (if (> arg 0) (skip-syntax-backward " .") (skip-syntax-forward " ."))
        (list (save-excursion (simple--forward-sexp arg) (point))
              (begin
                (let loop ()
                  (when (or (forward-comment (if (> arg 0) 1 -1))
                            (not (= 0 (if (> arg 0) (skip-syntax-forward ".") (skip-syntax-backward ".")))))
                    (loop)))
                (point))))))

(define-command (transpose-sexps . args)
  "Like transpose-chars, but applies to sexps.  Point must be between the two sexps.
With argument N, drag the sexp before point forward past N other sexps (backward if negative).
With zero, interchange the sexps ending at or after point and at or after mark.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (if simple--interactive
        (condition-case e
            (simple--transpose-pairs simple--transpose-sexps-pair n)
          (scan-error (user-error "Not between two complete sexps")))
        (simple--transpose-pairs simple--transpose-sexps-pair n))))

(define-command (transpose-sentences . args)
  "Interchange the current sentence with the next one.
With argument N, move the current sentence past N sentences.
ARGS is optionally the prefix argument."
  (simple--transpose forward-sentence (simple--arg args)))

(define-command (transpose-paragraphs . args)
  "Interchange the current paragraph with the next one.
With argument N, move the current paragraph past N paragraphs.
ARGS is optionally the prefix argument."
  (simple--transpose forward-paragraph (simple--arg args)))

;;; Pages

(define simple--page-mark (char-to-string 12)
  "The form feed character that starts a page boundary line.")

(define (simple--page-forward-search)
  "Move point past the next page delimiter (a form feed at the start of a line); return false if none."
  (let loop ()
    (if (search-forward simple--page-mark #f #t)
        (if (= (line-beginning-position) (- (point) 1)) #t (loop))
        #f)))

(define (simple--page-backward-search)
  "Move point to the start of the previous page delimiter; return false if none."
  (let loop ()
    (if (search-backward simple--page-mark #f #t)
        (if (= (line-beginning-position) (point)) #t (loop))
        #f)))

(define-command (forward-page . args)
  "Move forward to page boundary.  With argument N, repeat, or go back if negative.
A page boundary is a line that starts with a form feed.
ARGS is optionally the prefix argument."
  (let loop ((count (simple--arg args)))
    (cond ((and (> count 0) (not (eobp)))
           (if (and (bolp) (equal? (char-after) simple--page-mark))
               (begin
                 (set-match-data (list (point) (+ (point) 1)))
                 (forward-char 1))
               (begin
                 (if (bolp) (forward-char 1))
                 (if (not (simple--page-forward-search)) (goto-char (point-max)))))
           (loop (- count 1)))
          ((and (< count 0) (not (bobp)))
           (let ((here (point)))
             (if (and (simple--page-backward-search) (= (+ (point) 1) here))
                 #t
                 (goto-char here)))
           (when (not (bobp))
             (forward-char -1)
             (if (simple--page-backward-search)
                 (goto-char (+ (point) 1))
                 (goto-char (point-min))))
           (loop (+ count 1))))))

(define-command (backward-page . args)
  "Move backward to page boundary.  With argument N, repeat, or go forward if negative.
ARGS is optionally the prefix argument."
  (forward-page (- (simple--arg args))))

(define-command (mark-page . args)
  "Put the mark at the end of the page and point at the beginning.
With argument N, mark the page N pages forward (backward if negative).
ARGS is optionally the prefix argument."
  (let ((arg (let ((raw (simple--raw-arg args))) (if raw (prefix-numeric-value raw) 0))))
    (cond ((> arg 0) (forward-page arg))
          ((< arg 0) (forward-page (- arg 1))))
    (forward-page 1)
    (push-mark (point) #t #t)
    (forward-page -1)))

;;; Narrowing

(define simple--narrow-to-region narrow-to-region)
(define simple--widen widen)

(define-command (narrow-to-region . args)
  "Restrict editing in this buffer to the current region.
The rest of the text becomes temporarily invisible and unchangeable.
Called from Lisp with START and END, restrict to that range instead.
ARGS is optionally the start and the end."
  (when (or (pair? args) (simple--disabled-ok 'narrow-to-region))
    (if (and (pair? args) (pair? (cdr args)))
        (simple--narrow-to-region (car args) (cadr args))
        (let ((from (region-beginning))
              (to (region-end)))
          (simple--narrow-to-region from to)))))

(define simple--erase-buffer erase-buffer)

(define-command (erase-buffer . args)
  "Delete the entire contents of the current buffer.
Any narrowing restriction is removed.  It asks first when invoked from a key or M-x.
ARGS is ignored."
  ;; other commands call it too: ask only when it is the command that was invoked
  (when (or (not (eq? this-command 'erase-buffer)) (simple--disabled-ok 'erase-buffer))
    (simple--erase-buffer)))

(define-command (widen . args)
  "Remove restrictions (narrowing) from the current buffer.
This allows the buffer's full text to be seen and edited.
ARGS is ignored."
  (simple--widen))

(define (simple--page-delimiter-p)
  "Return true if point is at a page delimiter: a form feed at the start of a line."
  (and (bolp) (looking-at (regexp-quote simple--page-mark))))

(define-command (narrow-to-page . args)
  "Make text outside current page invisible.
A numeric argument specifies to move forward or backward by that many pages,
thus showing a page other than the one point was originally in.
ARGS is optionally the prefix argument."
  (when (simple--disabled-ok 'narrow-to-page)
    (let ((arg (let ((raw (simple--raw-arg args))) (if raw (prefix-numeric-value raw) 0))))
      (save-excursion
        (widen)
        (cond ((> arg 0) (forward-page arg))
              ((< arg 0)
               (let* ((opoint (point))
                      (adjust (save-excursion
                                (goto-char (line-beginning-position))
                                (if (and (simple--page-delimiter-p) (= (match-end 0) opoint)) 0 1))))
                 (forward-page (- arg adjust)))))
        (set-match-data #f)
        (forward-page 1)
        ;; Stop at the end of the buffer, or at the start of the delimiter line.
        (if (and (match-beginning 0)
                 (save-excursion (goto-char (match-beginning 0)) (simple--page-delimiter-p)))
            (goto-char (match-beginning 0)))
        (let* ((end (point))
               (start (begin
                        (forward-page -1)
                        (if (and (eolp) (not (bobp))) (forward-line 1))
                        (point))))
          (simple--narrow-to-region start end))))))

(define narrow-to-defun-include-comments #f
  "Whether narrow-to-defun includes the comments before a defun.")

(define-command (narrow-to-defun . args)
  "Make text outside current defun invisible.
The current defun is the one that contains point or follows point.
Preceding comments are included if INCLUDE-COMMENTS is true.
Called from the keyboard, use the value of narrow-to-defun-include-comments.
ARGS is optionally the flag to include comments."
  (let ((include-comments (if (null? args) narrow-to-defun-include-comments (car args))))
    (save-excursion
      (widen)
      (let ((opoint (point))
            (start #f)
            (end #f))
        ;; Move one character forward first, since beginning-of-defun on the first
        ;; character of a defun goes to the previous one.
        (let ((here (point)))
          (unless (eolp) (forward-char 1))
          (beginning-of-defun)
          (when (< (point) here)
            (goto-char here)
            (beginning-of-defun)))
        (set! start (point))
        (simple--end-of-defun 1 #t)
        (set! end (point))
        (let loop ()
          (when (looking-at "^\n")
            (forward-line 1)
            (loop)))
        (unless (> (point) opoint)
          ;; beginning-of-defun moved back one defun, so this is the wrong one.
          (goto-char opoint)
          (simple--end-of-defun 1 #t)
          (set! end (point))
          (beginning-of-defun)
          (set! start (point)))
        (when include-comments
          (goto-char start)
          ;; Move back past all preceding comments (and whitespace).
          (when (forward-comment -1)
            (let loop ()
              (when (forward-comment -1) (loop)))
            ;; Move forwards past any page breaks within these comments.
            (let loop ()
              (when (re-search-forward (string-append "^" simple--page-mark) start #t) (loop)))
            ;; Lastly, move past any empty lines.
            (skip-chars-forward "[:space:]\n")
            (goto-char (line-beginning-position))
            (set! start (point))))
        (goto-char end)
        (re-search-backward "^\n" (- (point) 1) #t)
        (narrow-to-region start end)))))

;;; Pages

(define (simple--page-line-counts)
  "Return (TOTAL BEFORE AFTER): the number of lines on the current page, before point and after point."
  (save-excursion
    (let ((opoint (point)))
      (forward-page 1)
      (forward-line 0)
      (unless (looking-at (regexp-quote simple--page-mark)) (goto-char (line-end-position)))
      (let ((end (point)))
        (forward-page -1)
        (list (simple--count-lines (point) end)
              (simple--count-lines (point) opoint)
              (simple--count-lines opoint end))))))

(define-command (count-lines-page . args)
  "Report number of lines on current page, and how many are before or after point.
ARGS is ignored."
  (let* ((counts (simple--page-line-counts))
         (total (car counts)))
    (message (format (if (= total 1) "Page has %d line (%d + %d)" "Page has %d lines (%d + %d)")
                     total (cadr counts) (caddr counts)))))

;;; S-expressions, defuns, paragraphs and sentences

(define (simple--forward-sexp n)
  "Move forward across N sexps, signalling the scan error as is."
  (goto-char (or (scan-sexps (point) n) (if (> n 0) (point-max) (point-min))))
  (if (< n 0) (backward-prefix-chars)))

(define-command (forward-sexp . args)
  "Move forward across one balanced expression (sexp).
With argument N, do it N times; a negative N moves backward.
From the keyboard, report a failure as \"No next sexp\" or \"No previous sexp\".
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (if simple--interactive
        (condition-case e
            (simple--forward-sexp n)
          (scan-error (user-error (if (> n 0) "No next sexp" "No previous sexp"))))
        (simple--forward-sexp n))))

(define-command (backward-sexp . args)
  "Move backward across one balanced expression (sexp).
With argument N, do it N times; a negative N moves forward.
ARGS is optionally the prefix argument."
  (forward-sexp (- (simple--arg args))))

(define-command (forward-list . args)
  "Move forward across one balanced group of parentheses.
With argument N, do it N times; a negative N moves backward.
From the keyboard, report a failure as \"No next group\" or \"No previous group\".
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (define (move)
      (goto-char (or (scan-lists (point) n 0) (if (> n 0) (point-max) (point-min)))))
    (if simple--interactive
        (condition-case e
            (move)
          (scan-error (user-error (if (> n 0) "No next group" "No previous group"))))
        (move))))

(define-command (backward-list . args)
  "Move backward across one balanced group of parentheses.
With argument N, do it N times; a negative N moves forward.
ARGS is optionally the prefix argument."
  (forward-list (- (simple--arg args))))

(define-command (down-list . args)
  "Move forward down one level of parentheses.
With argument N, do this N times; a negative N moves backward but still goes down a level.
From the keyboard, report a failure as \"At bottom level\".
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (when (list-ref (syntax-ppss) 8)
      (user-error "This command doesn’t work in strings or comments"))
    (define (move)
      (let loop ((arg n))
        (let ((inc (if (> arg 0) 1 -1)))
          (when (not (= arg 0))
            (goto-char (or (scan-lists (point) inc -1) (if (> arg 0) (point-max) (point-min))))
            (loop (- arg inc))))))
    (if simple--interactive
        (condition-case e
            (move)
          (scan-error (user-error "At bottom level")))
        (move))))

(define-command (up-list . args)
  "Move forward out of one level of parentheses.
With argument N, do this N times; a negative N moves backward.
Inside a string, move out of the string first.
ARGS is optionally the prefix argument."
  (let loop ((n (simple--arg args)))
    (cond ((> n 0) (goto-char (up-list-position (point) 1)) (loop (- n 1)))
          ((< n 0) (goto-char (up-list-position (point) -1)) (loop (+ n 1))))))

(define-command (backward-up-list . args)
  "Move backward out of one level of parentheses.
With argument N, do this N times; a negative N moves forward.
ARGS is optionally the prefix argument."
  (up-list (- (simple--arg args))))

(define-command (kill-sexp . args)
  "Kill the sexp (balanced expression) following point.
With argument N, kill N sexps; a negative N kills backward.
ARGS is optionally the prefix argument."
  (let ((start (point)))
    (forward-sexp (simple--arg args))
    (simple--kill start (point))))

(define-command (backward-kill-sexp . args)
  "Kill the sexp (balanced expression) preceding point.
With argument N, kill N sexps; a negative N kills forward.
ARGS is optionally the prefix argument."
  (kill-sexp (- (simple--arg args))))

(define (simple--forward-sexp-to-select n none)
  "Return the end of N sexps from point; signal NONE if there is no sexp to select."
  (condition-case e
      (save-excursion (simple--forward-sexp n) (point))
    (scan-error
     (let ((reason (scan-error-reason e)))
       (user-error (if (equal? reason "Containing expression ends prematurely") none reason))))))

(define-command (mark-sexp . args)
  "Set the mark at the end of the next sexp, or extend the region by one sexp.
With argument N, do it for N sexps (backward if N is negative).
ARGS is optionally the argument used instead of the prefix argument and the flag to extend the region."
  (let ((arg (simple--raw-arg args))
        (allow-extend (simple--allow-extend args)))
    (cond ((and allow-extend
                (or (and (equal? last-command this-command) (mark))
                    (region-active-p)))
           (let ((n (if arg
                        (prefix-numeric-value arg)
                        (if (< (mark) (point)) -1 1))))
             (set-mark (save-excursion
                         (goto-char (mark))
                         (simple--forward-sexp-to-select n "No more sexp to select")))))
          (else
           (push-mark (simple--forward-sexp-to-select (prefix-numeric-value arg) "No sexp to select")
                      #f #t)))))

(define (simple--push-mark-for-defun name)
  "Push the mark before a defun motion NAME, unless it repeats NAME or the region is active."
  (if (and (eq? this-command name) (not (eq? last-command name)) (not (region-active-p)))
      (push-mark)))

(define-command (beginning-of-defun . args)
  "Move backward to the beginning of a defun (an open paren in column 0).
With argument N, do it N times.  Push the mark first, unless repeated.
ARGS is optionally the prefix argument."
  (simple--push-mark-for-defun 'beginning-of-defun)
  (let loop ((n (simple--arg args)))
    (when (> n 0)
      (goto-char (beginning-of-defun-position (point)))
      (loop (- n 1)))))

(define (simple--end-of-defun n scan-errors)
  "Move forward N defuns.  If SCAN-ERRORS, an unbalanced defun signals the scan error that Lisp code sees."
  (goto-char (end-of-defun-position (point) n scan-errors)))

(define-command (end-of-defun . args)
  "Move forward to the end of a defun.  With argument N, do it N times.
Push the mark first, unless repeated.
ARGS is optionally the prefix argument."
  (simple--push-mark-for-defun 'end-of-defun)
  (simple--end-of-defun (simple--arg args) #f))

(define-command (mark-defun . args)
  "Put the region around the current defun, including the comments before it.
With argument N, mark N defuns; a negative N marks backward.
If the region is active, extend it to the end of the next defun.
ARGS is optionally the prefix argument."
  (let ((extend (and (use-region-p) (mark)))
        (opoint (point))
        (arg (simple--arg args)))
    (if (not extend) (push-mark opoint))
    (let ((range (mark-defun-range opoint extend arg)))
      (push-mark (cadr range) #t #t)
      (goto-char (car range)))))

(define-command (forward-paragraph . args)
  "Move forward to the end of the paragraph.
With argument N, do it N times; a negative N moves backward to the start of the paragraph.
ARGS is optionally the prefix argument."
  (goto-char (forward-paragraph-position (point) (simple--arg args))))

(define-command (backward-paragraph . args)
  "Move backward to the start of the paragraph.  With argument N, do it N times.
ARGS is optionally the prefix argument."
  (forward-paragraph (- (simple--arg args))))

(define-command (mark-paragraph . args)
  "Put the mark at the end of this paragraph, point at the beginning.
If the region is active, extend it by one more paragraph.
ARGS is optionally the argument used instead of the prefix argument and the flag to extend the region."
  (let ((arg (if (null? args) (prefix-numeric-value (current-prefix-arg)) (or (car args) 1)))
        (allow-extend (simple--allow-extend args)))
    (when (= arg 0) (error "Cannot mark zero paragraphs"))
    (cond ((and allow-extend
                (or (and (equal? last-command this-command) (mark))
                    (region-active-p)))
           (set-mark (save-excursion
                       (goto-char (mark))
                       (forward-paragraph arg)
                       (point))))
          (else
           (forward-paragraph arg)
           (push-mark (point) #t #t)
           (backward-paragraph arg)))))

(define-command (kill-paragraph . args)
  "Kill forward to the end of the paragraph.  With argument N, kill N paragraphs.
ARGS is optionally the prefix argument."
  (let ((start (point)))
    (forward-paragraph (simple--arg args))
    (simple--kill start (point))))

(define-command (backward-kill-paragraph . args)
  "Kill back to the start of the paragraph.  With argument N, kill N paragraphs.
ARGS is optionally the prefix argument."
  (kill-paragraph (- (simple--arg args))))

(define-command (forward-sentence . args)
  "Move forward to next end of sentence.
With argument N, do it N times; a negative N moves backward to the start of the sentence.
ARGS is optionally the prefix argument."
  (goto-char (forward-sentence-position (point) (simple--arg args))))

(define-command (backward-sentence . args)
  "Move backward to the start of the sentence.  With argument N, do it N times.
ARGS is optionally the prefix argument."
  (forward-sentence (- (simple--arg args))))

(define-command (kill-sentence . args)
  "Kill from point to the end of the current sentence.  With argument N, kill N sentences.
ARGS is optionally the prefix argument."
  (let ((start (point)))
    (forward-sentence (simple--arg args))
    (simple--kill start (point))))

(define-command (backward-kill-sentence . args)
  "Kill back from point to the start of the sentence.  With argument N, kill N sentences.
ARGS is optionally the prefix argument."
  (kill-sentence (- (simple--arg args))))

(define-command (mark-end-of-sentence . args)
  "Put the mark at the end of this sentence.  With argument N, N sentences forward.
ARGS is optionally the prefix argument."
  (push-mark (save-excursion (forward-sentence (simple--arg args)) (point)) #f #t))

;;; Running commands

(define (simple--command-names)
  "Return the names of all commands, sorted."
  (filter (lambda (name) (commandp (string->symbol name))) (help-function-names)))

(define command-history '()
  "The commands run with M-x, newest first, each written as an expression such as \"(forward-char)\".")

(define (simple--remember-command name)
  "Put the command NAME on the front of command-history, unless it is already there."
  (let ((entry (format "(%s)" name)))
    (when (or (null? command-history) (not (equal? (car command-history) entry)))
      (set! command-history (cons entry command-history)))))

(define suggest-key-bindings #t
  "Non-nil means show the equivalent key binding when M-x command has one.")

(define (simple--suggest-key-binding name log)
  "Tell the user the key that runs the command NAME, if it has one (not while a keyboard macro runs).
LOG is the message log from before the command: a message of the command stays in front of the hint."
  (when (and suggest-key-bindings (not executing-kbd-macro))
    (let ((keys (where-is-internal (string->symbol name))))
      (when (pair? keys)
        (let ((now (message-log))
              (hint (format (translate-message "You can run the command ‘%s’ with %s") name (car keys))))
          (if (equal? now log)
              (message "%s" hint)
              (message "%s  (%s)" (car (reverse now)) hint)))))))

(define (simple--commands-for-buffer)
  "Return the commands for the current buffer: those bound in its local keys, and those of its major mode."
  (let* ((mode (symbol->string (major-mode-name)))
         (prefix (string-append (substring mode 0 (- (string-length mode) 5)) "-"))
         (local (local-key-commands)))
    (filter (lambda (name) (or (member name local) (string-prefix? prefix name)))
            (simple--command-names))))

(define (simple--run-named-command prompt . names)
  "Read a command name with PROMPT among NAMES (all the commands if omitted), remember it, and run it."
  (let ((name (completing-read prompt (if (pair? names) (car names) (simple--command-names)) #f #t)))
    (when (not (equal? name ""))
      (simple--remember-command name)
      (set! this-command (string->symbol name))
      (let ((log (message-log)))
        (call-interactively (string->symbol name))
        (simple--suggest-key-binding name log)))))

(define-command (execute-extended-command . args)
  "Read a command name in the minibuffer, with completion, and run it.
ARGS is ignored."
  (simple--run-named-command "M-x "))

(define-command (execute-extended-command-for-buffer . args)
  "Read a command name in the minibuffer, with completion, and run it.
Only the commands bound in the local keys of the buffer and those whose name
starts with the name of the major mode are offered.
ARGS is ignored."
  (simple--run-named-command "M-X " (simple--commands-for-buffer)))

(define last-repeatable-command #f
  "The last command run from a key, other than the prefix argument commands (the command loop sets it).")

(define last-prefix-arg #f
  "The raw prefix argument of the last command (the command loop sets it).")

(define repeat-previous-repeated-command #f
  "The command that repeat repeated last.")

(define repeat-too-dangerous '(kill-this-buffer)
  "Commands that repeat refuses to repeat.")

(define repeat-on-final-keystroke #t
  "Non-nil means that the last key of C-x z (z) repeats the command again.")

(define transient-map--keys #f
  "The keys of set-transient-map: a list of (KEY COMMAND), used for the next key only.")

(define (set-transient-map keys)
  "Use KEYS, a list of (KEY COMMAND), for the next key only, before the other key bindings."
  (set! transient-map--keys keys))

;; The answers that a command read in the minibuffer are kept, so that `repeat' gives the same
;; answers to the command again (Emacs repeats the command with the arguments it was called with).
(define repeat--answers '()
  "The answers read in the minibuffer by the last command, oldest first (the command loop clears it for each command).")

(define repeat--replay '()
  "The answers that the readers give back before they ask, while repeat repeats a command.")

(define (repeat--reader reader)
  "Return READER wrapped so that it gives back the next answer to replay, or asks, and keeps the answer."
  (lambda args
    (let ((answer (if (pair? repeat--replay)
                      (let ((first (car repeat--replay)))
                        (set! repeat--replay (cdr repeat--replay))
                        first)
                      (apply reader args))))
      (set! repeat--answers (append repeat--answers (list answer)))
      answer)))

(define read-string (repeat--reader read-string))
(define completing-read (repeat--reader completing-read))
(define read-file-name (repeat--reader read-file-name))

(define-command (repeat . args)
  "Repeat the most recently executed command.
With a prefix argument, give it to that command; otherwise, give it the prefix argument it had before.
Then the last key of this command (z of C-x z) repeats it again.
A command that read its arguments in the minibuffer gets the same answers again.
ARGS is optionally the prefix argument."
  (let ((arg (simple--raw-arg args))
        (key last-command-event))
    (when (eq? last-repeatable-command 'repeat)
      (set! last-repeatable-command repeat-previous-repeated-command))
    (cond ((not last-repeatable-command) (error "There is nothing to repeat"))
          ((member last-repeatable-command repeat-too-dangerous)
           (error "Command %s too dangerous to repeat automatically" last-repeatable-command)))
    (set! this-command last-repeatable-command)
    (set! repeat-previous-repeated-command last-repeatable-command)
    (set! repeat--replay repeat--answers)
    (set! repeat--answers '())
    (if (not arg) (set! arg last-prefix-arg))
    (if arg
        (message "Repeating command %s %s" (if (pair? arg) (format "%S" arg) arg) last-repeatable-command)
        (message "Repeating command %s" last-repeatable-command))
    (set-current-prefix-arg arg)
    (if (eq? last-repeatable-command 'self-insert-command)
        (let ((char (char-before)))
          (let loop ((n (prefix-numeric-value arg)))
            (when (> n 0)
              (insert char)
              (loop (- n 1)))))
        (unwind-protect
            (call-interactively last-repeatable-command)
          (set! repeat--replay '())))
    (if repeat-on-final-keystroke (set-transient-map (list (list key 'repeat))))))

(define-command (repeat-complex-command . args)
  "Edit and re-evaluate the last command run with M-x.
With the argument N, use the Nth previous command (1 is the last).
ARGS is optionally the prefix argument."
  (when (null? command-history)
    (error "There are no previous complex commands to repeat"))
  (let* ((n (simple--arg args))
         (initial (list-ref command-history (min (max (- n 1) 0) (- (length command-history) 1))))
         (expression (read-string "Redo: " initial)))
    (simple--remember-command-expression expression)
    (set! this-command 'repeat-complex-command)
    (eval (read expression))))

(define (simple--remember-command-expression expression)
  "Put EXPRESSION on the front of command-history, unless it is already there."
  (when (or (null? command-history) (not (equal? (car command-history) expression)))
    (set! command-history (cons expression command-history))))

(define (simple--char-syntax code)
  "Return the way Emacs writes the character CODE (0 to 127) after `?'."
  (cond ((= code 127) "\\C-?")
        ((< code 32)
         (string-append "\\C-"
                        (if (member code '(27 28 29)) "\\" "")
                        (char-to-string (+ code (if (and (> code 0) (< code 27)) 96 64)))))
        (else
         (let ((c (char-to-string code)))
           (string-append (if (member c '("\"" "'" "(" ")" ";" "[" "]" "\\" "{" "}")) "\\" "") c)))))

(define (simple--value-string value)
  "Return VALUE as the echo area shows the result of an evaluation: an integer also in octal, hex and as a character."
  (if (and (number? value) (integer? value))
      (let ((sign (if (< value 0) "-" ""))
            (magnitude (abs value)))
        (string-append
         (format "%d (#o%s%o, #x%s%x" value sign magnitude sign magnitude)
         (if (and (>= value 0) (<= value 127))
             (string-append ", ?" (simple--char-syntax value))
             "")
         ")"))
      (format "%S" value)))

(define-command (eval-expression . args)
  "Read an expression in the minibuffer, evaluate it, and show the value.
ARGS is optionally the expression."
  (let ((expression (if (null? args) (read-string "Eval: ") (car args))))
    (let ((value (eval (read expression))))
      (message "%s" (if (and (number? value) (integer? value))
                        (simple--value-string value)
                        value)))))

(define-command (eval-last-sexp . args)
  "Evaluate sexp before point; print value in the echo area.
If EVAL-LAST-SEXP-ARG-INTERNAL (interactively, the prefix argument) is non-nil,
print the value into the current buffer instead.  Return the value.
ARGS is optionally the prefix argument."
  (let* ((end (point))
         (start (save-excursion (simple--forward-sexp -1) (point))))
    (if (>= start end) (user-error "No sexp before point"))
    (let ((value (eval (read (buffer-substring start end)))))
      (if (simple--raw-arg args)
          (insert (format "%S" value))
          (message "%s" (simple--value-string value)))
      value)))

(define-command (eval-print-last-sexp . args)
  "Evaluate sexp before point; print value into current buffer.
ARGS is optionally the prefix argument."
  (insert "\n")
  (eval-last-sexp (or (simple--raw-arg args) #t))
  (insert "\n"))

(define (simple--eval-forms start end printflag)
  "Evaluate the forms between START and END in order; message each value if PRINTFLAG.
Return the value of the last form."
  (save-excursion
    (goto-char start)
    (let loop ((value #f))
      ;; 空白とコメントを飛ばす (読み手と同じく, バッファの構文表に依らない)
      (let skip ()
        (skip-chars-forward " \t\n")
        (when (looking-at ";")
          (end-of-line)
          (skip)))
      (if (>= (point) end)
          value
          (let* ((from (point))
                 (to (begin (simple--forward-sexp 1) (point)))
                 (result (eval (read (buffer-substring from to)))))
            (if printflag (message "%S" result))
            (loop result))))))

(define-command (eval-region . args)
  "Execute the region as Lisp code.
When called from programs, expects two arguments,
giving starting and ending indices in the current buffer
of the text to be executed.
Programs can pass third argument PRINTFLAG which controls output:
 nil means discard it; anything else, show each value in the echo area.
ARGS is optionally the start, the end and the output stream of the results."
  (if (null? args)
      (simple--eval-forms (region-beginning) (region-end) #f)
      (simple--eval-forms (car args) (cadr args) (and (pair? (cddr args)) (caddr args))))
  #f)

(define-command (eval-buffer . args)
  "Execute the accessible portion of current buffer as Lisp code.
When called from a Lisp program (i.e., not interactively), this
function accepts up to two optional arguments: BUFFER, the buffer
to evaluate (nil means use current buffer), and PRINTFLAG,
which controls output (see `eval-region').
ARGS is optionally the buffer name and the output stream of the results."
  (let ((buffer (or (and (pair? args) (car args)) (buffer-name)))
        (printflag (and (pair? args) (pair? (cdr args)) (cadr args))))
    (with-current-buffer buffer
      (simple--eval-forms (point-min) (point-max) printflag)))
  #f)

(define-command (load-file . args)
  "Load the Lisp file named FILE.
ARGS is optionally the file name."
  (load (expand-file-name (if (null? args) (read-file-name "Load file: ") (car args)))))

(define-command (eval-defun . args)
  "Evaluate the top-level form containing point, or after point.
If point isn't in a top-level form, evaluate the first top-level
form after point.  If there is no top-level form after point,
evaluate the first preceding top-level form.
The result of evaluation is displayed in the echo area, and returned.
ARGS is ignored."
  (let* ((beg (save-excursion
                (simple--end-of-defun 1 #f)
                (goto-char (beginning-of-defun-position (point)))
                (point)))
         (end (save-excursion (goto-char beg) (simple--forward-sexp 1) (point)))
         (value (eval (read (buffer-substring beg end)))))
    (message "%s" (simple--value-string value))
    value))

(define-command (check-parens)
  "Check for unbalanced parentheses in the current buffer.
More accurately, check the narrowed part of the buffer for unbalanced
expressions (\"sexps\") in general.  This is done according to the
current syntax table and will find unbalanced brackets or quotes as
appropriate.  If imbalance is found, an error is signaled and point
is left at the first unbalanced character."
  (condition-case data
      (scan-sexps (point-min) (point-max))
    (scan-error (push-mark)
                (goto-char (caddr data))
                (user-error "Unmatched bracket or quote"))))

(define-command (electric-newline-and-maybe-indent . args)
  "Insert a newline without indenting it, as `electric-indent-mode' makes C-j do.
With argument N, insert N newlines.
ARGS is optionally the prefix argument."
  (let loop ((n (simple--arg args)))
    (when (> n 0)
      (insert "\n")
      (loop (- n 1)))))

;; 再帰編集. Emacs は, コマンドループを入れ子に動かす. ここでは, キーを読み, キーの並びが
;; コマンドになるたびに, それを呼ぶ (割り当ての無い文字のキーは, その文字を入れる).

(define recursive-edit--depth 0
  "The number of recursive edits in progress.")

(define recursive-edit--exit #f
  "How the innermost recursive edit ends: #f (not yet), exit or abort.")

(define (recursive-edit--key-name key)
  "Return KEY (a name of `read-key') as the key maps name it."
  (let ((name (assoc key '(("Enter" "RET") (" " "SPC") ("Backspace" "DEL") ("Delete" "<delete>") ("Escape" "ESC")))))
    (if name (cadr name) key)))

(define-command (recursive-edit . args)
  "Invoke the editor command loop recursively.
To get out of the recursive edit, use C-M-c (`exit-recursive-edit'); C-] (`abort-recursive-edit')
gets out and quits the command that called it.
ARGS is ignored."
  (set! recursive-edit--depth (+ recursive-edit--depth 1))
  (set! recursive-edit--exit #f)
  (unwind-protect
      (let loop ((keys '()))
        (let* ((keys (append keys (list (recursive-edit--key-name (read-key "")))))
               (sequence (string-join keys " "))
               (binding (key-binding sequence)))
          (cond ((eq? binding #t) (loop keys))
                (else
                 (condition-case err
                     (cond (binding (command-execute binding))
                           ((equal? sequence "SPC") (insert " "))
                           ((= (string-length sequence) 1) (insert sequence))
                           (else (message "%s is undefined" sequence)))
                   (error (message (error-message-string err))))
                 (cond ((eq? recursive-edit--exit 'exit) #f)
                       ((eq? recursive-edit--exit 'abort) (signal 'quit '()))
                       (else (loop '())))))))
    (set! recursive-edit--exit #f)
    (set! recursive-edit--depth (- recursive-edit--depth 1))))

(define-command (exit-recursive-edit . args)
  "Exit from the innermost recursive edit or minibuffer.
ARGS is ignored."
  (if (= recursive-edit--depth 0)
      (user-error "No recursive edit is in progress")
      (set! recursive-edit--exit 'exit)))

(define-command (abort-recursive-edit . args)
  "Abort the command that requested this recursive edit or minibuffer input.
ARGS is ignored."
  (if (= recursive-edit--depth 0)
      (user-error "No recursive edit is in progress")
      (set! recursive-edit--exit 'abort)))

(provide 'simple)

;;; simple.scm ends here

;;; Parentheses

(define parens-require-spaces #t
  "If true, add whitespace as needed when inserting parentheses.
This affects `insert-parentheses'.")

(define (simple--insert-pair raw open close)
  "Enclose following sexps in OPEN and CLOSE as `insert-parentheses' does for the prefix argument RAW."
  (if (region-active-p)
      (begin
        (save-excursion (goto-char (region-end)) (insert close))
        (goto-char (region-beginning))
        (insert open))
      (let ((arg (if raw (prefix-numeric-value raw) 0)))
        (cond ((> arg 0) (skip-chars-forward " \t"))
              ((< arg 0) (simple--forward-sexp arg) (set! arg (- arg))))
        (when (and parens-require-spaces
                   (not (bobp))
                   (member (char-syntax (char-before)) (list "w" "_" (char-syntax close))))
          (insert " "))
        (insert open)
        (save-excursion
          (unless (= arg 0) (simple--forward-sexp arg))
          (insert close)
          (when (and parens-require-spaces
                     (not (eobp))
                     (member (char-syntax (char-after)) (list "w" "_" (char-syntax open))))
            (insert " "))))))

(define-command (insert-parentheses . args)
  "Enclose following ARG sexps in parentheses.
Leave point after open-paren.
A negative ARG encloses the preceding ARG sexps instead.
No argument is equivalent to zero: just insert `()' and leave point between.
If `parens-require-spaces' is true, this command also inserts a space
before and after, depending on the surrounding characters.
If region is active, insert enclosing characters at region boundaries.

This command assumes point is not in a string or comment.
ARGS is optionally the prefix argument."
  (simple--insert-pair (simple--raw-arg args) "(" ")"))

(define (simple--newline-and-indent)
  "Delete the horizontal space before point, insert a newline, and indent the new line (not the previous one)."
  (plain-newline-and-indent-op indent-tabs-mode))

(define-command (move-past-close-and-reindent . args)
  "Move past next `)', delete indentation before it, then indent after it.
ARGS is ignored."
  ;; Called from Lisp, up-list neither leaves a string first nor says "At top level": it reports the scan error
  (goto-char (scan-lists (point) 1 1))
  (forward-char -1)
  (let loop ()
    (when (save-excursion
            (let ((before-paren (point)))
              (back-to-indentation)
              (and (= (point) before-paren)
                   (begin
                     (forward-line 0)
                     (forward-char -1)
                     (let ((state (syntax-ppss (point))))
                       (and (not (list-ref state 3)) (not (list-ref state 4))))))))
      (delete-indentation)
      (loop)))
  (forward-char 1)
  (simple--newline-and-indent)
  #f)

;;; Shell commands

(define shell-command-buffer-name "*Shell Command Output*"
  "Name of the output buffer for shell commands.")

(define shell-command-buffer-name-async "*Async Shell Command*"
  "Name of the output buffer for asynchronous shell commands.")

(define (simple--max-mini-window-lines)
  "Return the number of lines the echo area may use before a buffer is displayed instead."
  (condition-case e (* 0.25 (+ 1 (window-body-height))) (error 6.25)))

(define (simple--nth args n)
  "Return the Nth element of ARGS (from 0), or #f if there are not that many."
  (cond ((null? args) #f) ((= n 0) (car args)) (else (simple--nth (cdr args) (- n 1)))))

(define (simple--screen-lines text width)
  "Return the number of screen lines TEXT takes in WIDTH columns."
  (apply + (map (lambda (line) (max 1 (quotient (+ (string-width line) (- width 1)) width)))
                (split-string text "\n"))))

(define (simple--display-message-or-buffer name)
  "Show the text of the buffer NAME in the echo area if it is short, otherwise display the buffer."
  (with-current-buffer name
    (let* ((text (buffer-string))
           (trimmed (if (and (> (string-length text) 0)
                             (equal? (substring text (- (string-length text) 1)) "\n"))
                        (substring text 0 (- (string-length text) 1))
                        text))
           (lines (if (equal? text "") 0 (simple--screen-lines trimmed 80))))
      (cond ((= lines 0) #f)
            ;; Not in the echo area if the buffer is already displayed in a window.
            ((and (<= lines (max 1 (simple--max-mini-window-lines)))
                  (not (member name (map window-buffer (window-screen-list)))))
             (goto-char (point-max))
             (if (bolp) (backward-char 1))
             (message trimmed))
            (else
             (goto-char (point-min))
             (display-buffer name))))))

(define simple--shell-directory #f
  "The directory the shell commands run in, or #f for the directory of this editor (`project-shell-command' sets it).")

(define (simple--call-shell-region start end command delete)
  "Run COMMAND with the text from START to END as input, and insert the output at point.
If DELETE is true, delete that text first.  Return the exit code."
  (let* ((from (min start end))
         (to (max start end))
         (result (call-shell-command command (buffer-substring from to) simple--shell-directory)))
    (if delete (delete-region from to))
    (insert (cadr result))
    (car result)))

(define (simple--shell-report exit-status)
  "Report an EXIT-STATUS of a shell command that printed no output."
  (message (if (equal? exit-status 0)
               "(Shell command succeeded with no output)"
               (format "(Shell command failed with code %d and no output)" exit-status))))

(define-command (shell-command-on-region . args)
  "Execute string COMMAND in inferior shell with region as input.
Normally display output (if any) in temp buffer `*Shell Command Output*';
Prefix arg means replace the region with it.  Return the exit code of COMMAND.

Called from Lisp with START, END, COMMAND, OUTPUT-BUFFER and REPLACE (and the unused
ERROR-BUFFER and DISPLAY-ERROR-BUFFER).  If OUTPUT-BUFFER is a buffer name, erase that buffer and
insert the output there; if it is another non-nil value, replace the region with the output.
If REPLACE is non-nil, delete the region and insert the output in its place.
ARGS is optionally the start, the end, the command, the output buffer, the flag to replace the region and the error buffer."
  (let* ((interactive (null? args))
         (_ (if (and interactive (not (mark)))
                (user-error "The mark is not set now, so there is no region")))
         (command (if interactive (read-string "Shell command on region: ") (simple--nth args 2)))
         (start (if interactive (region-beginning) (car args)))
         (end (if interactive (region-end) (cadr args)))
         (output-buffer (if interactive (current-prefix-arg) (simple--nth args 3)))
         (replace (if interactive (current-prefix-arg) (simple--nth args 4)))
         (exit-status #f))
    (if (or replace (and output-buffer (not (string? output-buffer))))
        ;; Replace the region with the output of the command.
        (let ((swap (and replace (< start end))))
          (goto-char start)
          (if (and replace (not (eq? replace 'no-mark)))
              (push-mark (point) #t))
          (set! exit-status (simple--call-shell-region start end command replace))
          (if (and replace swap (not (eq? replace 'no-mark)))
              (exchange-point-and-mark)))
        ;; Put the output in a buffer, replacing its entire contents.
        (let ((name (or output-buffer shell-command-buffer-name)))
          (get-buffer-create name)
          (if (equal? name (buffer-name))
              ;; The input is the output buffer: keep only the region, and replace it.
              (begin
                (delete-region (max start end) (point-max))
                (delete-region (point-min) (min start end))
                (set! exit-status (simple--call-shell-region (point-min) (point-max) command #t)))
              (let ((input (buffer-substring (min start end) (max start end))))
                (with-current-buffer name
                  (set-buffer-read-only #f)
                  (erase-buffer)
                  (let ((result (call-shell-command command input simple--shell-directory)))
                    (insert (cadr result))
                    (set! exit-status (car result))))))
          (if (> (with-current-buffer name (buffer-size)) 0)
              (simple--display-message-or-buffer name)
              (simple--shell-report exit-status))))
    exit-status))

(define-command (shell-command . args)
  "Execute string COMMAND in inferior shell; display output, if any.
With prefix argument, insert the COMMAND's output at point.
If COMMAND ends in `&', execute it asynchronously (this editor runs it to the end first, and
shows its output in `*Async Shell Command*').
The output appears in the buffer `*Shell Command Output*'.  If the output is short enough to
display in the echo area, it is shown there.

The optional second argument OUTPUT-BUFFER, if non-nil, says to put the output in some other
buffer.  If OUTPUT-BUFFER is a buffer name, erase that buffer and insert the output there.  If it
is not a buffer name and not nil (which happens interactively when the prefix argument is
given), insert the output in the current buffer after point leaving mark after it.
ARGS is optionally the command, the output buffer and the error buffer."
  (let* ((interactive (null? args))
         (command (if interactive (read-string "Shell command: ") (car args)))
         (output-buffer (if interactive (current-prefix-arg) (simple--nth args 1))))
    (cond ((pair? (regexp-match-positions "[ \t]*&[ \t]*$" command))
           (let* ((start (car (car (regexp-match-positions "[ \t]*&[ \t]*$" command))))
                  (command (substring command 0 start))
                  (name (if (string? output-buffer) output-buffer shell-command-buffer-name-async))
                  (result (call-shell-command command #f simple--shell-directory)))
             (get-buffer-create name)
             (with-current-buffer name
               (set-buffer-read-only #f)
               (erase-buffer)
               (insert (cadr result)))
             (display-buffer name)
             (message "%s: %s." command
                      (if (equal? (car result) 0)
                          "finished"
                          (format "exited abnormally with code %d" (car result))))
             #f))
          ((and output-buffer (or (not (string? output-buffer)) (equal? output-buffer (buffer-name))))
           ;; Synchronous command with output in the current buffer.
           (barf-if-buffer-read-only)
           (push-mark (point) #t)
           (let ((result (call-shell-command command #f simple--shell-directory)))
             (insert (cadr result)))
           ;; Like `exchange-point-and-mark', but without activating the mark.
           (let ((end (point)))
             (goto-char (mark))
             (set-mark end)
             (deactivate-mark))
           #f)
          (else
           (shell-command-on-region (point) (point) command output-buffer #f)
           #f))))

(define-command (async-shell-command . args)
  "Execute string COMMAND asynchronously in background.
Like `shell-command', but adds `&' at the end of COMMAND to execute it asynchronously.
The output appears in the buffer `*Async Shell Command*'.
In this editor the command is run to the end before the next command is read.
ARGS is optionally the command and the output buffer."
  (let ((command (if (null? args) (read-string "Async shell command: ") (car args))))
    (shell-command (string-append command " &")
                   (if (and (pair? args) (pair? (cdr args))) (cadr args) shell-command-buffer-name-async))))

;;; Buffers

(define simple--rename-buffer-op rename-buffer)

(define (simple--rename-buffer newname unique)
  "Rename the current buffer to NEWNAME (UNIQUE as `rename-buffer'), with the state kept by its name."
  (let* ((old (buffer-name))
         (new (simple--rename-buffer-op newname unique)))
    ;; 読み込んでいないことがある (`uniquify' と同じ)
    (when (fboundp 'eshell--renamed)
      (eshell--renamed old new))
    (when (fboundp 'agent-shell--renamed)
      (agent-shell--renamed old new))
    new))

(define-command (rename-buffer . args)
  "Change current buffer's name to NEWNAME (a string).
If second arg UNIQUE is nil or omitted, it is an error if a buffer named NEWNAME already exists.
If UNIQUE is non-nil, come up with a new name using `generate-new-buffer-name'.
Interactively, you can set UNIQUE with a prefix argument.
Return the name actually given to the buffer.
ARGS is optionally the new name and the flag to make the name unique."
  (let* ((newname (if (null? args) (read-string "Rename buffer (to new name): ") (car args)))
         (unique (if (null? args) (and (current-prefix-arg) #t) (and (pair? (cdr args)) (cadr args))))
         (old (buffer-name)))
    (simple--rename-buffer newname unique)
    (when (emacs-lock--locked-p old)
      (emacs-lock--set old #f)
      (emacs-lock--set (buffer-name) #t))
    (if (fboundp 'uniquify--rename-buffer-advice)
        (uniquify--rename-buffer-advice old newname unique))
    (buffer-name)))

(define (simple--clone-name name)
  "Return NAME without a trailing <N>."
  (let ((match (regexp-match-positions "<[0-9]+>$" name)))
    (if (pair? match) (substring name 0 (car (car match))) name)))

(define (simple--clone-buffer newname)
  "Create a twin copy of the current buffer named after NEWNAME, and return its name."
  (if (buffer-file-name) (error "Cannot clone a file-visiting buffer"))
  (let* ((newname (simple--clone-name (or newname (buffer-name))))
         (text (save-restriction (widen) (buffer-string)))
         (begv (point-min))
         (zv (point-max))
         (pt (point))
         (mk (and (region-active-p) (mark)))
         (modified (buffer-modified-p))
         (new (generate-new-buffer newname)))
    (with-current-buffer new
      (insert text)
      (narrow-to-region begv zv)
      (goto-char pt)
      (if mk (set-mark mk))
      (set-buffer-modified-p modified)
      ;; Inserting the text of the twin must not ask to deactivate the mark.
      (set-deactivate-mark #f))
    new))

(define-command (clone-buffer . args)
  "Create and return a twin copy of the current buffer.
Unlike an indirect buffer, the new buffer can be edited independently of the old one.
NEWNAME is the name of the new buffer.  It may be modified by adding or incrementing <N> at the
end as necessary to create a unique buffer name.  If nil, it defaults to the name of the current
buffer, with the proper suffix.  If DISPLAY-FLAG is non-nil, the new buffer is shown in another
window.  Trying to clone a file-visiting buffer results in an error.
Interactively, DISPLAY-FLAG is t and NEWNAME is the name of the current buffer with appropriate
suffix.  However, if a prefix argument is given, then the command prompts for NEWNAME.
ARGS is optionally the new name and the flag to display the buffer."
  (let* ((interactive (null? args))
         (_ (if (and interactive (buffer-file-name)) (error "Cannot clone a file-visiting buffer")))
         (newname (if interactive
                      (and (current-prefix-arg) (read-string "Name of new cloned buffer: " (buffer-name)))
                      (car args)))
         (display (if interactive #t (and (pair? (cdr args)) (cadr args))))
         (new (simple--clone-buffer newname)))
    (if display (display-buffer new))
    new))

(define-command (clone-indirect-buffer-other-window . args)
  "Like `clone-buffer' but display in another window and select it.
This editor has no indirect buffers: the new buffer is a twin copy whose text is not shared.
ARGS is optionally the new name and the flag to display the buffer."
  (let* ((interactive (null? args))
         (newname (if interactive
                      (and (current-prefix-arg) (read-string "Name of indirect buffer: " (buffer-name)))
                      (car args)))
         (new (simple--clone-buffer newname)))
    (display-buffer new)
    (other-window 1)
    new))

(define (simple--mode-arg args)
  "Return what a minor mode command does for ARGS: 1 to enable, 0 to disable, or toggle."
  (cond ((null? args) (let ((arg (current-prefix-arg)))
                        (cond ((not arg) 'toggle)
                              ((eq? arg '-) 0)
                              (else (if (> (prefix-numeric-value arg) 0) 1 0)))))
        ((or (not (car args)) (eq? (car args) 'toggle))
         (if (eq? (car args) 'toggle) 'toggle 1))
        ((and (number? (car args)) (<= (car args) 0)) 0)
        (else 1)))

(define-command (read-only-mode . args)
  "Change whether the current buffer is read-only.
With no argument (or `toggle'), toggle it.  With a positive argument, make the buffer read-only;
with zero or a negative argument, make it writable.
ARGS is optionally the argument that turns the mode on or off."
  (let* ((interactive (null? args))
         (mode (simple--mode-arg args))
         (on (if (eq? mode 'toggle) (not (buffer-read-only)) (= mode 1))))
    (set-buffer-read-only on)
    (if interactive
        (message (if on "Read-Only mode enabled in current buffer" "Read-Only mode disabled in current buffer")))
    on))

(define-command (delete-selection-mode . args)
  "Toggle Delete Selection mode.
With no argument (or `toggle'), toggle it.  With a positive argument, turn it on; with zero or
a negative argument, turn it off.
When on, typing text, RET, DEL, C-d or C-y replaces the active region instead of leaving it.
ARGS is optionally the argument that turns the mode on or off."
  (let* ((interactive (null? args))
         (mode (simple--mode-arg args))
         (on (if (eq? mode 'toggle) (not delete-selection--on) (= mode 1))))
    (set! delete-selection--on on)
    (if on
        (add-hook 'pre-self-insert-hook 'delete-selection--before-insert)
        (remove-hook 'pre-self-insert-hook 'delete-selection--before-insert))
    (if interactive
        (message (if on "Delete Selection mode enabled" "Delete Selection mode disabled")))
    on))

;;; Builtins of Emacs (C) and small helpers

(define-command (beginning-of-line . args)
  "Move point to beginning of current line.
With argument N not nil or 1, move forward N - 1 lines first.
If point reaches the beginning or end of buffer, it stops there.
ARGS is optionally the prefix argument."
  (forward-line (- (simple--arg args) 1))
  (goto-char (line-beginning-position))
  #f)

(define-command (end-of-line . args)
  "Move point to end of current line.
With argument N not nil or 1, move forward N - 1 lines first.
If point reaches the beginning or end of buffer, it stops there.
ARGS is optionally the prefix argument."
  (forward-line (- (simple--arg args) 1))
  (goto-char (line-end-position))
  #f)

(define (count-lines start end . rest)
  "Return number of lines between START and END.
This is usually the number of newlines between them, but can be one more if START is not equal
to END and the greater of them is not at the start of a line.
REST is optionally the flag to ignore hidden lines, which is not used."
  (save-excursion
    (save-restriction
      (narrow-to-region start end)
      (goto-char (point-min))
      (- (buffer-size) (forward-line (buffer-size))))))

(define-command (copy-region-as-kill . args)
  "Save the region as if killed, but don't kill it.
Called from Lisp with START and END, it saves the text between them.
ARGS is optionally the start and the end."
  (let ((start (if (null? args) (region-beginning) (car args)))
        (end (if (null? args) (region-end) (cadr args))))
    (let ((text (buffer-substring (min start end) (max start end))))
      ;; 前のコマンドが kill なら, その kill につなぐ
      (if (equal? last-command 'kill-region)
          (kill-append text (< end start))
          (kill-new text)))
    #f))

(define (read-char-by-name prompt)
  "Read a character in the minibuffer with PROMPT, and return its code.
The input is a hex number like 3042, a number with a radix like #x3042, #o30102 or #10r12354,
or a Unicode character name like \"greek small letter alpha\" (any case), with completion."
  (let ((input (string-trim (completing-read prompt (unicode-character-names) #f #f))))
    (cond ((string-match "\\`[0-9a-fA-F]+\\'" input) (simple--valid-char (string->number input 16)))
          ((string-match "\\`#\\([xX]\\|[oO]\\|[bB]\\|\\([0-9]+\\)r\\)\\([0-9a-zA-Z]+\\)\\'" input)
           (let* ((kind (string-downcase (match-string 1 input)))
                  (radix (cond ((equal? kind "x") 16)
                               ((equal? kind "o") 8)
                               ((equal? kind "b") 2)
                               (else (string->number (match-string 2 input))))))
             (simple--valid-char (string->number (match-string 3 input) radix))))
          ((char-from-name input #t) (char-from-name input #t))
          (else (error "Invalid character")))))

(define (simple--valid-char n)
  "Return N if it is a character code (up to #x10FFFF, not a surrogate), or signal an error."
  (if (and n (integer? n) (>= n 0) (<= n 1114111) (not (and (>= n 55296) (<= n 57343))))
      n
      (error "Invalid character")))

(define-command (insert-char . args)
  "Insert COUNT copies of CHARACTER (a character code or a string of one character).
COUNT defaults to 1.  Interactively, read the character in the minibuffer (see read-char-by-name);
COUNT is the prefix argument.
ARGS is optionally the character and the repeat count."
  (let* ((char (if (null? args) (read-char-by-name "Insert character (Unicode name or hex): ") (car args)))
         (count (cond ((and (pair? args) (pair? (cdr args))) (cadr args))
                      ((null? args) (prefix-numeric-value (current-prefix-arg)))
                      (else 1)))
         (text (if (number? char) (char-to-string char) char)))
    (let loop ((i 0))
      (when (< i count)
        (insert text)
        (loop (+ i 1))))
    #f))

(define (indent-to column . rest)
  "Indent from point with tabs and spaces until COLUMN is reached.
Optional second argument MINIMUM says always do at least MINIMUM spaces even if that goes past COLUMN.
Return the column where point ends up.
REST is optionally the minimum number of spaces."
  (let ((target (max column (+ (current-column) (if (pair? rest) (car rest) 0)))))
    (simple--indent-to target)
    target))

;;; Align (Emacs's align.el: `align' and `align-regexp')

(define align--declaration
  "^\\([ \t]*[A-Za-z_][A-Za-z0-9_]*\\)\\([ \t]+\\)\\(\\**[A-Za-z_][A-Za-z0-9_]*[ \t]*[=;[]\\)"
  "A line with a C declaration: the type, the space and the name.")

(define align--assignment
  "^\\(.*?[^ \t=<>!+*/%&|^-]\\)[ \t]*\\([+*/%&|^-]?=\\)[ \t]*\\([^=\n].*\\)?$"
  "A line with an assignment: the left side, the operator and the right side.")

(define (align--lines regexp)
  "Return a list of (START SIZE PARTS) for the lines matching REGEXP in the accessible buffer."
  (save-excursion
    (goto-char (point-min))
    (let loop ((found '()))
      (let* ((start (point))
             (entry (if (looking-at regexp)
                        (list start (list (match-string 1) (match-string 2) (match-string 3)))
                        #f))
             (next (if entry (cons entry found) found)))
        (if (and (zero? (forward-line 1)) (not (eobp)))
            (loop next)
            next)))))

(define (align--apply entries text)
  "Replace each line of ENTRIES, the last one first, with what TEXT returns for its parts."
  (save-excursion
    (for-each (lambda (entry)
                (goto-char (car entry))
                (let ((new (text (cadr entry))))
                  (delete-region (point) (line-end-position))
                  (insert new)))
              entries)))

(define (align--section)
  "Align the declarations and then the assignments of the accessible buffer."
  (let ((entries (align--lines align--declaration)))
    (when (pair? entries)
      ;; 名前 (`*` の後) の桁をそろえる
      (let* ((stars (lambda (name)
                      (let loop ((i 0))
                        (if (equal? (substring name i (+ i 1)) "*") (loop (+ i 1)) i))))
             (column (apply max (map (lambda (entry)
                                       (+ (string-length (car (cadr entry))) 1 (stars (caddr (cadr entry)))))
                                     entries))))
        (align--apply entries
                      (lambda (parts)
                        (let ((type (car parts)) (name (caddr parts)))
                          (string-append
                           type
                           (simple--spaces (- column (string-length type) (stars name)))
                           name
                           (align--rest))))))))
  (let ((entries (align--lines align--assignment)))
    (when (pair? entries)
      (let ((column (+ (apply max (map (lambda (entry) (string-length (car (cadr entry)))) entries))
                       (apply max (map (lambda (entry) (string-length (cadr (cadr entry)))) entries)))))
        (align--apply entries
                      (lambda (parts)
                        (let ((left (car parts)) (op (cadr parts)) (right (or (caddr parts) "")))
                          (string-append
                           left
                           (simple--spaces (+ 1 (- column (string-length left) (string-length op))))
                           op " " right))))))))

(define (align--rest)
  "Return the text of the line after the declaration that point starts."
  (save-excursion
    (re-search-forward align--declaration (line-end-position) #t)
    (buffer-substring (point) (line-end-position))))

(define-command (align . args)
  "Align the declarations and the assignments of the region, as in a C program.
Sections separated by blank lines are aligned separately.
ARGS is optionally the start and the end."
  (let ((beg (if (pair? args) (car args) (region-beginning)))
        (end (if (pair? args) (cadr args) (region-end))))
    (save-excursion
      (save-restriction
        (narrow-to-region (min beg end) (max beg end))
        (goto-char (point-min))
        (let loop ()
          (let ((start (point)))
            (let ((stop (if (re-search-forward "^[ \t]*$" #f #t)
                            (line-beginning-position)
                            (point-max))))
              (let ((rest (copy-marker (min (point-max) (+ (line-end-position) 1)))))
                (when (> stop start)
                  (save-restriction
                    (narrow-to-region start stop)
                    (align--section)))
                (goto-char (marker-position rest))
                (marker-release rest)
                (unless (eobp) (loop))))))))
    #f))

(define align-default-spacing 1
  "An integer that represents the default amount of padding to use.")

(define align-to-tab-stop #t
  "If non-nil, alignment is made to the next tab stop.")

(define (simple--align-find k regexp group)
  ;; Return (START . END) for the Kth match of REGEXP on the current line, or #f.
  ;; END is the end of the GROUP, START is END without the white space before it.
  (let ((bol (line-beginning-position)) (eol (line-end-position)))
    (goto-char bol)
    (let loop ((n 1))
      (if (re-search-forward regexp eol #t)
          (if (< n k)
              (begin (if (= (match-beginning 0) (match-end 0)) (forward-char 1)) (loop (+ n 1)))
              (let ((end (match-end group)))
                (unless end (error "No match for subexpression %s" group))
                (goto-char end)
                (skip-chars-backward " \t" bol)
                (list (point) end)))
          #f))))

(define (simple--align-next-tab-stop column)
  (* (+ (quotient column 8) 1) 8))

(define-command (align-regexp . args)
  "Align the current region using an ad-hoc rule read from the minibuffer.
BEG and END mark the limits of the region.  REGEXP is the regular expression to align on,
with a parenthesized subexpression GROUP (default 1) that holds the white space to change.
SPACING is the amount of padding (default `align-default-spacing'); REPEAT non-nil means
align every match in a line, not only the first.
Interactively, the regexp is the one read after `\\(\\s-*\\)', and a prefix argument asks for the
whole regexp, GROUP, SPACING and REPEAT.
ARGS is optionally the start, the end and the rest of the arguments."
  (let* ((beg (if (pair? args) (car args) (region-beginning)))
         (end (if (and (pair? args) (pair? (cdr args))) (cadr args) (region-end)))
         (rest (if (and (pair? args) (pair? (cdr args))) (cddr args) '()))
         (opt (lambda (i) (and (> (length rest) i) (list-ref rest i))))
         (prefix (and (null? args) (current-prefix-arg)))
         (regexp (or (opt 0)
                     (if prefix
                         (read-string "Complex align using regexp: " "\\(\\s-*\\)")
                         (string-append "\\(\\s-*\\)" (read-string "Align regexp: ")))))
         (group (cond ((opt 1) (opt 1))
                      (prefix (string->number (read-string "Parenthesis group to modify (justify if negative): " "1")))
                      (else 1)))
         (spacing (cond ((opt 2) (opt 2))
                        (prefix (string->number (read-string "Amount of spacing (or column if negative): " (number->string align-default-spacing))))
                        (else align-default-spacing)))
         (repeat (cond ((> (length rest) 3) (opt 3))
                       (prefix (y-or-n-p "Repeat throughout line? "))
                       (else #f))))
    (save-excursion
      (save-restriction
        (narrow-to-region (min beg end) (max beg end))
        (let pass ((k 1))
          (goto-char (point-min))
          (let* ((infos (let collect ((acc '()))
                          (if (eobp)
                              (reverse acc)
                              (let ((found (simple--align-find k regexp group)))
                                (forward-line 1)
                                (collect (cons found acc))))))
                 (found (filter (lambda (info) info) infos)))
            (goto-char (point-min))
            (when (pair? found)
              (let* ((columns (map (lambda (info) (goto-char (car info)) (current-column)) found))
                     (base (apply max columns))
                     (tcol (if (and align-to-tab-stop (> spacing 0))
                               (let stops ((c base) (i spacing))
                                 (if (> i 0) (stops (simple--align-next-tab-stop c) (- i 1)) c))
                               (+ base spacing))))
                (let apply-line ((rest (reverse (let number ((infos infos) (i 0) (acc '()))
                                                  (cond ((null? infos) (reverse acc))
                                                        ((car infos) (number (cdr infos) (+ i 1) (cons (car infos) acc)))
                                                        (else (number (cdr infos) (+ i 1) acc)))))))
                  (when (pair? rest)
                    (let ((info (car rest)))
                      (goto-char (cadr info))
                      (unless (= (current-column) tcol)
                        (delete-region (car info) (cadr info))
                        (goto-char (car info))
                        (indent-to tcol))
                      (apply-line (cdr rest)))))
                (when repeat (pass (+ k 1)))))))))
    #f))

;;; Tabs (Emacs's tabify.el)

(define tabify-regexp " [ \t]+"
  "Regexp matching whitespace that tabify should consider.
Usually this is \" [ \\t]+\" to match a space followed by whitespace.
\"^\\t* [ \\t]+\" is also useful, for tabifying only initial whitespace.")

(define (simple--with-indent-tabs-mode value thunk)
  "Call THUNK with indent-tabs-mode set to VALUE."
  (let ((saved indent-tabs-mode))
    (set! indent-tabs-mode value)
    (unwind-protect (thunk) (set! indent-tabs-mode saved))))

(define (simple--region-or-buffer args)
  "Return (START END): the first two of ARGS, the whole buffer with a prefix argument, or the region."
  (cond ((and (pair? args) (pair? (cdr args))) (list (car args) (cadr args)))
        ((current-prefix-arg) (list (point-min) (point-max)))
        (else (list (region-beginning) (region-end)))))

(define-command (untabify . args)
  "Convert all tabs in the region (START and END) to spaces, preserving columns.
Interactively with a prefix argument, convert the whole buffer.
ARGS is optionally the start, the end and the argument used instead of the prefix argument."
  (let* ((range (simple--region-or-buffer args))
         (column (current-column)))
    (save-excursion
      (save-restriction
        (narrow-to-region (point-min) (cadr range))
        (goto-char (car range))
        (let loop ()
          (when (search-forward "\t" #f #t)
            (forward-char -1)
            (let ((tab-beg (point)))
              (skip-chars-forward "\t")
              (let ((goal (current-column)))
                (delete-region tab-beg (point))
                (simple--with-indent-tabs-mode #f (lambda () (indent-to goal)))))
            (loop)))))
    (move-to-column column)))

(define-command (tabify . args)
  "Convert multiple spaces in the region (START and END) to tabs when possible.
A group of spaces is partly replaced by tabs when this keeps the column they end at.
Interactively with a prefix argument, convert the whole buffer.  Tabs are 8 columns wide.
ARGS is optionally the start, the end and the argument used instead of the prefix argument."
  (let ((range (simple--region-or-buffer args)))
    (save-excursion
      (save-restriction
        (goto-char (car range))
        (forward-line 0)
        (narrow-to-region (point) (cadr range))
        (goto-char (car range))
        (simple--with-indent-tabs-mode
         #t
         (lambda ()
           (let loop ()
             (when (re-search-forward tabify-regexp #f #t)
               (let ((end-col (current-column))
                     (beg-col (save-excursion
                                (goto-char (match-beginning 0))
                                (skip-chars-forward "\t")
                                (current-column))))
                 (when (not (= (quotient end-col 8) (quotient beg-col 8)))
                   (delete-region (match-beginning 0) (point))
                   (indent-to end-col)))
               (loop)))))))))

(define backward-delete-char-untabify-method 'untabify
  "The method for untabifying when deleting backward: one of these values.
untabify (turn a tab into spaces, then delete one space), hungry (delete all spaces and tabs), all (also newlines), or #f (delete one character).")

(define-command (backward-delete-char-untabify . args)
  "Delete N characters backward, changing tabs into spaces (see backward-delete-char-untabify-method).
Kill them (save in the kill ring) if KILLP (the second argument) is true; interactively, if there is a prefix argument.
ARGS is optionally the repeat count and the flag to save the text in the kill ring."
  (let ((n (simple--arg args))
        (killp (if (and (pair? args) (pair? (cdr args))) (cadr args) (and (null? args) (current-prefix-arg)))))
    (when (eq? backward-delete-char-untabify-method 'untabify)
      (save-excursion
        (let loop ((count n))
          (when (and (> count 0) (not (bobp)))
            (when (equal? (char-before) "\t")
              (let ((col (current-column)))
                (forward-char -1)
                (insert (simple--spaces (- col (current-column))))
                (delete-char 1)))
            (forward-char -1)
            (loop (- count 1))))))
    (let* ((skip (cond ((eq? backward-delete-char-untabify-method 'hungry) " \t")
                       ((eq? backward-delete-char-untabify-method 'all) " \t\n\r")
                       (else #f)))
           (count (if skip
                      (let ((wh (- (point) (save-excursion (skip-chars-backward skip) (point)))))
                        (+ n (if (= wh 0) 0 (- wh 1))))
                      n)))
      (if killp
          (kill-region (- (point) count) (point))
          (delete-char (- count))))))

(define (current-indentation)
  "Return the indentation of the current line.
This is the horizontal position of the character following any initial whitespace."
  (save-excursion
    (back-to-indentation)
    (current-column)))

(define (indent-line-to column)
  "Indent current line to COLUMN.
This function removes or adds spaces and tabs at beginning of line only if necessary."
  (back-to-indentation)
  (let ((current (current-column)))
    (cond ((< current column)
           (when (>= (- column (* (quotient current 8) 8)) 8)
             (delete-region (point) (begin (skip-chars-backward " ") (point))))
           (indent-to column))
          ((> current column)
           (delete-region (begin (move-to-column column #t) (point))
                          (begin (back-to-indentation) (point)))))
    #f))

(define (looking-back regexp . rest)
  "Return true if text before point matches regular expression REGEXP.
Optional second argument LIMIT bounds the search; the match may not start before it.
REST is optionally the position to search back to."
  (let ((end (point))
        (start (max (if (pair? rest) (car rest) (point-min)) (point-min))))
    (save-excursion
      (save-restriction
        (narrow-to-region start end)
        (goto-char start)
        (and (re-search-forward (string-append "\\(?:" regexp "\\)\\'") end #t) #t)))))

(define (copy-marker position . rest)
  "Return a new marker pointing at the same place as POSITION (a buffer position).
REST is optionally the position and the insertion type of the marker."
  (save-excursion
    (goto-char position)
    (point-marker)))

(define (set-marker marker position . rest)
  "Position MARKER before character number POSITION in the current buffer.
Return MARKER.
REST is optionally the buffer of the marker."
  (marker-set marker position)
  marker)

(define (buffer-enable-undo . rest)
  "Start keeping undo information for the buffer.  Every buffer keeps it here, so this does nothing.
REST is ignored."
  #f)

(define-command (delete-trailing-whitespace . args)
  "Delete trailing whitespace between START and END.
If called interactively, START and END are the start/end of the region if the mark is active,
or of the buffer's accessible portion if the mark is inactive.
When END is not given, also delete trailing empty lines at the end of the buffer.
ARGS is optionally the start and the end."
  (let* ((region (and (null? args) (use-region-p)))
         (start (cond ((pair? args) (car args)) (region (region-beginning)) (else #f)))
         (end (cond ((and (pair? args) (pair? (cdr args))) (cadr args)) (region (region-end)) (else #f)))
         (tail (and end (- (point-max) end))))
    (save-excursion
      (goto-char (or start (point-min)))
      (let loop ()
        (when (re-search-forward "[ \t]+$" (and tail (- (point-max) tail)) #t)
          (replace-match "")
          (loop)))
      (unless end
        (goto-char (point-max))
        (when (and (> (point) (point-min)) (equal? (buffer-substring (- (point) 1) (point)) "\n"))
          (skip-chars-backward "\n")
          (when (< (point) (- (point-max) 1))
            (delete-region (+ (point) 1) (point-max))))))
    #f))

(define (replace-regexp-in-string regexp rep string . rest)
  "Replace all matches for REGEXP with REP in STRING.
REP is a string (which may use \\& and \\N), or a function called with the matched text.
Return a new string containing the replacements.
REST is optionally FIXEDCASE, LITERAL, SUBEXP and START."
  (let ((work (generate-new-buffer " *replace*")))
    (unwind-protect
        (with-current-buffer work
          (insert string)
          (goto-char (point-min))
          (let loop ()
            (when (and (<= (point) (point-max)) (re-search-forward regexp #f #t))
              (let ((empty (= (match-beginning 0) (match-end 0))))
                (if (procedure? rep)
                    (replace-match (rep (match-string 0)) #t #t)
                    (replace-match rep
                                   (and (pair? rest) (car rest))
                                   (and (pair? rest) (pair? (cdr rest)) (cadr rest))))
                (if (and empty (not (eobp))) (forward-char 1))
                (unless (and empty (eobp)) (loop)))))
          (buffer-string))
      (kill-buffer work))))

(define (search-forward-regexp . args)
  "Search forward from point for a regular expression.  Same as `re-search-forward'.
ARGS is optionally the rest of the arguments."
  (apply re-search-forward args))

(define (search-backward-regexp . args)
  "Search backward from point for a regular expression.  Same as `re-search-backward'.
ARGS is optionally the rest of the arguments."
  (apply re-search-backward args))

(define (word-search-regexp string . lax)
  "Return a regexp which matches the words of STRING, whatever the punctuation between them.
Unless LAX is non-nil, the regexp also needs word boundaries at its ends."
  (let ((words (split-string (replace-regexp-in-string "[^[:alnum:]]" " " string))))
    (if (null? words)
        ""
        (string-append
         (if (null? lax) "\\b" "")
         (apply string-append
                (cons (regexp-quote (car words))
                      (map (lambda (w) (string-append "\\W+" (regexp-quote w))) (cdr words))))
         (if (null? lax) "\\b" "")))))

(define (word-search-forward string . args)
  "Search forward for STRING as a sequence of words, whatever the punctuation between them.
The other arguments are those of `search-forward'.
ARGS is optionally the rest of the arguments."
  (apply re-search-forward (word-search-regexp string) args))

(define (word-search-backward string . args)
  "Search backward for STRING as a sequence of words, whatever the punctuation between them.
The other arguments are those of `search-backward'.
ARGS is optionally the rest of the arguments."
  (apply re-search-backward (word-search-regexp string) args))

(define (line-number-at-pos . args)
  "Return the line number of POSITION (default: the point).
Count from the start of the accessible part of the buffer.  If the second argument ABSOLUTE is non-nil, count from the
start of the whole buffer.
ARGS is optionally the position."
  (let ((pos (if (and (pair? args) (car args)) (car args) (point)))
        (absolute (and (pair? args) (pair? (cdr args)) (cadr args))))
    (save-excursion
      (save-restriction
        (if absolute (widen))
        (goto-char pos)
        (+ 1 (count-lines (point-min) (line-beginning-position)))))))

(define (kbd--key-p word)
  "Return true if WORD is one key name such as C-x, M-x, RET or <f1>."
  (regexp-match "^(?:[CMSsHA]-)*(?:RET|TAB|SPC|ESC|DEL|LFD|NUL|<[^>]+>|.)$" word))

(define (kbd keys)
  "Convert KEYS (a string of key names, such as \"C-x C-f foo RET\") to a list of keys.
A word that is not a key name stands for the keys of its characters.  The result is what
`execute-kbd-macro' takes."
  (apply append
         (map (lambda (word)
                (if (kbd--key-p word)
                    (list word)
                    (let loop ((i 0) (acc '()))
                      (if (< i (string-length word))
                          (loop (+ i 1) (cons (substring word i (+ i 1)) acc))
                          (reverse acc)))))
              (split-string keys))))

(define-command (fundamental-mode)
  "Major mode not specialized for anything in particular."
  (set-syntax-dialect 'fundamental)
  #f)

(define-command (emacs-lisp-mode)
  "Major mode for editing Lisp code to run in Emacs."
  (set-syntax-dialect 'elisp)
  #f)

(define-command (lisp-data-mode)
  "Major mode for buffers holding data written as Lisp S-expressions."
  (set-syntax-dialect 'elisp)
  (set-major-mode-name 'lisp-data-mode)
  #f)

(define-command (scheme-mode)
  "Major mode for editing Scheme code."
  (set-syntax-dialect 'scheme)
  #f)

(define-command (text-mode)
  "Major mode for editing text written for humans to read."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'text-mode)
  #f)

(define-command (prog-mode)
  "Major mode for editing programming language source code."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'prog-mode)
  #f)

(define-command (c-mode)
  "Major mode for editing C code.
Comments, strings, keywords, types, constants and preprocessor directives are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'c-mode)
  #f)

(define-command (c++-mode)
  "Major mode for editing C++ code.
Comments, strings, keywords, types, constants and preprocessor directives are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'c++-mode)
  #f)

(define-command (rust-mode)
  "Major mode for editing Rust code.
Comments, strings, keywords, types, attributes and macros are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'rust-mode)
  #f)

(define-command (typescript-mode)
  "Major mode for editing TypeScript code.
Comments, strings, template literals, regexps, keywords, types and names are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'typescript-mode)
  #f)

(define-command (mhtml-mode)
  "Major mode for editing HTML with embedded JavaScript and CSS.
Tags, attributes, entities, strings and comments are highlighted; the contents of <script> are highlighted as JavaScript and those of <style> as CSS."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'mhtml-mode)
  #f)

(define-command (css-mode)
  "Major mode for editing CSS.
At-rules, selectors, properties, variables, strings and comments are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'css-mode)
  #f)

(define-command (js-mode)
  "Major mode for editing JavaScript.
Keywords, constants, function and variable names, strings, regexp literals and comments are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'js-mode)
  #f)

(define-command (js-json-mode)
  "Major mode for editing JSON.
Strings, constants and comments are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'js-json-mode)
  #f)

(define-command (conf-unix-mode)
  "Major mode for editing Unix style configuration files (.gitmodules, .gitconfig).
Comments start with `#' and assignments are with `='.  Sections, names and strings are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'conf-unix-mode)
  #f)

(define-command (conf-toml-mode)
  "Major mode for editing TOML files (Cargo.toml, Cargo.lock).
Comments start with `#' and assignments are with `='.  Sections, names, strings and booleans are highlighted."
  (set-syntax-dialect 'fundamental)
  (set-major-mode-name 'conf-toml-mode)
  #f)

(define-command (lisp-interaction-mode)
  "Major mode for typing and evaluating Lisp forms (Scheme forms, in this editor)."
  (set-syntax-dialect 'scheme)
  (set-major-mode-name 'lisp-interaction-mode)
  #f)

(define (upcase object)
  "Convert OBJECT (a string) to upper case and return that."
  (string-upcase object))

(define (downcase object)
  "Convert OBJECT (a string) to lower case and return that."
  (string-downcase object))

(define (string-match regexp string . rest)
  "Return the index of the start of the first match for REGEXP in STRING, or nil.
Searching starts at START (the optional third argument).  The match data is
set, unless INHIBIT-MODIFY (the fourth argument) is non-nil.
REST is optionally the start position and the flag not to set the match data."
  (string-match--op regexp string (if (pair? rest) (or (car rest) 0) 0)
                    case-fold-search
                    (and (pair? rest) (pair? (cdr rest)) (cadr rest))))

(define (string-match-p regexp string . rest)
  "Like `string-match', but do not change the match data.
REGEXP is the pattern to search for.
REST is optionally the start position.
STRING is the string to search."
  (string-match--op regexp string (if (pair? rest) (or (car rest) 0) 0)
                    case-fold-search #t))

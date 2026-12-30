;;; paredit.scm --- edit S-expressions and keep the parentheses balanced -*- scheme -*-

;; paredit (Taylor Campbell) の, 基本の部分. 起動のときに読む (core/src/scheme/loadup.rs).
;; `M-x paredit-mode` で, バッファのキーを割り当てる. 切ると, キーは, 元のコマンドと同じ動きをする
;; (キーの割り当ては, バッファから消さずに, コマンドがモードを見る).
;; 移していないもの: 字下げのし直し (`paredit-reindent-defun` など), コメントの整え (`paredit-comment-dwim`).

(define paredit--openers '("(" "[" "{"))
(define paredit--closers '(")" "]" "}"))

(define (paredit--on)
  "Return true if Paredit mode is on in the current buffer."
  (buffer-minor-mode-p 'paredit))

(define (paredit--next)
  "Return the character after point as a string, or \"\" at the end of the buffer."
  (let ((c (char-after))) (if (string? c) c "")))

(define (paredit--prev)
  "Return the character before point as a string, or \"\" at the start of the buffer."
  (let ((c (char-before))) (if (string? c) c "")))

(define (paredit--in-string) (list-ref (syntax-ppss) 3))
(define (paredit--in-comment) (list-ref (syntax-ppss) 4))
(define (paredit--literal) (or (paredit--in-string) (paredit--in-comment)))

(define (paredit--pair? open close)
  "Return true if the strings OPEN and CLOSE are a pair of delimiters."
  (member (list open close) '(("(" ")") ("[" "]") ("{" "}") ("\"" "\""))))

(define (paredit--needs-space-before)
  "Return true if a space is needed between the text before point and an opening delimiter."
  (let ((c (paredit--prev)))
    (not (or (equal? c "")
             (member c '(" " "\t" "\n" "(" "[" "{" "'" "`" "," "@" "#"))))))

(define (paredit--sexps-end count)
  "Return the position after the COUNT S-expressions following point.
With the raw prefix argument \\[universal-argument], COUNT is a list: all the rest of the list around point."
  (if (pair? count)
      (save-excursion
        (goto-char (paredit--close-of (paredit--enclosing)))
        (skip-chars-backward " \t\n")
        (point))
      (or (condition-case e (scan-sexps (point) count) (error #f))
          (user-error "Nothing to wrap"))))

(define (paredit--wrap open close count)
  "Wrap the COUNT S-expressions after point in the delimiters OPEN and CLOSE."
  (let ((start (point)))
    (goto-char (paredit--sexps-end count))
    (insert close)
    (goto-char start)
    (skip-chars-forward " \t\n")
    (insert open)))

(define (paredit--open open close)
  "Insert the pair of delimiters OPEN and CLOSE, or wrap as the prefix argument says."
  (cond ((or (not (paredit--on)) (paredit--literal)) (insert open))
        (else
         (if (paredit--needs-space-before) (insert " "))
         (if (current-prefix-arg)
             (paredit--wrap open close (let ((arg (current-prefix-arg)))
                                         (if (pair? arg) arg (prefix-numeric-value arg))))
             (begin
               (insert open close)
               (backward-char 1))))))

(define-command (paredit-open-round . args)
  "Insert a balanced pair of parentheses and put point between them.
With a numeric argument N, wrap the N following S-expressions; with \\[universal-argument], all the
rest of the list.  Insert just a `(' in a string or a comment.
ARGS is ignored."
  (paredit--open "(" ")")
  #f)

(define-command (paredit-open-square . args)
  "Insert a balanced pair of square brackets, like `paredit-open-round'.
ARGS is ignored."
  (paredit--open "[" "]")
  #f)

(define (paredit--close closer)
  "Move past the closing delimiter of the list at point, or insert CLOSER where it is not code."
  (if (or (not (paredit--on)) (paredit--literal))
      (insert closer)
      (condition-case e
          (begin
            (up-list)
            ;; whitespace before the closing delimiter goes away
            (let* ((close (- (point) 1))
                   (start (save-excursion
                            (goto-char close)
                            (skip-chars-backward " \t\n")
                            (point))))
              (if (< start close) (delete-region start close))))
        (error (message "No list to close")))))

(define-command (paredit-close-round . args)
  "Move past the closing parenthesis of the list at point, deleting the whitespace before it.
Insert just a `)' in a string or a comment.
ARGS is ignored."
  (paredit--close ")")
  #f)

(define-command (paredit-close-square . args)
  "Move past the closing square bracket of the list at point, like `paredit-close-round'.
ARGS is ignored."
  (paredit--close "]")
  #f)

(define-command (paredit-close-round-and-newline . args)
  "Move past the closing parenthesis of the list at point and start a new indented line.
ARGS is ignored."
  (paredit--close ")")
  (unless (paredit--literal) (newline-and-indent-op indent-tabs-mode))
  #f)

(define (paredit--escaped-at? pos)
  "Return true if the character at POS follows an odd number of backslashes."
  (let loop ((p pos) (count 0))
    (if (and (> p (point-min)) (equal? (buffer-substring (- p 1) p) "\\"))
        (loop (- p 1) (+ count 1))
        (odd? count))))

(define-command (paredit-doublequote . args)
  "Insert a pair of double quotes, or in a string, a quoted double quote, or move past the closing one.
ARGS is ignored."
  (cond ((or (not (paredit--on)) (paredit--in-comment)) (insert "\""))
        ((paredit--in-string)
         (if (equal? (paredit--next) "\"") (forward-char 1) (insert "\\\"")))
        (else (insert "\"\"") (backward-char 1)))
  #f)

(define-command (paredit-forward-delete . args)
  "Delete the character after point; or an empty pair as a whole.
Do not delete a delimiter of a pair that holds something.  An escape in a string goes as a whole.
With a prefix argument, delete characters as `delete-char' does.
ARGS is ignored."
  (let ((c (paredit--next)))
    (cond ((current-prefix-arg) (delete-char (prefix-numeric-value (current-prefix-arg))))
          ((or (not (paredit--on)) (equal? c "")) (delete-char 1))
          ((and (paredit--literal) (equal? c "\\") (not (paredit--escaped-at? (point)))
                (< (+ (point) 1) (point-max)))
           (delete-char 2))
          ((paredit--escaped-at? (point)) (backward-char 1) (delete-char 2))
          ((and (paredit--in-string) (equal? c "\""))
           (if (equal? (paredit--prev) "\"") (begin (backward-char 1) (delete-char 2))))
          ((paredit--literal) (delete-char 1))
          ((member c paredit--openers)
           (if (paredit--pair? c (substring (buffer-substring (point) (min (point-max) (+ (point) 2))) 1 2))
               (delete-char 2)
               (forward-char 1)))
          ((equal? c "\"")
           (if (equal? (substring (buffer-substring (point) (min (point-max) (+ (point) 2))) 1) "\"")
               (delete-char 2)
               (forward-char 1)))
          ((member c paredit--closers)
           (if (paredit--pair? (paredit--prev) c) (begin (backward-char 1) (delete-char 2))))
          (else (delete-char 1))))
  #f)

(define-command (paredit-backward-delete . args)
  "Delete the character before point; or an empty pair as a whole.
Move back over a delimiter of a pair that holds something.  An escape in a string goes as a whole.
With a prefix argument, delete characters as `delete-char' does.
ARGS is ignored."
  (let ((c (paredit--prev)))
    (cond ((current-prefix-arg) (delete-char (- (prefix-numeric-value (current-prefix-arg)))))
          ((or (not (paredit--on)) (equal? c "")) (delete-char -1))
          ((paredit--escaped-at? (- (point) 1)) (backward-char 2) (delete-char 2))
          ((and (equal? c "\\") (paredit--escaped-at? (point)) (not (equal? (paredit--next) "")))
           (backward-char 1) (delete-char 2))
          ((and (equal? c "\"") (paredit--in-string))
           (if (equal? (paredit--next) "\"") (begin (backward-char 1) (delete-char 2))))
          ((and (equal? c "\"") (not (paredit--in-string))) (backward-char 1))
          ((paredit--literal) (delete-char -1))
          ((member c paredit--openers)
           (if (paredit--pair? c (paredit--next)) (begin (backward-char 1) (delete-char 2))))
          ((member c paredit--closers) (backward-char 1))
          (else (delete-char -1))))
  #f)

(define (paredit--kill-end)
  "Return the position that `paredit-kill' kills up to: the end of what it kills.
That is the end of the last whole S-expression that starts on the line (a sexp that spans lines is killed whole), or the end of the line."
  (save-excursion
    (let loop ()
      (skip-chars-forward " \t")
      (let ((c (paredit--next)))
        (cond ((or (equal? c "") (equal? c "\n")) (point))
              ((member c paredit--closers) (point))
              ((equal? c ";") (line-end-position))
              (else
               (let ((end (condition-case e (scan-sexps (point) 1) (error #f))))
                 (if (not end)
                     (line-end-position)
                     (begin (goto-char end) (loop))))))))))

(define-command (paredit-kill . args)
  "Kill a line as if with `kill-line', but respect delimiters.
Kill the S-expressions up to the end of the line, and in a string, up to its end.
With a prefix argument, kill lines as `kill-line' does.
ARGS is ignored."
  (cond ((current-prefix-arg) (kill-line (prefix-numeric-value (current-prefix-arg))))
        ((or (not (paredit--on)) (paredit--in-comment) (= (point) (line-end-position)))
         (kill-line))
        ((paredit--in-string)
         (let ((string-end (- (up-list-position (point) 1) 1)))
           (simple--kill (point) (min (line-end-position) string-end))))
        (else (simple--kill (point) (paredit--kill-end))))
  #f)

(define (paredit--enclosing)
  "Return the start of the list around point (the position of its opening delimiter), or signal an error."
  (let ((open (list-ref (syntax-ppss) 1)))
    (if open open (user-error "Not inside a list"))))

(define (paredit--close-of open)
  "Return the position of the closing delimiter of the list that starts at OPEN."
  (- (scan-lists open 1 0) 1))

(define (paredit--repeat step)
  "Call STEP as many times as the numeric prefix argument says, once without one."
  (let loop ((n (prefix-numeric-value (current-prefix-arg))))
    (when (> n 0)
      (step)
      (loop (- n 1)))))

(define (paredit--forward-slurp-once)
  "Do one step of `paredit-forward-slurp-sexp'."
  (let* ((open (paredit--enclosing))
         (close (paredit--close-of open))
         (closer (buffer-substring close (+ close 1)))
         (target (condition-case e (scan-sexps (+ close 1) 1) (error #f)))
         (here (point)))
    (if (not target) (user-error "Nothing to slurp"))
    (goto-char target)
    (insert closer)
    (goto-char close)
    (delete-char 1)
    (goto-char here)))

(define-command (paredit-forward-slurp-sexp . args)
  "Add the S-expression after the list around point to the list: move its closing delimiter forward.
With a numeric argument N, do it N times.
ARGS is ignored."
  (paredit--repeat paredit--forward-slurp-once)
  #f)

(define (paredit--forward-barf-once)
  "Do one step of `paredit-forward-barf-sexp'."
  (let* ((open (paredit--enclosing))
         (close (paredit--close-of open))
         (closer (buffer-substring close (+ close 1)))
         (last (condition-case e (scan-sexps close -1) (error #f)))
         (here (point)))
    (if (or (not last) (<= last open)) (user-error "Nothing to barf"))
    (let ((insert-at (save-excursion
                       (goto-char last)
                       (skip-chars-backward " \t\n")
                       (point))))
      (goto-char close)
      (delete-char 1)
      (goto-char insert-at)
      (insert closer)
      (goto-char (min here insert-at)))))

(define-command (paredit-forward-barf-sexp . args)
  "Remove the last S-expression of the list around point from the list: move its closing delimiter back.
With a numeric argument N, do it N times.
ARGS is ignored."
  (paredit--repeat paredit--forward-barf-once)
  #f)

(define (paredit--backward-slurp-once)
  "Do one step of `paredit-backward-slurp-sexp'."
  (let* ((open (paredit--enclosing))
         (opener (buffer-substring open (+ open 1)))
         (target (condition-case e (scan-sexps open -1) (error #f)))
         (here (point)))
    (if (not target) (user-error "Nothing to slurp"))
    (goto-char open)
    (delete-char 1)
    (goto-char target)
    (insert opener)
    (goto-char here)))

(define-command (paredit-backward-slurp-sexp . args)
  "Add the S-expression before the list around point to the list: move its opening delimiter back.
With a numeric argument N, do it N times.
ARGS is ignored."
  (paredit--repeat paredit--backward-slurp-once)
  #f)

(define (paredit--backward-barf-once)
  "Do one step of `paredit-backward-barf-sexp'."
  (let* ((open (paredit--enclosing))
         (opener (buffer-substring open (+ open 1)))
         (close (paredit--close-of open))
         (first-end (condition-case e (scan-sexps (+ open 1) 1) (error #f)))
         (here (point)))
    (if (or (not first-end) (> first-end close)) (user-error "Nothing to barf"))
    (let ((insert-at (save-excursion
                       (goto-char first-end)
                       (skip-chars-forward " \t\n")
                       (point))))
      (goto-char insert-at)
      (insert opener)
      (goto-char open)
      (delete-char 1)
      (goto-char (max here (- insert-at 1))))))

(define-command (paredit-backward-barf-sexp . args)
  "Remove the first S-expression of the list around point from the list: move its opening delimiter forward.
With a numeric argument N, do it N times.
ARGS is ignored."
  (paredit--repeat paredit--backward-barf-once)
  #f)

(define (paredit--splice)
  "Remove the delimiters of the list (or the quotes of the string) around point."
  (if (paredit--in-string)
      (let* ((open (list-ref (syntax-ppss) 8))
             (close (- (scan-sexps open 1) 1))
             (here (point)))
        (goto-char close)
        (delete-char 1)
        (goto-char open)
        (delete-char 1)
        (goto-char (- here 1)))
      (let* ((open (paredit--enclosing))
             (close (paredit--close-of open))
             (here (point)))
        (goto-char close)
        (delete-char 1)
        (goto-char open)
        (delete-char 1)
        (goto-char (if (> here open) (- here 1) here)))))

(define-command (paredit-splice-sexp . args)
  "Remove the delimiters of the list around point, keeping what is in it.
With \\[universal-argument], first kill what precedes point in the list
\\(`paredit-splice-sexp-killing-backward'); with a negative argument, what follows.
ARGS is ignored."
  (let ((arg (current-prefix-arg)))
    (cond ((pair? arg) (paredit-splice-sexp-killing-backward))
          (arg (paredit-splice-sexp-killing-forward))
          (else (paredit--splice))))
  #f)

(define-command (paredit-splice-sexp-killing-backward . args)
  "Kill what precedes point in the list around point, then splice the list.
ARGS is ignored."
  (let ((open (paredit--enclosing)))
    (simple--kill (point) (+ open 1))
    (paredit--splice))
  #f)

(define-command (paredit-splice-sexp-killing-forward . args)
  "Kill what follows point in the list around point, then splice the list.
ARGS is ignored."
  (let ((close (paredit--close-of (paredit--enclosing))))
    (simple--kill (point) close)
    (paredit--splice))
  #f)

(define-command (paredit-raise-sexp . args)
  "Replace the list around point with the S-expression at point.
ARGS is ignored."
  (let* ((open (paredit--enclosing))
         (close (paredit--close-of open))
         (end (scan-sexps (point) 1))
         (start (scan-sexps end -1))
         (text (buffer-substring start end)))
    (delete-region open (+ close 1))
    (goto-char open)
    (insert text)
    (goto-char open))
  #f)

(define-command (paredit-wrap-round . args)
  "Wrap the S-expression after point in a pair of parentheses; leave point after the open one.
With a numeric argument N, wrap N S-expressions; with \\[universal-argument], all the rest of the list.
ARGS is ignored."
  (let ((arg (current-prefix-arg)))
    (paredit--wrap "(" ")" (cond ((not arg) 1)
                                 ((pair? arg) arg)
                                 (else (prefix-numeric-value arg)))))
  #f)

(define (paredit--escape text)
  "Return TEXT with a backslash before each double quote and backslash."
  (let loop ((i (- (string-length text) 1)) (out ""))
    (if (< i 0)
        out
        (let ((c (substring text i (+ i 1))))
          (loop (- i 1)
                (string-append (if (member c '("\"" "\\")) "\\" "") c out))))))

(define-command (paredit-meta-doublequote . args)
  "In a string, move past its closing quote; else wrap the S-expression after point in quotes.
ARGS is ignored."
  (cond ((paredit--in-string)
         (goto-char (scan-sexps (list-ref (syntax-ppss) 8) 1)))
        (else
         (let* ((end (paredit--sexps-end 1))
                (start (point))
                (text (buffer-substring start end)))
           (delete-region start end)
           (insert "\"" (paredit--escape text) "\"")
           (goto-char (+ start 1)))))
  #f)

(define-command (paredit-convolute-sexp . args)
  "Move the head of the list around point, up to point, around the list that holds that list.
For example, `(let ((x 1)) (frob |a))' becomes `(frob (let ((x 1)) |a))'.
ARGS is ignored."
  (let* ((inner (paredit--enclosing))
         (inner-close (paredit--close-of inner))
         (outer (or (list-ref (save-excursion (goto-char inner) (syntax-ppss)) 1)
                    (user-error "Not inside two lists")))
         (outer-close (paredit--close-of outer))
         (head (buffer-substring inner (point)))
         (here (point)))
    (goto-char (+ outer-close 1))
    (insert (buffer-substring inner-close (+ inner-close 1)))
    (goto-char inner-close)
    (delete-char 1)
    (delete-region inner here)
    (goto-char outer)
    (insert head)
    (goto-char (+ inner (string-length head))))
  #f)

(define-command (paredit-split-sexp . args)
  "Split the list or the string around point into two at point.
ARGS is ignored."
  (if (paredit--in-string)
      (begin
        (insert "\" \"")
        (backward-char 2))
      (let* ((open (paredit--enclosing))
             (close (paredit--close-of open))
             (opener (buffer-substring open (+ open 1)))
             (closer (buffer-substring close (+ close 1))))
        (skip-chars-backward " \t")
        (let ((here (point)))
          (skip-chars-forward " \t")
          (delete-region here (point))
          (insert closer " " opener)
          (goto-char (+ here 1)))))
  #f)

(define-command (paredit-join-sexps . args)
  "Join the lists or the strings before and after point into one.
ARGS is ignored."
  (let* ((before (save-excursion (skip-chars-backward " \t\n") (point)))
         (after (save-excursion (skip-chars-forward " \t\n") (point)))
         (left (if (> before (point-min)) (buffer-substring (- before 1) before) ""))
         (right (if (< after (point-max)) (buffer-substring after (+ after 1)) "")))
    (cond ((and (equal? left "\"") (equal? right "\""))
           (delete-region (- before 1) (+ after 1))
           (goto-char (- before 1)))
          ((or (paredit--pair? "(" (if (equal? right "(") ")" ""))
               (paredit--pair? "[" (if (equal? right "[") "]" "")))
           (if (not (paredit--pair? right left)) (user-error "Nothing to join"))
           (goto-char after)
           (delete-char 1)
           (goto-char (- before 1))
           (delete-char 1))
          (else (user-error "Nothing to join"))))
  #f)

(define-command (paredit-backslash . args)
  "Insert a backslash followed by the character to escape, read from the keyboard.
Outside strings and comments, this writes a character literal.
ARGS is ignored."
  (insert "\\")
  (when (and (paredit--on) (not (paredit--in-comment)))
    (let ((key (read-key "Character to escape: ")))
      (insert (cond ((equal? key "SPC") " ")
                    ((equal? key "RET") "n")
                    ((equal? key "TAB") "t")
                    (else key)))))
  #f)

(define-command (paredit-semicolon . args)
  "Insert a semicolon, moving code that it would comment out to the next line.
ARGS is ignored."
  (let ((code (and (paredit--on) (not (paredit--literal))
                   (not (equal? (string-trim (buffer-substring (point) (line-end-position))) "")))))
    (insert ";")
    (when code
      (save-excursion
        (insert "\n")
        (indent-for-tab-op indent-tabs-mode))))
  #f)

(define-command (paredit-newline . args)
  "Start a new indented line.
ARGS is ignored."
  (cond ((paredit--on) (newline-and-indent-op indent-tabs-mode))
        ((equal? (major-mode-name) "lisp-interaction-mode") (eval-print-last-sexp))
        (else (newline)))
  #f)

(define paredit--delimiters " \t\n()[\\]{}\"';`,")

(define-command (paredit-forward-kill-word . args)
  "Kill a word forward, skipping over delimiters without deleting them.
ARGS is ignored."
  (if (not (paredit--on))
      (kill-word)
      (paredit--repeat
       (lambda ()
         (skip-chars-forward paredit--delimiters)
         (let ((start (point)))
           (skip-chars-forward (string-append "^" paredit--delimiters))
           (simple--kill start (point))))))
  #f)

(define-command (paredit-backward-kill-word . args)
  "Kill a word backward, skipping over delimiters without deleting them.
ARGS is ignored."
  (if (not (paredit--on))
      (backward-kill-word)
      (paredit--repeat
       (lambda ()
         (skip-chars-backward paredit--delimiters)
         (let ((end (point)))
           (skip-chars-backward (string-append "^" paredit--delimiters))
           (simple--kill end (point))))))
  #f)

(define (paredit--move direction)
  "Move over the S-expression in DIRECTION (1 or -1), or out of the list at its end."
  (let ((found (condition-case e (scan-sexps (point) direction) (error #f))))
    (if found
        (goto-char found)
        (goto-char (up-list-position (point) direction)))))

(define-command (paredit-forward . args)
  "Move forward an S-expression, or out of the list at its end.
ARGS is ignored."
  (paredit--repeat (lambda () (paredit--move 1)))
  #f)

(define-command (paredit-backward . args)
  "Move backward an S-expression, or out of the list at its start.
ARGS is ignored."
  (paredit--repeat (lambda () (paredit--move -1)))
  #f)

(define-command (paredit-forward-up . args)
  "Move forward out of the list around point.
ARGS is ignored."
  (paredit--repeat (lambda () (goto-char (up-list-position (point) 1))))
  #f)

(define-command (paredit-backward-up . args)
  "Move backward out of the list around point.
ARGS is ignored."
  (paredit--repeat (lambda () (goto-char (up-list-position (point) -1))))
  #f)

(define-command (paredit-forward-down . args)
  "Move forward into the next list.
ARGS is ignored."
  (paredit--repeat (lambda () (goto-char (or (scan-lists (point) 1 -1) (point)))))
  #f)

(define-command (paredit-backward-down . args)
  "Move backward into the previous list, to its end.
ARGS is ignored."
  (paredit--repeat (lambda () (goto-char (or (scan-lists (point) -1 -1) (point)))))
  #f)

(define paredit--keys
  '(("(" paredit-open-round) (")" paredit-close-round) ("\"" paredit-doublequote)
    ("[" paredit-open-square) ("]" paredit-close-square)
    ("M-)" paredit-close-round-and-newline) ("M-\"" paredit-meta-doublequote)
    ("\\" paredit-backslash) (";" paredit-semicolon) ("C-j" paredit-newline)
    ("DEL" paredit-backward-delete) ("C-d" paredit-forward-delete) ("C-k" paredit-kill)
    ("M-d" paredit-forward-kill-word) ("M-DEL" paredit-backward-kill-word)
    ("C-M-f" paredit-forward) ("C-M-b" paredit-backward)
    ("C-M-u" paredit-backward-up) ("C-M-n" paredit-forward-up)
    ("C-M-d" paredit-forward-down) ("C-M-p" paredit-backward-down)
    ("C-)" paredit-forward-slurp-sexp) ("C-<right>" paredit-forward-slurp-sexp)
    ("C-}" paredit-forward-barf-sexp) ("C-<left>" paredit-forward-barf-sexp)
    ("C-(" paredit-backward-slurp-sexp) ("C-M-<left>" paredit-backward-slurp-sexp)
    ("C-{" paredit-backward-barf-sexp) ("C-M-<right>" paredit-backward-barf-sexp)
    ("M-s" paredit-splice-sexp) ("M-<up>" paredit-splice-sexp-killing-backward)
    ("M-<down>" paredit-splice-sexp-killing-forward)
    ("M-r" paredit-raise-sexp) ("M-(" paredit-wrap-round) ("M-?" paredit-convolute-sexp)
    ("M-S" paredit-split-sexp) ("M-J" paredit-join-sexps))
  "List of (KEY COMMAND) that `paredit-mode' binds in the buffer.")

(define-command (paredit-mode . args)
  "Toggle Paredit mode: keys that edit S-expressions and keep the delimiters balanced.
With a positive argument, turn it on; with zero or a negative one, turn it off.
The keys are bound in the buffer when the mode is first turned on, and do their usual work while it is off.
ARGS is optionally the argument that turns the mode on or off."
  (let ((on (modes--command args 'paredit #f "Paredit mode")))
    (if on
        (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) paredit--keys))
    on))

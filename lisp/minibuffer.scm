;;; minibuffer.scm --- completion in the buffer -*- scheme -*-

;; Emacs の minibuffer.el に当たるもの (`completion-at-point`, `complete-symbol`).
;; 補完の候補は, 先頭が合うものだけ (basic の方式. partial-completion などは無い).

(define completion-at-point-functions '()
  "List of functions to be used by `completion-at-point'.
Each function is called with no argument and returns (START END CANDIDATES) for the text at
point, or #f if it does not apply.")

(define (completion--common-prefix strings)
  "Return the longest string that is a prefix of every string in STRINGS."
  (let loop ((prefix (car strings)) (rest (cdr strings)))
    (if (null? rest)
        prefix
        (let ((s (car rest)))
          (let shrink ((n (min (string-length prefix) (string-length s))))
            (if (equal? (substring prefix 0 n) (substring s 0 n))
                (loop (substring prefix 0 n) (cdr rest))
                (shrink (- n 1))))))))

(define (completion--dedupe strings)
  "Return STRINGS without duplicates, keeping the first of each."
  (let loop ((rest strings) (seen '()))
    (cond ((null? rest) (reverse seen))
          ((member (car rest) seen) (loop (cdr rest) seen))
          (else (loop (cdr rest) (cons (car rest) seen))))))

(define (completion--show-list candidates)
  "Show CANDIDATES in the *Completions* buffer, in another window."
  (let ((buffer (buffer-name)))
    (switch-to-buffer "*Completions*")
    (delete-region (point-min) (point-max))
    (insert "Possible completions are:\n")
    (for-each (lambda (c) (insert c "\n")) (sort candidates string<?))
    (goto-char (point-min))
    (set-buffer-modified-p #f)
    (switch-to-buffer buffer)
    (display-buffer "*Completions*" 1)))

;; ミニバッファの補完 (TAB) の候補は, 画面が `*Completions*` のウィンドウに出す (Emacs の `minibuffer-completion-help`).
;; 選ぶのは画面の側 (クリック, M-RET, M-<down>, M-<up>) で, 核は, 候補の一覧と, 選んでいる候補の色を持つ.

(define completion--list-undo #f
  "How to undo `completion--list-show': (CREATED WINDOW BUFFER), or #f if no window is shown.
CREATED is #t if the window was made by the command, and otherwise BUFFER was shown in WINDOW before.")

(define (completion--list-window)
  "Return the window that shows the *Completions* buffer, or #f."
  (let loop ((windows (window-screen-list)))
    (cond ((null? windows) #f)
          ((equal? (window-buffer (car windows)) "*Completions*") (car windows))
          (else (loop (cdr windows))))))

(define (completion--spaces n)
  "Return a string of N spaces (empty if N is not positive)."
  (if (<= n 0) "" (string-append " " (completion--spaces (- n 1)))))

(define completion--js-special '("\\" "^" "$" "." "|" "?" "*" "+" "(" ")" "[" "]" "{" "}")
  "The characters that mean something in a JavaScript regular expression.")

(define (completion--js-quote text)
  "Return a JavaScript regular expression that matches exactly TEXT."
  (let loop ((i 0) (out ""))
    (if (= i (string-length text))
        out
        (let ((c (substring text i (+ i 1))))
          (loop (+ i 1) (string-append out (if (member c completion--js-special) (string-append "\\" c) c)))))))

(define (completion--layout items width)
  "Lay out ITEMS in columns for a window WIDTH columns wide, like `completion--insert-horizontal'.
Return (LINES CELLS): LINES is a list of strings, CELLS a list of (ROW PREFIX ITEM) where PREFIX is
the text before ITEM on its line."
  (let* ((widest (apply max (map string-width items)))
         (wwidth (- width 1))
         (columns (min (max 1 (quotient wwidth (+ 2 widest))) (max 1 (quotient (length items) 2))))
         (colwidth (quotient wwidth columns))
         (step (* colwidth (quotient (+ widest colwidth -1) colwidth))))
    (let loop ((rest items) (column 0) (first #t) (line "") (lines '()) (row 0) (cells '()))
      (if (null? rest)
          (list (reverse (cons line lines)) (reverse cells))
          (let* ((item (car rest)) (w (string-width item)))
            (if (and (not first) (< wwidth (+ column (max colwidth w))))
                (loop rest 0 #t "" (cons line lines) (+ row 1) cells)
                (let ((prefix (if first
                                  line
                                  (string-append line (completion--spaces (max 1 (- column (string-width line))))))))
                  (loop (cdr rest) (+ column step) #f (string-append prefix item) lines row
                        (cons (list row prefix item) cells)))))))))

(define (completion--list-show items selected width)
  "Show ITEMS (a list of strings) in the *Completions* buffer, in a window other than the selected one.
The items are laid out in columns for a window WIDTH columns wide, as in Emacs.
SELECTED is the position of the item to highlight, or -1."
  (let ((buffer (buffer-name))
        (before (map (lambda (w) (list w (window-buffer w))) (window-screen-list)))
        (layout (completion--layout items width)))
    (get-buffer-create "*Completions*")
    (with-current-buffer "*Completions*"
      (delete-region (point-min) (point-max))
      (insert "Click or type M-RET on a completion to select it.\n"
              "Type M-<down> or M-<up> to move point between completions.\n\n"
              (format "%d possible completions:\n" (length items)))
      (let ((start (point-max)))
        (insert (string-join (car layout) "\n"))
        (set-major-mode-name 'completion-list-mode)
        (set-buffer-modified-p #f)
        (unhighlight-regexp #t)
        (goto-char (point-min))
        (if (and (>= selected 0) (< selected (length items)))
            (let ((cell (list-ref (cadr layout) selected)))
              (highlight-regexp (string-append "^" (completion--js-quote (cadr cell))
                                               "(" (completion--js-quote (caddr cell)) ")(?= {2}|$)")
                                "completions-highlight" 1 #t)
              (goto-char start)
              (forward-line (car cell))
              (forward-char (string-length (cadr cell)))))))
    (unless (completion--list-window)
      (display-buffer "*Completions*" 1)
      (let ((window (completion--list-window)))
        (set! completion--list-undo
              (if (assoc window before)
                  (list #f window (cadr (assoc window before)))
                  (list #t window #f)))))
    (equal? buffer (buffer-name))))

(define (completion--list-hide)
  "Close the window of the *Completions* buffer that `completion--list-show' showed."
  (when completion--list-undo
    (let ((created (car completion--list-undo))
          (window (cadr completion--list-undo))
          (buffer (caddr completion--list-undo)))
      (set! completion--list-undo #f)
      (when (member window (window-screen-list))
        (if created
            (delete-window window)
            (set-window-buffer window buffer))))))

(define (completion-in-region start end candidates)
  "Complete the text between START and END using CANDIDATES (a list of strings).
Insert the longest common prefix of the candidates that start with the text.  If that adds
nothing, list the candidates in the *Completions* buffer.  Return #t if there was a match."
  (set! this-command 'completion-at-point)
  (let* ((text (buffer-substring start end))
         (matches (completion--dedupe (filter (lambda (c) (string-prefix? text c)) candidates))))
    (cond ((null? matches) (message "No match") #f)
          ((and (null? (cdr matches)) (equal? (car matches) text)) #t)
          (else
           (let ((prefix (completion--common-prefix matches)))
             (cond ((> (string-length prefix) (string-length text))
                    (goto-char end)
                    (insert prefix)
                    (delete-region start end)
                    #t)
                   (else
                    (completion--show-list matches)
                    (message "")
                    #t)))))))

(define-command (completion-at-point . args)
  "Perform completion on the text around point.
The completion method is determined by `completion-at-point-functions'.
ARGS is ignored."
  (let loop ((functions completion-at-point-functions))
    (if (null? functions)
        (message "No match")
        (let ((result ((car functions))))
          (if result
              (completion-in-region (car result) (cadr result) (caddr result))
              (loop (cdr functions))))))
  #f)

(define (complete-symbol--candidates prefix)
  "Return the names defined in the evaluator that start with PREFIX."
  (let ((names '()))
    (mapatoms (lambda (symbol)
                (let ((name (symbol->string symbol)))
                  (if (string-prefix? prefix name) (set! names (cons name names))))))
    (reverse names)))

(define (complete-symbol--capf)
  "Return (START END CANDIDATES) for the symbol before point."
  (let* ((end (point))
         (start (save-excursion
                  (skip-syntax-backward "w_")
                  (point))))
    (list start end (complete-symbol--candidates (buffer-substring start end)))))

(define-command (complete-symbol . args)
  "Perform completion on the symbol preceding point.
Complete with the names defined in the Scheme evaluator.
ARGS is ignored."
  (set! completion-at-point-functions (list complete-symbol--capf))
  (completion-at-point)
  #f)

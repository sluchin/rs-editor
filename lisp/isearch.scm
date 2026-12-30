;;; isearch.scm --- incremental search -*- scheme -*-

;; Emacs の isearch.el に当たるもの. Emacs はコマンドループで動くが, ここでは, `read-key` で 1 つずつキーを読む手続きにする.
;; 状態 (`isearch-cmds`) の積み方, 探す位置, 失敗したときの戻り方は, Emacs 30 の `isearch-search`, `isearch-search-and-update`,
;; `isearch-repeat`, `isearch-pop-state` と同じ. `replace.scm` を先に読む.

(define isearch-ring '()
  "List of the previous search strings (the newest first).")

(define isearch-regexp-ring '()
  "List of the previous regexp search strings (the newest first).")

(define isearch--string "")
(define isearch--forward #t)
(define isearch--regexp #f)
(define isearch--function #f)
(define isearch--success #t)
(define isearch--other-end #f)
(define isearch--barrier 1)
(define isearch--opoint 1)
(define isearch--wrapped #f)
(define isearch--just-started #t)
(define isearch--adjusted #f)
(define isearch--yank-flag #f)
(define isearch--error #f)
(define isearch--fold #t)
(define isearch--cmds '())
(define isearch--ring-pointer #f)

;;; 状態

(define (isearch--get-state)
  (list isearch--string (point) isearch--success isearch--forward isearch--other-end
        isearch--wrapped isearch--barrier isearch--error isearch--fold isearch--function isearch--regexp
        (buffer-name) isearch--multi-index))

(define (isearch--set-state st)
  (set! isearch--string (list-ref st 0))
  ;; 複数のファイルを探しているときは, そのときのバッファに戻す
  (unless (equal? (list-ref st 11) (buffer-name))
    (switch-to-buffer (list-ref st 11))
    (set! isearch--multi-index (list-ref st 12))
    (set! isearch--multi-leaving #t))
  (goto-char (list-ref st 1))
  (set! isearch--success (list-ref st 2))
  (set! isearch--forward (list-ref st 3))
  (set! isearch--other-end (list-ref st 4))
  (set! isearch--wrapped (list-ref st 5))
  (set! isearch--barrier (list-ref st 6))
  (set! isearch--error (list-ref st 7))
  (set! isearch--fold (list-ref st 8))
  (set! isearch--function (list-ref st 9))
  (set! isearch--regexp (list-ref st 10)))

(define (isearch--push-state)
  (set! isearch--cmds (cons (isearch--get-state) isearch--cmds)))

(define (isearch--pop-state)
  (set! isearch--cmds (cdr isearch--cmds))
  (isearch--set-state (car isearch--cmds)))

;;; 探す

(define (isearch--words string)
  (filter (lambda (w) (not (equal? w ""))) (split-string string "\\W+")))

(define isearch--lax #t)

(define search-whitespace-regexp "[ \t]+"
  "If non-nil, regular expression to match a sequence of whitespace chars.
When you enter a space or spaces in the incremental search, it will match any sequence
matched by this regexp.  M-s SPC toggles this.")

(define (isearch--lax-regexp string)
  ;; Return the regexp that matches STRING, with each run of spaces matching `search-whitespace-regexp'.
  (let ((n (string-length string)))
    (let loop ((i 0) (start 0) (parts '()))
      (define (literal end) (if (> end start) (cons (regexp-quote (substring string start end)) parts) parts))
      (cond ((>= i n) (apply string-append (reverse (literal n))))
            ((equal? (substring string i (+ i 1)) " ")
             (let skip ((j i))
               (if (and (< j n) (equal? (substring string j (+ j 1)) " "))
                   (skip (+ j 1))
                   (loop j j (cons search-whitespace-regexp (literal i))))))
            (else (loop (+ i 1) start parts))))))

(define (isearch--pattern)
  "Return the regexp to search for, or #f to search for the string itself."
  (cond ((eq? isearch--function 'symbol)
         (string-append "\\_<" (if isearch--regexp isearch--string (regexp-quote isearch--string)) "\\_>"))
        ((eq? isearch--function 'word)
         (string-append "\\b" (string-join (map regexp-quote (isearch--words isearch--string)) "\\W+") "\\b"))
        (isearch--regexp isearch--string)
        ((and isearch--lax search-whitespace-regexp (string-search " " isearch--string))
         (isearch--lax-regexp isearch--string))
        (else #f)))

(define (isearch--update-fold)
  "Fold case while the search string has no upper case letter, unless M-c fixed it."
  (when (eq? isearch--fold #t)
    (set! isearch--fold (and case-fold-search (replace--no-upper-p isearch--string isearch--regexp)))))

(define isearch-filter-predicate #f
  "Predicate that isearch uses to filter the matches, or #f.
It is called with the beginning and the end of a match, and returns #f to skip the match.")

(define (isearch--search-once pattern)
  (cond ((and pattern isearch--forward) (re-search-forward pattern #f #t))
        (pattern (re-search-backward pattern #f #t))
        (isearch--forward (search-forward isearch--string #f #t))
        (else (search-backward isearch--string #f #t))))

(define (isearch--search-string)
  "Search from point for the search string.  Return #t (point moved to the match) or #f."
  (let ((pattern (isearch--pattern)))
    (condition-case e
        (let loop ((found (isearch--search-once pattern)))
          (if (and found isearch-filter-predicate
                   (< (match-beginning 0) (match-end 0))
                   (not (isearch-filter-predicate (match-beginning 0) (match-end 0))))
              (loop (isearch--search-once pattern))
              found))
      (error (set! isearch--error "incomplete input") 'error))))

(define isearch-multi-files #f
  "List of the files that the Isearch in progress goes through, or #f for the current buffer only.")

(define isearch--multi-index 0)

(define (isearch--multi-buffer entry)
  "Return the buffer of ENTRY of `isearch-multi-files', which is a buffer or file name."
  (if (get-buffer entry) entry (find-file-noselect entry)))

;; 次に一致が無ければ, 次のファイルへ進むなら #t (Emacs の multi-isearch-current-buffer が nil でないこと)
(define isearch--multi-leaving #f)

(define (isearch--multi-search)
  "Search the files after the current one (before it when searching backward).
The first failure in a buffer only says so; the next search goes on to the other files,
skipping those without a match.  Return #t after moving to a match, or #f."
  (if (not isearch--multi-leaving)
      (begin (set! isearch--error "repeat for next buffer") #f)
      (let loop ((index (+ isearch--multi-index (if isearch--forward 1 -1))))
        (if (or (< index 0) (>= index (length isearch-multi-files)))
            (begin (set! isearch--error "end of multi") #f)
            (let* ((buffer (isearch--multi-buffer (list-ref isearch-multi-files index)))
                   (found (with-current-buffer buffer
                            (save-excursion
                              (goto-char (if isearch--forward (point-min) (point-max)))
                              (and (isearch--search-string) (point))))))
              (if found
                  (begin
                    (set! isearch--multi-index index)
                    (switch-to-buffer buffer)
                    (set! isearch--opoint (if isearch--forward (point-min) (point-max)))
                    (set! isearch--barrier isearch--opoint)
                    (goto-char found)
                    #t)
                  (loop (+ index (if isearch--forward 1 -1)))))))))

(define (isearch--multi-wrap)
  "Wrap the search of several files.
The first time only lets the next search leave the current buffer.  After the last file,
go to the first one (to the last one when searching backward)."
  (if isearch--multi-leaving
      (begin
        (set! isearch--multi-index (if isearch--forward 0 (- (length isearch-multi-files) 1)))
        (switch-to-buffer (isearch--multi-buffer (list-ref isearch-multi-files isearch--multi-index)))
        (goto-char (if isearch--forward (point-min) (point-max))))
      (begin
        (set! isearch--multi-leaving #t)
        (set! isearch--wrapped #f))))

(define (isearch-multi-files-search files regexp)
  "Do an Isearch through FILES, in this order, starting with the first one.
REGEXP is true to search for a regexp."
  (let ((saved isearch-multi-files))
    (set! isearch-multi-files files)
    (set! isearch--multi-index 0)
    (set! isearch--multi-leaving #f)
    (switch-to-buffer (isearch--multi-buffer (car files)))
    (goto-char (point-min))
    (unwind-protect
        (isearch-mode #t regexp #f)
      (set! isearch-multi-files saved))))

(define (isearch--search)
  "Do the search with the current search string."
  (let ((saved case-fold-search)
        (found #f))
    (isearch--update-fold)
    (set! case-fold-search isearch--fold)
    (set! isearch--error #f)
    (set! found (isearch--search-string))
    (when (and isearch-multi-files (not (eq? found 'error)))
      (cond (found (set! isearch--multi-leaving #f))
            ((isearch--multi-search) (set! isearch--multi-leaving #t) (set! found #t))))
    (set! case-fold-search saved)
    ;; 正規表現が誤っていれば, 成功のままにして, 何も変えない (Emacs は, 本体を途中でやめる)
    (when (not (eq? found 'error))
      (set! isearch--success (if found #t #f))
      (set! isearch--just-started #f)
      (if isearch--success
          (set! isearch--other-end (if isearch--forward (match-beginning 0) (match-end 0)))))
    (if (not isearch--success)
        (begin
          ;; 前は成功していたのに失敗したら, ベルを鳴らす
          (if (list-ref (car isearch--cmds) 2) (ding))
          ;; 失敗したら, 前の成功の所へ戻る
          (goto-char (list-ref (car isearch--cmds) 1))))))

(define (isearch--search-and-update)
  (when (or isearch--success isearch--regexp)
    (if (and (not isearch--forward) (not isearch--adjusted)
             (isearch--looking-at)
             (or isearch--yank-flag (<= (match-end 0) (min isearch--opoint isearch--barrier))))
        (begin
          (set! isearch--success #t)
          (set! isearch--error #f)
          (set! isearch--other-end (match-end 0)))
        (begin
          (if (and isearch--other-end (not isearch--adjusted))
              (goto-char (if isearch--forward
                             isearch--other-end
                             (min isearch--opoint isearch--barrier (+ isearch--other-end 1)))))
          (isearch--search))))
  (isearch--push-state))

(define (isearch--looking-at)
  "Return #t if the search string matches at point."
  (let ((saved case-fold-search)
        (pattern (or (isearch--pattern) (regexp-quote isearch--string))))
    (isearch--update-fold)
    (set! case-fold-search isearch--fold)
    (let ((result (condition-case e (looking-at pattern) (error #f))))
      (set! case-fold-search saved)
      result)))

(define (isearch--repeat forward)
  (if (eq? isearch--forward forward)
      (if (equal? isearch--string "")
          (let ((ring (if isearch--regexp isearch-regexp-ring isearch-ring)))
            (if (null? ring)
                (set! isearch--error "No previous search string")
                (set! isearch--string (car ring))))
          (if (not isearch--success)
              (begin
                (set! isearch--wrapped #t)
                (if isearch-multi-files
                    (isearch--multi-wrap)
                    (goto-char (if isearch--forward (point-min) (point-max)))))))
      (begin
        (set! isearch--forward (not isearch--forward))
        (set! isearch--success #t)))
  (set! isearch--barrier (point))
  (if (equal? isearch--string "")
      (set! isearch--success #t)
      (if (and isearch--success (equal? (point) isearch--other-end) (not isearch--just-started))
          (if (if isearch--forward (eobp) (bobp))
              (begin (set! isearch--success #f) (ding))
              (begin
                (if isearch--forward (forward-char 1) (backward-char 1))
                (isearch--search)))
          (isearch--search)))
  (isearch--push-state))

;;; 合った所の強調と数

(define isearch-lazy-highlight #t
  "If non-nil, highlight all matches of the search string while searching.")

(define isearch-lazy-count #f
  "If non-nil, show the number of the current match and the number of matches in the prompt.")

;; 付けた強調 (バッファの名前と正規表現の組). 無ければ #f
(define isearch--lazy #f)

(define (isearch--current-clear)
  "Stop showing the current match in the face `isearch'."
  (set-current-match #f))

(define (isearch--current-update)
  "Show the current match of the search in the face `isearch'."
  (if (and isearch--success isearch--other-end (not noninteractive))
      (set-current-match (point) isearch--other-end)
      (isearch--current-clear)))

(define (isearch--lazy-clear)
  (isearch--current-clear)
  (when isearch--lazy
    (when (get-buffer (car isearch--lazy))
      (with-current-buffer (car isearch--lazy) (hi-lock--unhighlight (cadr isearch--lazy))))
    (set! isearch--lazy #f)))

(define (isearch--lazy-update)
  "Highlight the matches of the current search string in the face `lazy-highlight'."
  (isearch--lazy-clear)
  (isearch--current-update)
  (when (and isearch-lazy-highlight (not noninteractive)
             (not (equal? isearch--string "")) (not isearch--error))
    (let ((regexp (or (isearch--pattern) (regexp-quote isearch--string))))
      ;; 利用者が同じ正規表現を強調していれば, そのままにする (後で消さない)
      (when (not (member regexp (highlighted-regexps)))
        (condition-case e
            (begin
              (hi-lock--highlight regexp "lazy-highlight" 0 #f (if isearch--fold #t #f))
              (set! isearch--lazy (list (buffer-name) regexp)))
          ;; 打っている途中の, 誤った正規表現は, 強調しない
          (error #f))))))

(define (isearch--count)
  "Return \"N/M \" for the N-th of M matches at point, or \"\" if `isearch-lazy-count' is nil."
  (if (or (not isearch-lazy-count) (equal? isearch--string "") isearch--error)
      ""
      (let ((saved-fold case-fold-search)
            (saved-forward isearch--forward)
            (at (and isearch--success isearch--other-end (min (point) isearch--other-end)))
            (pattern (isearch--pattern))
            (current 0)
            (total 0))
        (set! case-fold-search (if isearch--fold #t #f))
        (set! isearch--forward #t)
        (let ((result
               (condition-case e
                   (save-excursion
                     (goto-char (point-min))
                     (let loop ()
                       (when (isearch--search-once pattern)
                         (let ((beg (match-beginning 0))
                               (end (match-end 0)))
                           (cond ((< beg end)
                                  (when (or (not isearch-filter-predicate) (isearch-filter-predicate beg end))
                                    (set! total (+ total 1))
                                    (if (and at (<= beg at)) (set! current (+ current 1))))
                                  (loop))
                                 ((not (eobp)) (forward-char 1) (loop))))))
                     (string-append (number->string current) "/" (number->string total) " "))
                 (error ""))))
          (set! case-fold-search saved-fold)
          (set! isearch--forward saved-forward)
          result))))

;;; 入力

(define (isearch--odd-backslashes string)
  "Return #t if STRING ends in an odd number of backslashes."
  (let loop ((i (string-length string)) (n 0))
    (if (and (> i 0) (equal? (substring string (- i 1) i) "\\"))
        (loop (- i 1) (+ n 1))
        (= (modulo n 2) 1))))

(define (isearch--fallback want-backslash allow-invalid to-barrier)
  "Return point to the previous successful match so that a regexp can be made liberal (Emacs isearch-fallback).
ALLOW-INVALID is true to accept an incomplete regexp.
TO-BARRIER is true to go back to the barrier.
WANT-BACKSLASH is true to require an odd number of trailing backslashes."
  (when (and isearch--regexp
             (eq? (not (isearch--odd-backslashes isearch--string)) (not want-backslash))
             (or (not isearch--error) (not (list-ref (cadr isearch--cmds) 7)) allow-invalid))
    (if to-barrier
        (begin (goto-char isearch--barrier) (set! isearch--adjusted #t))
        (let loop ((stack isearch--cmds))
          (let ((previous (cdr stack))
                (frame (car stack)))
            (if (and (pair? previous)
                     (or (list-ref frame 7)
                         (let* ((string (list-ref frame 0))
                                (last (substring string (- (string-length string) 1) (string-length string))))
                           (if (isearch--odd-backslashes (list-ref (car previous) 0))
                               (equal? last "}")
                               (member last '("*" "?" "+"))))))
                (loop previous)
                (let ((last-other-end (or (and (pair? previous) (list-ref (car previous) 4)) isearch--barrier)))
                  (goto-char (if isearch--forward (max last-other-end isearch--barrier) (min last-other-end isearch--barrier)))
                  (set! isearch--adjusted #t))))))))

(define (isearch--add string)
  (cond ((member string '("*" "?")) (isearch--fallback #f #f #f))
        ((equal? string "}") (isearch--fallback #t #t #f))
        ((equal? string "|") (isearch--fallback #t #f #t)))
  (set! isearch--string (string-append isearch--string string))
  (isearch--search-and-update))

(define (isearch--yank-string string)
  "Add STRING, taken from the buffer or the kill ring, to the search string: it is searched literally."
  (isearch--add (if isearch--regexp (regexp-quote string) string)))

(define (isearch--delete-char)
  (if (null? (cdr isearch--cmds))
      (ding)
      (isearch--pop-state)))

(define (isearch--yank-word)
  "Add the word after point (or after the current match) to the search string."
  (let ((text (save-excursion
                (if (and (not isearch--forward) isearch--other-end) (goto-char isearch--other-end))
                (let ((start (point)))
                  (forward-word 1)
                  (buffer-substring start (point))))))
    (set! isearch--yank-flag #t)
    (isearch--yank-string text)
    (set! isearch--yank-flag #f)))

(define (isearch--yank-internal jump)
  "Add the text from point (or from the current match, in a backward search) to where JUMP moves point."
  (let ((text (save-excursion
                (if (and (not isearch--forward) isearch--other-end) (goto-char isearch--other-end))
                (let ((start (point)))
                  (jump)
                  (buffer-substring start (point))))))
    (set! isearch--yank-flag #t)
    (isearch--yank-string text)
    (set! isearch--yank-flag #f)))

(define (isearch--yank-char)
  "Add the character after point to the search string (C-M-y)."
  (isearch--yank-internal (lambda () (forward-char 1))))

(define (isearch--word-or-symbol-char-p char)
  (and char (member (char-syntax char) '("w" "_" ?w ?_)) #t))

(define (isearch--yank-symbol-or-char)
  "Add the symbol after point, or the character if point is not in a symbol, to the search string (C-M-w)."
  (isearch--yank-internal
   (lambda ()
     (if (or (isearch--word-or-symbol-char-p (char-after (point)))
             (and (> (point) (point-min)) (isearch--word-or-symbol-char-p (char-after (- (point) 1)))))
         (begin (skip-syntax-forward "^w_") (skip-syntax-forward "w_"))
         (forward-char 1)))))

(define (isearch--yank-kill)
  "Add the last kill to the search string (C-y)."
  (isearch--yank-string (current-kill 0)))

(define (isearch--yank-pop yanked)
  "Replace the text that C-y or M-y added by the next older kill (M-y).
If YANKED is false, the last key did not yank, and M-y adds the last kill like C-y."
  (if yanked
      (begin
        (isearch--delete-char)
        (isearch--yank-string (current-kill 1)))
      (isearch--yank-kill)))

(define (isearch--yank-until-char)
  "Add the text from point (or the end of the match) up to a character that is read (C-M-z)."
  (let* ((key (read-key "Yank until character: "))
         (char (cond ((member key '("SPC" "Space")) " ")
                     ((equal? key "Enter") "\n")
                     (else key))))
    (isearch--yank-internal
     (lambda ()
       (search-forward char)
       (backward-char 1)))))

(define (isearch--del-char)
  "Delete the last character of the search string and search again (C-M-d)."
  (when (> (string-length isearch--string) 0)
    (set! isearch--string (substring isearch--string 0 (- (string-length isearch--string) 1)))
    (set! isearch--success #t)
    (isearch--search-and-update)))

(define (isearch--occur)
  "Exit the search and run `occur' on the search string (M-s o)."
  (let ((string isearch--string) (regexp isearch--regexp))
    (isearch--done #f)
    (occur (if regexp string (regexp-quote string)))))

(define (isearch--toggle-function function)
  "Toggle searching for whole words (M-s w) or symbols (M-s _): FUNCTION is `word' or `symbol'."
  (set! isearch--function (if (eq? isearch--function function) #f function))
  (set! isearch--regexp #f)
  (set! isearch--success #t))

(define (isearch--update-ring)
  (when (not (equal? isearch--string ""))
    (let ((ring (if isearch--regexp isearch-regexp-ring isearch-ring)))
      (let ((new (cons isearch--string (filter (lambda (s) (not (equal? s isearch--string))) ring))))
        (if isearch--regexp (set! isearch-regexp-ring new) (set! isearch-ring new))))))

(define (isearch--done nopush)
  (isearch--lazy-clear)
  (if (not nopush) (isearch--update-ring))
  (if (and (not (= (point) isearch--opoint)) (not (use-region-p)))
      (begin
        (push-mark isearch--opoint)
        (if (not executing-kbd-macro) (message "Mark saved where search started")))))

(define (isearch--exit)
  (if (equal? isearch--string "")
      ;; 空のまま終えると, 文字列を聞いて探す (nonincremental search)
      (let ((string (read-string "Search: ")))
        (when (not (equal? string ""))
          (goto-char isearch--opoint)
          (set! isearch--string string)
          (set! isearch--success #t)
          (isearch--search-and-update))
        (isearch--done #f))
      (isearch--done #f)))

(define (isearch--abort)
  (if (and isearch--success (not isearch--error))
      (begin
        (goto-char isearch--opoint)
        (signal 'quit '()))
      (begin
        (let loop ()
          (when (and (not (null? (cdr isearch--cmds))) (or (not isearch--success) isearch--error))
            (isearch--pop-state)
            (loop)))
        'continue)))

(define (isearch--message-prefix)
  (let* ((prefix (string-append (if (not isearch--success) "failing " "")
                                (if (eq? isearch--adjusted #t) "pending " "")
                                (if isearch--wrapped "wrapped " "")
                                (if (and (not isearch--success) (not isearch--fold)) "case-sensitive " "")
                                (if isearch-multi-files "multi-file " "")
                                (if isearch--regexp "regexp " "")
                                (cond ((eq? isearch--function 'symbol) "symbol ") ((eq? isearch--function 'word) "word ") (else ""))
                                "I-search" (if isearch--forward "" " backward") ": "))
         (head (string-upcase (substring prefix 0 1))))
    (string-append head (substring prefix 1 (string-length prefix)))))

(define (isearch--prompt)
  (string-append (isearch--count) (isearch--message-prefix) isearch--string
                 (if isearch--error (string-append " [" isearch--error "]") "")))

;;; 文字を直す, 履歴

(define (isearch--ring)
  (if isearch--regexp isearch-regexp-ring isearch-ring))

(define (isearch--ring-adjust1 advance)
  "Set the search string to the next (ADVANCE) or the previous element of the search ring."
  (let ((ring (isearch--ring)))
    (when (pair? ring)
      (set! isearch--ring-pointer
            (modulo (+ (or isearch--ring-pointer (if advance 0 -1)) (if advance -1 1)) (length ring)))
      (set! isearch--string (list-ref ring isearch--ring-pointer)))))

(define (isearch--edit-string)
  "Edit the search string in the minibuffer, and search again with it (Emacs's `isearch-edit-string').
The search resumes from the start (or the end, searching backward) of the current match.
DEL after that goes back to the state before the edit."
  (let ((old-point (point))
        (old-other-end isearch--other-end)
        (saved (isearch--get-state))
        (new (condition-case e
                 (read-string (isearch--message-prefix) isearch--string
                              (list (if isearch--regexp 'isearch-regexp-ring 'isearch-ring)
                                    (+ 1 (or isearch--ring-pointer -1))))
               (quit #f))))
    (if (not new)
        (isearch--abort)
        (begin
          ;; Emacs は, 文字を直すあいだ, isearch を終える (マークを置き, 知らせない)
          (if (and (not (= (point) isearch--opoint)) (not (use-region-p))) (push-mark isearch--opoint))
          (isearch--set-state saved)
          (set! isearch--string new)
          (if (and old-other-end (= old-point (point))) (goto-char old-other-end))
          ;; 空なら, 履歴の最初を使う
          (when (equal? isearch--string "")
            (set! isearch--string (if (pair? (isearch--ring)) (car (isearch--ring)) ""))
            (isearch--ring-adjust1 #f))
          (isearch--search)
          (if (not (equal? (car isearch--cmds) (isearch--get-state))) (isearch--push-state))
          'continue))))

(define (isearch--ring-adjust advance)
  "Edit the next (ADVANCE) or the previous search string of the ring (`search-ring-update' is nil)."
  (isearch--ring-adjust1 advance)
  (isearch--edit-string))

(define (isearch--printing-key key)
  "Return the string to add to the search string for KEY, or #f if KEY is not a printing key."
  (cond ((equal? key "Tab") "\t")
        ((= (string-length key) 1) key)
        (else #f)))

(define (isearch--query-replace regexp)
  "Exit the search and run `query-replace' (or `query-replace-regexp' if REGEXP) with the search string as the string to replace.
Like Emacs, the replacement goes forward from point, also after a backward search."
  (let ((from isearch--string)
        (start (and isearch--forward isearch--other-end))
        (delimited (and isearch--function #t)))
    (isearch--done #f)
    (deactivate-mark)
    (when start (goto-char start))
    (let ((to (read-string (format (if regexp "Query replace regexp %s with: " "Query replace %s with: ") from))))
      (perform-replace from (query-replace-compile-replacement to regexp) #t regexp delimited
                       (if (use-region-p) (region-beginning) #f) (if (use-region-p) (region-end) #f) #f))))

(define (isearch-mode forward regexp function . initial)
  "Search incrementally.  FORWARD is the direction, REGEXP #t for a regexp search, FUNCTION #f, `word' or `symbol'.
INITIAL is (STRING GOTO ERROR): the initial search string, a position to move to, and an error to show.
The keys: C-s and C-r repeat the search forward or backward, DEL deletes the last character,
C-w adds the word at point, C-q quotes the next key, M-r toggles the regexp mode, M-c toggles case folding,
M-e edits the search string in the minibuffer, M-p and M-n edit the previous or next search string,
M-% and C-M-% exit and run query-replace (or query-replace-regexp) on the search string,
C-y adds the last kill, M-y replaces it by an older kill, C-M-z adds the text up to a character,
C-M-w adds the symbol (or the character) at point, C-M-y adds the character at point,
C-M-d deletes the last character and searches again, M-s o runs occur on the search string, M-s c toggles case folding,
M-s w and M-s _ toggle searching for whole words and symbols, M-s i is accepted and changes nothing,
M-s SPC toggles matching any white space for a space,
RET exits, C-g backs up to the last match or, if it was found, cancels the search.
Another key exits the search, and is ignored."
  (set! isearch--forward forward)
  (set! isearch--regexp regexp)
  (set! isearch--function function)
  (set! isearch--string "")
  (set! isearch--fold (if case-fold-search #t #f))
  (set! isearch--cmds '())
  (set! isearch--ring-pointer #f)
  (set! isearch--success #t)
  (set! isearch--wrapped #f)
  (set! isearch--barrier (point))
  (set! isearch--adjusted #f)
  (set! isearch--yank-flag #f)
  (set! isearch--error #f)
  (set! isearch--other-end #f)
  (set! isearch--just-started #t)
  (set! isearch--opoint (point))
  (isearch--push-state)
  (if (and (pair? initial) (pair? (cdr initial)) (cadr initial)) (goto-char (cadr initial)))
  (if (and (pair? initial) (pair? (cdr initial)) (pair? (cddr initial)) (caddr initial))
      (begin
        (set! isearch--error (caddr initial))
        (isearch--push-state)))
  (if (and (pair? initial) (car initial)) (isearch--add (car initial)))
  ;; C-g や誤りで抜けても, 強調を残さない
  (unwind-protect
      (let loop ((yanked #f))
        (isearch--lazy-update)
        (let ((key (read-key (isearch--prompt) #t)))
          (cond ((equal? key "C-y") (isearch--yank-kill) (loop #t))
                ((equal? key "M-y") (isearch--yank-pop yanked) (loop #t))
                ((equal? key "C-M-z") (isearch--yank-until-char) (loop #f))
                ((equal? key "C-s") (isearch--repeat #t) (loop #f))
                ((equal? key "C-r") (isearch--repeat #f) (loop #f))
                ((member key '("Backspace" "Delete")) (isearch--delete-char) (loop #f))
                ((equal? key "Enter") (isearch--exit))
                ((equal? key "C-g") (if (eq? (isearch--abort) 'continue) (loop #f)))
                ((equal? key "C-w") (isearch--yank-word) (loop #f))
                ((equal? key "C-q") (isearch--add (read-key "Quote: ")) (loop #f))
                ((equal? key "C-M-y") (isearch--yank-char) (loop #f))
                ((equal? key "C-M-w") (isearch--yank-symbol-or-char) (loop #f))
                ((equal? key "C-M-d") (isearch--del-char) (loop #f))
                ((equal? key "M-s")
                 (let ((next (read-key "M-s ")))
                   (cond ((equal? next "o") (isearch--occur))
                         ((equal? next " ")
                          (set! isearch--lax (not isearch--lax))
                          (set! isearch--success #t)
                          (loop #f))
                         ((member next '("w" "_"))
                          (isearch--toggle-function (if (equal? next "w") 'word 'symbol))
                          (loop #f))
                         ((equal? next "i") (loop #f))
                         ((equal? next "c")
                          (set! isearch--fold (if isearch--fold #f 'yes))
                          (set! isearch--success #t)
                          (loop #f))
                         (else (isearch--done #f)))))
                ((equal? key "M-r")
                 (set! isearch--regexp (not isearch--regexp))
                 (if isearch--regexp (set! isearch--function #f))
                 (set! isearch--success #t)
                 (loop #f))
                ((equal? key "M-%") (isearch--query-replace isearch--regexp))
                ((equal? key "C-M-%") (isearch--query-replace #t))
                ((equal? key "M-e") (if (eq? (isearch--edit-string) 'continue) (loop #f)))
                ((equal? key "M-n") (if (eq? (isearch--ring-adjust #t) 'continue) (loop #f)))
                ((equal? key "M-p") (if (eq? (isearch--ring-adjust #f) 'continue) (loop #f)))
                ((equal? key "M-c")
                 (set! isearch--fold (if isearch--fold #f 'yes))
                 (set! isearch--success #t)
                 (loop #f))
                ((isearch--printing-key key)
                 ;; バッチモードでは, 文字を打つたびに, 探す前の状態で, 文字列を知らせる (Emacs と同じ)
                 (if noninteractive (message "%s" (string-append (isearch--prompt) (isearch--printing-key key))))
                 (isearch--add (isearch--printing-key key))
                 (loop #f))
                (else (isearch--done #f)))))
    (isearch--lazy-clear)))

(define-command (isearch-forward . args)
  "Do incremental search forward.  With a prefix argument, do a regexp search.
ARGS is optionally the regexp."
  (isearch-mode #t (if (null? args) (and (current-prefix-arg) #t) (car args)) #f))

(define-command (isearch-backward . args)
  "Do incremental search backward.  With a prefix argument, do a regexp search.
ARGS is optionally the regexp."
  (isearch-mode #f (if (null? args) (and (current-prefix-arg) #t) (car args)) #f))

(define-command (isearch-forward-regexp . args)
  "Do incremental search forward for a regexp.
ARGS is ignored."
  (isearch-mode #t #t #f))

(define-command (isearch-backward-regexp . args)
  "Do incremental search backward for a regexp.
ARGS is ignored."
  (isearch-mode #f #t #f))

(define-command (isearch-forward-word . args)
  "Do incremental search forward for a sequence of words, ignoring punctuation.
ARGS is ignored."
  (isearch-mode #t #f 'word))

(define-command (isearch-forward-symbol . args)
  "Do incremental search forward for a symbol.
ARGS is ignored."
  (isearch-mode #t #f 'symbol))

(define isearch-forward-thing-at-point-things '(region url symbol sexp)
  "A list of things to try to get the \"thing\" at point, for isearch-forward-thing-at-point.
(Emacs names this variable isearch-forward-thing-at-point too, but here a name is one binding).
Each element is `region', `url', `symbol' or `sexp'.")

(define (isearch--bounds-of-thing begin-op end-op)
  "Return (START END), the thing at point found with BEGIN-OP and END-OP, or #f."
  (let ((orig (point)))
    (condition-case e
        (save-excursion
          ;; A buffer with nothing but white space has no thing.
          (goto-char (point-min))
          (if (not (re-search-forward "[^\t\n ]" #f #t)) (error "No thing"))
          (goto-char orig)
          (end-op)
          (begin-op)
          (let ((beg (point)))
            (if (<= beg orig)
                ;; Moving back reached the point; find the real end that goes with BEG.
                (let ((real-end (begin (end-op) (point))))
                  (if (and (<= orig real-end) (< beg real-end)) (list beg real-end) #f))
                ;; Try again, moving backward first, to find a thing that ends at the point.
                (begin
                  (goto-char orig)
                  (begin-op)
                  (end-op)
                  (let* ((end (point))
                         (real-beg (begin (begin-op) (point))))
                    (if (and (<= real-beg orig) (<= orig end) (< real-beg end)) (list real-beg end) #f))))))
      (error #f))))

(define (isearch--symbol-end)
  "Move point to the end of the next symbol, or to the end of the buffer."
  (re-search-forward "\\(\\sw\\|\\s_\\)+" #f 'move))

(define (isearch--symbol-beginning)
  "Move point to the beginning of the current symbol."
  (re-search-backward "\\(\\sw\\|\\s_\\)+")
  (skip-syntax-backward "w_"))

(define (isearch--sexp-end)
  "Move point to the end of the next sexp, or stay at a scan error.
Emacs compares the syntax descriptor of the char after point with a char here, so it always moves by sexp."
  (condition-case e (forward-sexp 1) (error #f)))

(define (isearch--sexp-beginning)
  "Move point to the beginning of the current sexp."
  (let ((syntax (char-syntax (char-before))))
    (if (or (equal? syntax "(") (and (equal? syntax "\"") (list-ref (syntax-ppss) 3)))
        (forward-char -1)
        (forward-sexp -1))))

(define (isearch--thing-bounds thing)
  "Return (START END) for THING (`region', `url', `symbol' or `sexp') at point, or #f."
  (cond ((eq? thing 'region) (and (use-region-p) (list (region-beginning) (region-end))))
        ((eq? thing 'symbol) (isearch--bounds-of-thing isearch--symbol-beginning isearch--symbol-end))
        ((eq? thing 'sexp) (isearch--bounds-of-thing isearch--sexp-beginning isearch--sexp-end))
        (else #f)))

(define-command (isearch-forward-thing-at-point . args)
  "Do incremental search forward for the \"thing\" found near point.
Like ordinary incremental search except that the \"thing\" found at point
is added to the search string initially.  The variable isearch-forward-thing-at-point-things
lists the things to try; with `region' in the list and the region active, the region is used.
ARGS is ignored."
  (let ((bounds (let loop ((things isearch-forward-thing-at-point-things))
                  (and (pair? things) (or (isearch--thing-bounds (car things)) (loop (cdr things)))))))
    (if bounds
        (let ((text (buffer-substring (car bounds) (cadr bounds)))
              (goto (and (< (car bounds) (point)) (car bounds))))
          (when (use-region-p) (deactivate-mark))
          (isearch-mode #t #f #f text goto))
        (isearch-mode #t #f #f #f #f "No thing at point"))))

(define-command (isearch-forward-symbol-at-point . args)
  "Do incremental search forward for a symbol found near point.
Like ordinary incremental search except that the symbol found at point
is added to the search string initially, as a symbol search.
ARGS is ignored."
  (let ((bounds (isearch--thing-bounds 'symbol)))
    (if bounds
        (isearch-mode #t #f 'symbol (buffer-substring (car bounds) (cadr bounds))
                      (and (< (car bounds) (point)) (car bounds)))
        (isearch-mode #t #f 'symbol #f #f "No symbol at point"))))

(provide 'isearch)

;;; isearch.scm ends here

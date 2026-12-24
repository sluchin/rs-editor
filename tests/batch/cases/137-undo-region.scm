;;; リージョンの中だけの undo
(define (show label)
  (princ (format "%s %S %d\n" label (buffer-string) (point))))

(define (change . forms)
  (for-each (lambda (form) (undo-boundary) (form)) forms)
  (undo-boundary))

(define (region from to)
  (goto-char to)
  (push-mark from #t #t))

(define (try label . options)
  (set! last-command (if (and (pair? options) (car options)) 'undo #f))
  (undo-boundary)
  (condition-case err
      (begin (undo (and (pair? options) (pair? (cdr options)) (cadr options))) (show label))
    (error (princ (format "%s %s\n" label (error-message-string err))))))

(define (with-test text body)
  (with-current-buffer (generate-new-buffer "t")
    (insert text)
    (buffer-enable-undo)
    (set-buffer-undo-list '())
    (body)))

;; 後ろの行の変更を残して, 前の行の変更だけを戻す
(with-test "aaa\nbbb\nccc\n"
 (lambda ()
  (change (lambda () (goto-char 1) (insert "X"))
          (lambda () (goto-char 2) (insert "-12-"))
          (lambda () (goto-char 14) (insert "YY")))
  (region 1 9)
  (try "a1")
  (region 1 (point))
  (try "a2" #t)
  (try "a3" #t)
  (try "a4" #t)))

;; 前の行の変更で位置がずれた, 後ろの行の変更を戻す
(with-test "aaa\nbbb\nccc\n"
 (lambda ()
  (change (lambda () (goto-char 10) (insert "Z"))
          (lambda () (goto-char 1) (insert "longer "))
          (lambda () (delete-region 8 10)))
  (region 10 (point-max))
  (try "b1")))

;; 消した文字を戻す. 範囲の外で消した文字の分も位置を直す
(with-test "one two three four\n"
 (lambda ()
  (change (lambda () (delete-region 9 15))
          (lambda () (delete-region 1 5)))
  (region 1 (point-max))
  (deactivate-mark)
  (region 4 8)
  (try "c1")))

;; 範囲の端をまたぐ変更は戻さない
(with-test "abcdef\n"
 (lambda ()
  (change (lambda () (goto-char 3) (insert "123")))
  (region 4 8)
  (try "d1")))

;; C-u だけでも, 範囲の中を戻す (マークは非アクティブ)
(with-test "aaa\nbbb\n"
 (lambda ()
  (change (lambda () (goto-char 1) (insert "P"))
          (lambda () (goto-char 6) (insert "Q")))
  (region 1 4)
  (deactivate-mark)
  (try "e1" #f (list 4))))

;; 範囲の中の undo の後に, 全体の undo でやり直す
(with-test "aaa\nbbb\n"
 (lambda ()
  (change (lambda () (goto-char 1) (insert "P"))
          (lambda () (goto-char 6) (insert "Q")))
  (region 1 4)
  (try "f1")
  (deactivate-mark)
  (try "f2")
  (try "f3" #t)))

;; undo-redo
(with-test "aaa\nbbb\n"
 (lambda ()
  (change (lambda () (goto-char 1) (insert "P"))
          (lambda () (goto-char 6) (insert "Q")))
  (region 1 4)
  (try "g1")
  (undo-boundary)
  (undo-redo)
  (show "g2")))

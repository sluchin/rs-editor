;;; リージョンの中だけの undo
(transient-mark-mode 1)

(defun show (label)
  (princ (format "%s %S %d\n" label (buffer-string) (point))))

(defun change (&rest forms)
  (dolist (form forms)
    (undo-boundary)
    (eval form))
  (undo-boundary))

(defun region (from to)
  (goto-char to)
  (push-mark from t t))

(defun try (label &optional again arg)
  (setq last-command (if again 'undo nil))
  (undo-boundary)
  (condition-case err
      (progn (undo arg) (show label))
    (error (princ (format "%s %s\n" label (error-message-string err))))))

(defmacro with-test (text &rest body)
  `(with-current-buffer (generate-new-buffer "t")
     (insert ,text)
     (buffer-enable-undo)
     (setq buffer-undo-list nil)
     ,@body))

;; 後ろの行の変更を残して, 前の行の変更だけを戻す
(with-test "aaa\nbbb\nccc\n"
  (change '(progn (goto-char 1) (insert "X"))
          '(progn (goto-char 2) (insert "-12-"))
          '(progn (goto-char 14) (insert "YY")))
  (region 1 9)
  (try "a1")
  (region 1 (point))
  (try "a2" t)
  (try "a3" t)
  (try "a4" t))

;; 前の行の変更で位置がずれた, 後ろの行の変更を戻す
(with-test "aaa\nbbb\nccc\n"
  (change '(progn (goto-char 10) (insert "Z"))
          '(progn (goto-char 1) (insert "longer "))
          '(delete-region 8 10))
  (region 10 (point-max))
  (try "b1"))

;; 消した文字を戻す. 範囲の外で消した文字の分も位置を直す
(with-test "one two three four\n"
  (change '(delete-region 9 15)
          '(delete-region 1 5))
  (region 1 (point-max))
  (deactivate-mark)
  (region 4 8)
  (try "c1"))

;; 範囲の端をまたぐ変更は戻さない
(with-test "abcdef\n"
  (change '(progn (goto-char 3) (insert "123")))
  (region 4 8)
  (try "d1"))

;; C-u だけでも, 範囲の中を戻す (マークは非アクティブ)
(with-test "aaa\nbbb\n"
  (change '(progn (goto-char 1) (insert "P"))
          '(progn (goto-char 6) (insert "Q")))
  (region 1 4)
  (deactivate-mark)
  (try "e1" nil '(4)))

;; 範囲の中の undo の後に, 全体の undo でやり直す
(with-test "aaa\nbbb\n"
  (change '(progn (goto-char 1) (insert "P"))
          '(progn (goto-char 6) (insert "Q")))
  (region 1 4)
  (try "f1")
  (deactivate-mark)
  (try "f2")
  (try "f3" t))

;; undo-redo
(with-test "aaa\nbbb\n"
  (change '(progn (goto-char 1) (insert "P"))
          '(progn (goto-char 6) (insert "Q")))
  (region 1 4)
  (try "g1")
  (undo-boundary)
  (undo-redo)
  (show "g2"))

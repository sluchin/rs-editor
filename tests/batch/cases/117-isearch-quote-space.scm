(define (try keys) (condition-case e (execute-kbd-macro (kbd keys)) (error (princ (format "error %s\n" (error-message-string e))))))
(switch-to-buffer "t")
(insert "a  b a b a\tb\n")
(for-each (lambda (k) (goto-char 1) (try k) (princ (format "%s -> pt=%d\n" k (point)))) '("C-s a SPC b RET" "C-s a C-q SPC b RET" "C-s a C-q SPC b C-s RET" "C-s a SPC b C-s C-s RET" "C-s a C-q SPC RET" "C-s a C-q SPC C-q SPC RET" "C-s a SPC C-q SPC b RET" "C-M-s a C-q SPC b RET" "C-s C-q SPC b RET"))

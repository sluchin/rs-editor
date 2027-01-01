;; mark-even-if-inactive: マークを使わない状態で, リージョンを使うコマンド
(define (try f)
  (condition-case e
      (begin (f) (princ (format "%S\n" (buffer-string))))
    (error (princ (format "%S / %s / %S\n" e (error-message-string e) (buffer-string))))))
(switch-to-buffer (get-buffer-create "t"))
(insert "abc")
(push-mark 1 #t)
(insert "def")
(set! mark-even-if-inactive #f)
(try (lambda () (call-interactively 'kill-region)))
(try (lambda () (call-interactively 'kill-ring-save)))
(try (lambda () (region-beginning)))
(try (lambda () (region-end)))
(push-mark 1 #t #t)
(try (lambda () (call-interactively 'kill-region)))
(insert "xyz")
(push-mark 1 #t)
(set! mark-even-if-inactive #t)
(try (lambda () (call-interactively 'kill-region)))
(erase-buffer)
;; リージョンを使う, ほかのコマンド
(emacs-lisp-mode)
(set! disabled-command-function #f)
(set! mark-even-if-inactive #f)
(for-each
  (lambda (command)
    (erase-buffer)
    (insert "b\na\n")
    (push-mark 1 #t)
    (deactivate-mark)
    (princ (format "%s: " command))
    (try (lambda () (call-interactively command))))
  '(comment-or-uncomment-region comment-region uncomment-region upcase-region
    downcase-region capitalize-region indent-region fill-region
    sort-lines reverse-region count-words-region
    narrow-to-region exchange-point-and-mark))
(erase-buffer)

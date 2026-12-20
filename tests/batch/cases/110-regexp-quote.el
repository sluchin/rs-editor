(dolist (s '("(foo)" "a|b{2}+?" ".*[]^$\\" "plain text" "" "日本語.txt" "a-b#c&d"))
  (princ (format "%S -> %S\n" s (regexp-quote s))))
(princ (format "%S\n" (with-temp-buffer (insert "f(x) = (y)") (goto-char (point-min)) (list (re-search-forward (regexp-quote "(x)") nil t) (re-search-forward (regexp-quote "(y)") nil t)))))

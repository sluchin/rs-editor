;;; test_completions.scm --- *Completions* の候補の並べ方のテスト (ERT) -*- scheme -*-

;; `completion--layout' が, Emacs 30 の `completion--insert-horizontal' (`emacs -Q --batch' で, 80 桁) と同じ並べ方をすることを確かめる.
;; 期待値は, Emacs で `completion--insert-strings' の結果の行を, " \t" で分けて作った.

(load "minibuffer.scm")

(define (rows-of items width)
  "Return the items of `completion--layout' grouped by line.
ITEMS is the list of candidates.
WIDTH is the width of the window in columns."
  (let ((cells (cadr (completion--layout items width))))
    (let loop ((rest cells) (row 0) (current '()) (rows '()))
      (cond ((null? rest) (reverse (cons (reverse current) rows)))
            ((= (car (car rest)) row)
             (loop (cdr rest) row (cons (caddr (car rest)) current) rows))
            (else (loop rest (+ row 1) '() (cons (reverse current) rows)))))))

(ert-deftest completions-layout-fills-rows-like-emacs ()
  (should (equal (rows-of '("item-29" "item-28" "item-27" "item-26" "item-25" "item-24" "item-23" "item-22" "item-21" "item-20" "item-19" "item-18" "item-17" "item-16" "item-15" "item-14" "item-13" "item-12" "item-11" "item-10" "item-09" "item-08" "item-07" "item-06" "item-05" "item-04" "item-03" "item-02" "item-01" "item-00") 80) '(("item-29" "item-28" "item-27" "item-26" "item-25" "item-24" "item-23" "item-22") ("item-21" "item-20" "item-19" "item-18" "item-17" "item-16" "item-15" "item-14") ("item-13" "item-12" "item-11" "item-10" "item-09" "item-08" "item-07" "item-06") ("item-05" "item-04" "item-03" "item-02" "item-01" "item-00"))))
  (should (equal (rows-of '("kill-line" "kill-word" "kill-region" "kill-buffer" "kill-sexp" "kill-ring-save" "kill-emacs") 80) '(("kill-line" "kill-word" "kill-region") ("kill-buffer" "kill-sexp" "kill-ring-save") ("kill-emacs"))))
  (should (equal (rows-of '("日本語.txt" "a" "bb" "ccc" "dddd" "eeeee") 80) '(("日本語.txt" "a" "bb") ("ccc" "dddd" "eeeee"))))
  (should (equal (rows-of '("only" "two") 80) '(("only") ("two"))))
  (should (equal (rows-of '("single") 80) '(("single")))))

(ert-deftest completions-layout-uses-one-column-for-long-names ()
  (let ((items '("../" "./" ".cargo/" ".claude/" ".git/" ".gitattributes" ".github/" ".gitignore" "Cargo.lock" "Cargo.toml" "LICENSE" "README.md" "TODO.md" "core/" "coverage/" "default_16940093597797153179_0_1083132.profraw" "default_3388102463545442620_0_1084033.profraw")))
    (should (equal (rows-of items 80) (map list items)))))

(ert-deftest completions-layout-keeps-wide-items-in-columns ()
  (should (equal (rows-of '("xxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx") 80) '(("xxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxx") ("xxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxx") ("xxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxx") ("xxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxx") ("xxxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxxx") ("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx" "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")))))

(ert-deftest completions-layout-pads-to-columns ()
  (let* ((layout (completion--layout '("aaaa" "bbbb" "cccc" "dddd") 80))
         (pad (completion--spaces 35)))
    (should (equal (car layout)
                   (list (string-append "aaaa" pad "bbbb") (string-append "cccc" pad "dddd"))))
    (should (equal (cadr layout)
                   (list (list 0 "" "aaaa") (list 0 (string-append "aaaa" pad) "bbbb")
                         (list 1 "" "cccc") (list 1 (string-append "cccc" pad) "dddd"))))))

(ert-deftest completions-layout-depends-on-the-width ()
  (should (equal (rows-of '("aaaa" "bbbb" "cccc" "dddd") 80) '(("aaaa" "bbbb") ("cccc" "dddd"))))
  (should (equal (rows-of '("aaaa" "bbbb" "cccc" "dddd") 8) '(("aaaa") ("bbbb") ("cccc") ("dddd")))))

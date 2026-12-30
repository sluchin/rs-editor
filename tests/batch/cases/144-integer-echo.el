(dolist (n '(0 1 7 8 9 10 13 26 27 28 29 30 31 32 33 34 35 39 40 41 46 59 63 65 91 92 93 96 123 124 126 127 128 1000 -1 -7)) (princ (format "%d: %d%s\n" n n (eval-expression-print-format n))))

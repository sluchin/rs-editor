;;; calc.scm --- the desk calculator -*- scheme -*-

;; Emacs の calc.el のうち, RPN のスタックと, 式の入力. 計算は `calc-eval` (`scheme/src/calc.rs`) で, 分数, 変数の
;; ある式, ベクトル, 微分と展開, 単位の変換も扱う. 軌跡 (trail) は `t d` で出す.

(define calc--stack '()
  "The values on the Calculator stack, the top first, as strings.")

(define calc--undo '()
  "The stacks to go back to by `calc-undo'.")

(define calc--redo '()
  "The stacks to go forward to by `calc-redo'.")

(define calc--buffer #f
  "The buffer Calc was called from, where `calc-copy-to-buffer' inserts.")

(define calc--window-height 8
  "The total height of the window `calc' splits off.")

(define calc--keys
  '(("RET" calc-enter) ("SPC" calc-enter) ("DEL" calc-pop) ("TAB" calc-roll-down)
    ("M-TAB" calc-roll-up) ("C-M-i" calc-roll-up)
    ("+" calc-plus) ("-" calc-minus) ("*" calc-times) ("/" calc-divide) ("^" calc-power)
    ("%" calc-mod) ("\\" calc-idiv) ("!" calc-factorial) ("&" calc-inv) ("n" calc-change-sign)
    ("A" calc-abs) ("Q" calc-sqrt) ("F" calc-floor) ("R" calc-round) ("L" calc-ln) ("E" calc-exp)
    ("S" calc-sin) ("C" calc-cos) ("T" calc-tan) ("P" calc-pi)
    ("U" calc-undo) ("D" calc-redo) ("'" calc-algebraic-entry) ("y" calc-copy-to-buffer)
    ("q" calc-quit) ("?" calc-help) ("h" calc-help)
    ("a d" calc-derivative) ("a x" calc-expand-formula) ("a s" calc-simplify)
    ("u c" calc-convert-units) ("u s" calc-simplify-units) ("u t" calc-convert-temperature)
    ("u +" calc-vector-sum) ("u #" calc-vector-count) ("u M" calc-vector-mean)
    ("u X" calc-vector-max) ("u N" calc-vector-min)
    ("v p" calc-pack) ("v u" calc-unpack) ("|" calc-concat)
    ("m f" calc-frac-mode) ("c f" calc-float) ("c F" calc-fraction) ("t d" calc-trail-display)
    (":" calc-digit-start)
    ("0" calc-digit-start) ("1" calc-digit-start) ("2" calc-digit-start) ("3" calc-digit-start)
    ("4" calc-digit-start) ("5" calc-digit-start) ("6" calc-digit-start) ("7" calc-digit-start)
    ("8" calc-digit-start) ("9" calc-digit-start) ("." calc-digit-start) ("_" calc-digit-start)))

(define calc--fractions #f
  "Non-#f while a quotient of integers is kept as a fraction (`calc-frac-mode').")

(define calc--trail '()
  "The values that were computed, the newest first.")

(define (calc--eval expression)
  "Return the value of EXPRESSION in the present mode."
  (calc-eval expression calc--fractions))

(define (calc--line level value)
  (let ((label (string-append (number->string level) ":")))
    (string-append label (if (< level 10) "  " " ") value "\n")))

(define (calc--render)
  "Write the stack in *Calculator*, the top at the bottom."
  (with-current-buffer "*Calculator*"
    (set-buffer-read-only #f)
    (delete-region (point-min) (point-max))
    (let loop ((values (reverse calc--stack)) (level (length calc--stack)))
      (unless (null? values)
        (insert (calc--line level (car values)))
        (loop (cdr values) (- level 1))))
    (insert "    .")
    (set-buffer-modified-p #f)
    (set-buffer-read-only #t)))

(define (calc--render-trail)
  "Write the values of the trail in *Calc Trail*, the newest at the bottom."
  (with-current-buffer "*Calc Trail*"
    (set-buffer-read-only #f)
    (erase-buffer)
    (for-each (lambda (value) (insert value "\n")) (reverse calc--trail))
    (set-buffer-modified-p #f)
    (set-buffer-read-only #t)))

(define (calc--record value)
  "Add VALUE to the trail, and return it."
  (set! calc--trail (cons value calc--trail))
  (if (get-buffer "*Calc Trail*") (calc--render-trail))
  value)

(define (calc--commit stack)
  "Make STACK the stack, remembering the old one for `calc-undo'."
  (set! calc--undo (cons calc--stack calc--undo))
  (set! calc--redo '())
  (set! calc--stack stack)
  (calc--render))

(define (calc--need count)
  (when (< (length calc--stack) count) (user-error "Too few elements on stack")))

(define (calc--push expression)
  (calc--commit (cons (calc--record (calc--eval expression)) calc--stack)))

(define (calc--unary prefix suffix)
  "Replace the top of the stack with the value of PREFIX, the top and SUFFIX."
  (calc--need 1)
  (calc--commit (cons (calc--record (calc--eval (string-append prefix (car calc--stack) suffix)))
                      (cdr calc--stack))))

(define (calc--function name)
  (calc--unary (string-append name "(") ")"))

(define (calc--binary operator)
  "Replace the two values at the top of the stack with the value of OPERATOR applied to them."
  (calc--need 2)
  (calc--commit
   (cons (calc--record
          (calc--eval (string-append "(" (cadr calc--stack) ")" operator "(" (car calc--stack) ")")))
         (cddr calc--stack))))

(define-command (calc-plus) "Add the two values at the top of the stack." (calc--binary "+"))
(define-command (calc-minus) "Subtract the top of the stack from the value below it." (calc--binary "-"))
(define-command (calc-times) "Multiply the two values at the top of the stack." (calc--binary "*"))
(define-command (calc-divide) "Divide the second value of the stack by the top." (calc--binary "/"))
(define-command (calc-power) "Raise the second value of the stack to the power of the top." (calc--binary "^"))
(define-command (calc-mod) "Take the second value of the stack modulo the top." (calc--binary "%"))
(define-command (calc-idiv) "Divide the second value of the stack by the top, rounding down." (calc--binary "\\"))
(define-command (calc-factorial) "Replace the top of the stack with its factorial." (calc--unary "(" ")!"))
(define-command (calc-inv) "Replace the top of the stack with its reciprocal." (calc--unary "1/(" ")"))
(define-command (calc-change-sign) "Negate the top of the stack." (calc--unary "-(" ")"))
(define-command (calc-abs) "Replace the top of the stack with its absolute value." (calc--function "abs"))
(define-command (calc-sqrt) "Replace the top of the stack with its square root." (calc--function "sqrt"))
(define-command (calc-floor) "Round the top of the stack down to an integer." (calc--function "floor"))
(define-command (calc-round) "Round the top of the stack to the nearest integer." (calc--function "round"))
(define-command (calc-ln) "Replace the top of the stack with its natural logarithm." (calc--function "ln"))
(define-command (calc-exp) "Raise e to the power of the top of the stack." (calc--function "exp"))
(define-command (calc-sin) "Replace the top of the stack with its sine (degrees)." (calc--function "sin"))
(define-command (calc-cos) "Replace the top of the stack with its cosine (degrees)." (calc--function "cos"))
(define-command (calc-tan) "Replace the top of the stack with its tangent (degrees)." (calc--function "tan"))
(define-command (calc-pi) "Push pi on the stack." (calc--push "pi"))

(define-command (calc-derivative)
  "Replace the top of the stack with its derivative with respect to a variable."
  (calc--need 1)
  (let ((variable (read-string "Differentiate with respect to variable: ")))
    (calc--unary "deriv(" (string-append ", " variable ")"))))

(define-command (calc-expand-formula)
  "Multiply out the products and the powers of the top of the stack."
  (calc--function "expand"))

(define-command (calc-simplify)
  "Simplify the top of the stack."
  (calc--function "simplify"))

(define-command (calc-simplify-units)
  "Collect the units of the top of the stack."
  (calc--function "usimplify"))

(define-command (calc-convert-units)
  "Convert the top of the stack to other units, read in the echo area."
  (calc--need 1)
  (let ((units (read-string "New units: ")))
    (calc--unary "uconvert(" (string-append ", " units ")"))))

(define-command (calc-convert-temperature)
  "Convert the temperature at the top of the stack to degC, degF or K."
  (calc--need 1)
  (let ((unit (read-string "New temperature units: ")))
    (calc--unary "tconvert(" (string-append ", " unit ")"))))

(define-command (calc-vector-sum) "Add up the vector at the top of the stack." (calc--function "vsum"))
(define-command (calc-vector-count) "Count the elements of the vector at the top." (calc--function "vlen"))
(define-command (calc-vector-mean) "Take the mean of the vector at the top." (calc--function "vmean"))
(define-command (calc-vector-max) "Take the largest number of the vector at the top." (calc--function "vmax"))
(define-command (calc-vector-min) "Take the smallest number of the vector at the top." (calc--function "vmin"))

(define-command (calc-pack)
  "Make a vector of the values at the top of the stack, two or as many as the prefix argument says."
  (let ((count (if (current-prefix-arg) (prefix-numeric-value (current-prefix-arg)) 2)))
    (calc--need count)
    (let loop ((n count) (stack calc--stack) (items '()))
      (if (= n 0)
          (calc--commit
           (cons (calc--record (calc--eval (string-append "[" (string-join items ", ") "]"))) stack))
          (loop (- n 1) (cdr stack) (cons (car stack) items))))))

(define (calc--elements vector)
  "Return the elements of VECTOR, written as [a, b]; a comma inside parentheses or brackets does not split."
  (unless (string-prefix? "[" vector) (user-error "Not a vector"))
  (let loop ((i 1) (depth 0) (current "") (found '()))
    (if (>= i (- (string-length vector) 1))
        (reverse (if (equal? current "") found (cons current found)))
        (let ((c (substring vector i (+ i 1))))
          (if (and (= depth 0) (equal? c ","))
              (loop (+ i 2) depth "" (cons current found))
              (loop (+ i 1)
                    (+ depth (cond ((member c '("(" "[")) 1) ((member c '(")" "]")) -1) (else 0)))
                    (string-append current c)
                    found))))))

(define-command (calc-unpack)
  "Replace the vector at the top of the stack with its elements."
  (calc--need 1)
  (calc--commit (append (reverse (calc--elements (car calc--stack))) (cdr calc--stack))))

(define-command (calc-concat)
  "Join the two values at the top of the stack into one vector."
  (calc--need 2)
  (calc--commit
   (cons (calc--record
          (calc--eval (string-append "vconcat(" (cadr calc--stack) ", " (car calc--stack) ")")))
         (cddr calc--stack))))

(define-command (calc-frac-mode)
  "Toggle keeping a quotient of integers as a fraction, such as 1:3."
  (set! calc--fractions (not calc--fractions))
  (message (if calc--fractions "Fraction mode enabled" "Fraction mode disabled")))

(define-command (calc-float) "Turn the fraction at the top of the stack into a float." (calc--function "pfloat"))
(define-command (calc-fraction) "Turn the float at the top of the stack into a fraction." (calc--function "pfrac"))

(define-command (calc-trail-display)
  "Show the trail of the computed values in a window beside the Calculator, or close it."
  (if (get-buffer-window "*Calc Trail*")
      (delete-window (get-buffer-window "*Calc Trail*"))
      (let ((calculator (selected-window)))
        (get-buffer-create "*Calc Trail*")
        (calc--render-trail)
        (split-window 'right)
        (other-window 1)
        (switch-to-buffer "*Calc Trail*")
        (select-window calculator))))

(define-command (calc-enter)
  "Duplicate the top of the stack."
  (calc--need 1)
  (calc--commit (cons (car calc--stack) calc--stack)))

(define-command (calc-pop)
  "Remove the top of the stack."
  (calc--need 1)
  (calc--commit (cdr calc--stack)))

(define-command (calc-roll-down)
  "Exchange the two values at the top of the stack."
  (calc--need 2)
  (calc--commit (cons (cadr calc--stack) (cons (car calc--stack) (cddr calc--stack)))))

(define-command (calc-roll-up)
  "Move the third value of the stack to the top."
  (calc--need 3)
  (calc--commit (cons (caddr calc--stack)
                      (cons (car calc--stack)
                            (cons (cadr calc--stack) (cdr (cddr calc--stack)))))))

(define-command (calc-undo)
  "Undo the last change of the stack."
  (when (null? calc--undo) (user-error "No further undo information"))
  (set! calc--redo (cons calc--stack calc--redo))
  (set! calc--stack (car calc--undo))
  (set! calc--undo (cdr calc--undo))
  (calc--render))

(define-command (calc-redo)
  "Redo the change `calc-undo' took back."
  (when (null? calc--redo) (user-error "No further redo information"))
  (set! calc--undo (cons calc--stack calc--undo))
  (set! calc--stack (car calc--redo))
  (set! calc--redo (cdr calc--redo))
  (calc--render))

(define-command (calc-algebraic-entry)
  "Read an expression such as 2+3*4 and push its value."
  (calc--push (read-string "Algebraic: ")))

(define (calc--digit-p key)
  (and (= (string-length key) 1)
       (string-search key "0123456789.e:")
       #t))

(define (calc--sign text)
  "Toggle the minus sign of TEXT."
  (if (string-prefix? "-" text)
      (substring text 1 (string-length text))
      (string-append "-" text)))

(define-command (calc-digit-start)
  "Read a number in the echo area and push it.
An operator key ends the number and then runs; _ changes the sign."
  (let loop ((text "") (key (format "%s" last-command-event)))
    (define (next text) (loop text (read-key (string-append "Calc: " text))))
    (cond ((calc--digit-p key) (next (string-append text key)))
          ((equal? key "_") (next (calc--sign text)))
          ((equal? key "C-g") (signal 'quit '()))
          ((equal? key "Backspace")
           (if (> (string-length text) 0)
               (next (substring text 0 (- (string-length text) 1)))))
          (else
           (calc--push text)
           (message "")
           (unless (member key '("Enter" " "))
             (let ((binding (assoc (recursive-edit--key-name key) calc--keys)))
               (if binding
                   (command-execute (cadr binding))
                   (user-error "%s is undefined" key))))))))

(define-command (calc-copy-to-buffer)
  "Insert the top of the stack in the buffer Calc was called from."
  (calc--need 1)
  (unless (and calc--buffer (get-buffer calc--buffer)) (user-error "No buffer to copy to"))
  (with-current-buffer calc--buffer (insert (car calc--stack)))
  (message "Copied %s to %s" (car calc--stack) calc--buffer))

(define-command (calc-quit)
  "Close the Calculator window, keeping the stack."
  (quit-window))

(define-command (calc-help)
  "Show the keys of the Calculator."
  (message "+ - * / ^ %% \\ ! & n A Q F R L E S C T P | a u v m c t  RET DEL TAB M-TAB  U D ' y q"))

(define-command (calc)
  "Open the Calculator, a stack of numbers below the current window; close it if it is selected."
  (if (equal? (buffer-name) "*Calculator*")
      (calc-quit)
      (let ((count (length (window-screen-list))))
        (set! calc--buffer (buffer-name))
        (switch-to-buffer-other-window "*Calculator*")
        (when (> (length (window-screen-list)) count)
          (window-resize (selected-window) (- calc--window-height (window-total-height))))
        (set-major-mode-name 'calc-mode)
        (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) calc--keys)
        (calc--render)
        (message "Welcome to the GNU Emacs Calculator!  Press ? or h for help, q to quit"))))

(define-command (quick-calc)
  "Read an expression, show its value and save it in the kill ring.
With a prefix argument, insert the value in the current buffer."
  (let* ((expression (read-string "Quick calc: "))
         (value (calc--eval expression)))
    (kill-new value)
    (when (current-prefix-arg) (insert value))
    (message "Result: %s =>  %s" expression value)))

(global-set-key "C-x * *" 'calc)
(global-set-key "C-x * c" 'calc)
(global-set-key "C-x * q" 'quick-calc)

(provide 'calc)

;;; calc.scm ends here

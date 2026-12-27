;;; custom.scm --- change and save the settings -*- scheme -*-

;; Emacs の cus-edit.el と custom.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; 保存した値は `custom-file' に (custom-set-variables ...) の式で書き, 初期設定ファイルのあとで読む.
;; `M-x customize' は, 説明の付いた変数を 1 行ずつ並べる.

(define custom-file "~/.rseditor.d/custom.scm"
  "File where the saved settings are written; it is loaded after the init file.
If #f, settings are not saved.")

(define custom--saved '()
  "The saved settings: a list of (NAME VALUE).")

(define custom--originals '()
  "The values that the variables had before they were customized: a list of (NAME VALUE).")

(define (custom--remember-original name)
  "Keep the present value of the variable NAME, unless one is kept already."
  (unless (assoc name custom--originals)
    (set! custom--originals (cons (list name (symbol-value name)) custom--originals))))

(define (custom-set-variables . entries)
  "Set the variables of ENTRIES, each (NAME VALUE), and keep them as saved settings."
  (for-each (lambda (entry)
              (let ((name (car entry)) (value (cadr entry)))
                (when (boundp name) (custom--remember-original name))
                (set name value)
                (set! custom--saved (append (filter (lambda (old) (not (eq? (car old) name))) custom--saved)
                                            (list (list name value))))))
            entries))

(define (custom--load)
  "Load `custom-file', if there is one."
  (when custom-file
    (let ((file (expand-file-name custom-file)))
      (when (file-exists? file) (load file)))))

(define (custom--print value)
  "Return VALUE written so that reading it gives VALUE again, or #f if it cannot be written.
\"format\" writes #t and #f as Emacs does, so they are written here."
  (cond ((boolean? value) (if value "#t" "#f"))
        ;; a newline is written as \n, so that each setting stays on its line
        ((string? value) (string-join (split-string (format "%S" value) "\n") "\\n"))
        ((or (number? value) (symbol? value)) (format "%s" value))
        ((null? value) "()")
        ((pair? value)
         (let ((items (map custom--print value)))
           (and (not (member #f items)) (string-append "(" (string-join items " ") ")"))))
        (else #f)))

(define (custom--text value)
  "Return VALUE written as an expression that evaluates to it, or #f if it cannot be written."
  (let ((text (custom--print value)))
    (cond ((not text) #f)
          ((or (symbol? value) (pair? value) (null? value)) (string-append "'" text))
          (else text))))

(define (custom--write)
  "Write the saved settings to `custom-file'."
  (unless custom-file (user-error "custom-file is #f, so nothing is saved"))
  (let ((file (expand-file-name custom-file)))
    (write-file-string
     file
     (string-append
      ";; Written by M-x customize.  Changes made here by hand are kept, comments are not.\n"
      "(custom-set-variables"
      (apply string-append (map (lambda (entry)
                                  (format "\n '(%s %s)" (car entry) (custom--print (cadr entry))))
                                custom--saved))
      ")\n"))))

(define (custom--read-variable args prompt)
  "Return the variable in ARGS, or read one with PROMPT."
  (if (pair? args)
      (car args)
      (help--read-symbol prompt (help--variable-names) boundp)))

(define (custom--read-value args name)
  "Return the value in the rest of ARGS, or read an expression for the variable NAME."
  (if (and (pair? args) (pair? (cdr args)))
      (cadr args)
      (let ((old (custom--text (symbol-value name))))
        (eval (read (read-string (format "Value for %s: " name) (or old "")))))))

(define (custom--apply name value)
  "Set the variable NAME to VALUE, keeping the value it had."
  (custom--remember-original name)
  (set name value))

(define (custom--save name)
  "Write the present value of the variable NAME to `custom-file'."
  (let ((value (symbol-value name)))
    (unless (custom--text value) (user-error "The value of %s cannot be saved" name))
    (set! custom--saved (append (filter (lambda (old) (not (eq? (car old) name))) custom--saved)
                                (list (list name value))))
    (custom--write)
    (message "Saved %s in %s" name custom-file)))

(define-command (customize-set-variable . args)
  "Set VARIABLE to VALUE for this session.
The value is read as an expression.  ARGS is optionally the variable and the value."
  (let* ((name (custom--read-variable args "Set variable"))
         (value (custom--read-value args name)))
    (custom--apply name value)
    (message "%s set to %S" name value)))

(define-command (customize-save-variable . args)
  "Set VARIABLE to VALUE and save it in `custom-file' for the sessions to come.
The value is read as an expression.  ARGS is optionally the variable and the value."
  (let* ((name (custom--read-variable args "Set and save variable"))
         (value (custom--read-value args name)))
    (custom--apply name value)
    (custom--save name)))

;;; the screen

(define custom--buffer-names '()
  "The variables listed in the *Customize* buffer, in the order of the lines.")

(define custom--header-lines 4
  "The number of lines above the first variable in the *Customize* buffer.")

(define (custom--doc name)
  "Return the first line of the documentation of the variable NAME, or #f."
  (let ((doc (documentation-property name 'variable-documentation)))
    (and doc (car (split-string doc "\n")))))

(define (custom--variables pattern)
  "Return the documented variables that match PATTERN and that a user may set, sorted."
  (filter (lambda (name)
            (let ((text (symbol->string name)))
              (and (string-search pattern text)
                   (not (string-search "--" text))
                   (custom--text (symbol-value name))
                   (custom--doc name))))
          (map string->symbol (help--variable-names))))

(define (custom--line name)
  "Return the line of the variable NAME."
  (format "%s %s: %s\n    %s\n"
          (cond ((assoc name custom--saved) "*")
                ((assoc name custom--originals) "+")
                (else " "))
          name (custom--text (symbol-value name)) (custom--doc name)))

(define (custom--render)
  "Write the list of the variables in the current buffer."
  (set-buffer-read-only #f)
  (erase-buffer)
  (insert "Customize\n\n"
          "RET: change   s: change and save   S: save   r: reset   g: refresh   q: quit   (+ set, * saved)\n\n")
  (for-each (lambda (name) (insert (custom--line name))) custom--buffer-names)
  (set-buffer-modified-p #f)
  (set-buffer-read-only #t))

(define (custom--redraw)
  "Write the list again, leaving point on the same line."
  (let ((line (line-number-at-pos)))
    (custom--render)
    (goto-char (point-min))
    (forward-line (- line 1))))

(define (custom--show names)
  "Show the variables NAMES in the *Customize* buffer."
  (when (null? names) (user-error "No variables to customize"))
  (switch-to-buffer (get-buffer-create "*Customize*"))
  (set! custom--buffer-names names)
  (custom--render)
  (goto-char (point-min))
  (forward-line custom--header-lines)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("RET" customize-change-at-point) ("s" customize-change-and-save-at-point)
              ("S" customize-save-at-point) ("r" customize-reset-at-point)
              ("g" customize-redraw) ("q" quit-window))))

(define (custom--variable-at-point)
  "Return the variable of the line at point."
  (let ((index (quotient (- (line-number-at-pos) custom--header-lines 1) 2)))
    (if (or (<= (line-number-at-pos) custom--header-lines) (>= index (length custom--buffer-names)))
        (user-error "No variable on this line")
        (list-ref custom--buffer-names index))))

(define-command (customize)
  "Show the settings, to change and save them."
  (custom--show (custom--variables "")))

(define-command (customize-apropos . args)
  "Show the settings whose name has PATTERN in it.
ARGS is optionally the pattern."
  (custom--show (custom--variables (if (pair? args) (car args) (read-string "Customize apropos: ")))))

(define-command (customize-variable . args)
  "Show the setting VARIABLE, to change and save it.
ARGS is optionally the variable."
  (custom--show (list (custom--read-variable args "Customize variable"))))

(define-command (customize-change-at-point . args)
  "Change the variable of this line for this session.
ARGS is optionally the value."
  (let ((name (custom--variable-at-point)))
    (custom--apply name (custom--read-value (cons name args) name))
    (custom--redraw)))

(define-command (customize-change-and-save-at-point . args)
  "Change the variable of this line and save it.
ARGS is optionally the value."
  (let ((name (custom--variable-at-point)))
    (custom--apply name (custom--read-value (cons name args) name))
    (custom--save name)
    (custom--redraw)))

(define-command (customize-save-at-point)
  "Save the present value of the variable of this line."
  (custom--save (custom--variable-at-point))
  (custom--redraw))

(define-command (customize-reset-at-point)
  "Give the variable of this line the value it had before, and forget its saved value."
  (let* ((name (custom--variable-at-point))
         (original (assoc name custom--originals)))
    (unless original (user-error "%s has not been customized" name))
    (set name (cadr original))
    (set! custom--originals (filter (lambda (entry) (not (eq? (car entry) name))) custom--originals))
    (when (assoc name custom--saved)
      (set! custom--saved (filter (lambda (entry) (not (eq? (car entry) name))) custom--saved))
      (custom--write))
    (custom--redraw)))

(define-command (customize-redraw)
  "Write the list of the settings again."
  (custom--redraw))

(provide 'custom)

;;; custom.scm ends here

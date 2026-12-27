;;; cscope.scm --- search C sources with cscope -*- scheme -*-

;; xcscope.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; `cscope -dL` の結果を `*xref*` に出す. 索引 (cscope.out) は, `cscope -bR` で作っておく.

(define cscope-program "cscope"
  "The program that the cscope commands run.")

(define cscope-initial-directory #f
  "The directory of cscope.out, or #f to look in the directory of the file and above.")

(define cscope-display-cscope-buffer #t
  "Non-nil means to show the buffer of the results after a search.")

(define (cscope--directory)
  "Return the directory of cscope.out."
  (or cscope-initial-directory
      (let loop ((directory (expand-file-name (dired--default-directory))))
        (let ((directory (if (string-suffix? "/" directory) directory (string-append directory "/"))))
          (cond ((file-exists? (string-append directory "cscope.out")) directory)
                ((equal? directory "/") (user-error "No cscope.out; make it with cscope -bR"))
                (else (loop (file-name-directory (substring directory 0 (- (string-length directory) 1))))))))))

(define (cscope--line directory line)
  "Return `FILE:LINE:TEXT' for LINE of the output of cscope (file function line text) run in DIRECTORY."
  (if (string-match "^\\([^ ]+\\) \\([^ ]+\\) \\([0-9]+\\) \\(.*\\)$" line)
      (let ((file (match-string 1 line))
            (function (match-string 2 line))
            (number (match-string 3 line))
            (text (match-string 4 line)))
        (format "%s:%s:[%s] %s" (expand-file-name file directory) number function text))
      line))

(define (cscope--search number what name)
  "Search NAME with the field NUMBER of cscope, and list the hits in *xref*.  WHAT names the search."
  (when (equal? name "") (user-error "Nothing to search"))
  (let* ((directory (cscope--directory))
         (result (call-shell-command (string-append cscope-program " -dL -" (number->string number) " "
                                                    (shell-quote-argument name) " 2>&1")
                                     #f directory)))
    (unless (= (car result) 0) (error "%s" (string-trim (cadr result))))
    (let ((hits (filter (lambda (line) (not (equal? line ""))) (split-string (cadr result) "\n"))))
      (when (null? hits) (user-error "No matches for %s" name))
      (xref--push-marker-stack)
      (let ((lines (map (lambda (line) (cscope--line directory line)) hits))
            (title (format "%s: %s" what name)))
        (if cscope-display-cscope-buffer
            (xref--show title lines #t)
            (begin (xref--show title lines #t) (delete-windows-on "*xref*")))))))

(define-command (cscope-set-initial-directory . args)
  "Search with the cscope.out of DIRECTORY.
ARGS is optionally the directory."
  (let ((directory (expand-file-name (if (pair? args) (car args) (read-file-name "cscope directory: ")))))
    (set! cscope-initial-directory
          (if (string-suffix? "/" directory) directory (string-append directory "/")))
    (message "cscope directory: %s" cscope-initial-directory)))

(define-command (cscope-unset-initial-directory)
  "Look for cscope.out in the directory of the file and above again."
  (set! cscope-initial-directory #f)
  (message "cscope directory unset"))

(define-command (cscope-find-this-symbol . args)
  "Find the uses of a symbol.  ARGS is optionally the symbol."
  (cscope--search 0 "Symbol" (lookup--word args "Find this symbol")))

(define-command (cscope-find-global-definition . args)
  "Find the global definition of a symbol.  ARGS is optionally the symbol."
  (cscope--search 1 "Definition" (lookup--word args "Find this global definition")))

(define-command (cscope-find-global-definition-no-prompting)
  "Find the global definition of the symbol at point, without asking."
  (let* ((start (save-excursion (skip-syntax-backward "w_") (point)))
         (end (save-excursion (skip-syntax-forward "w_") (point))))
    (cscope--search 1 "Definition" (buffer-substring start end))))

(define-command (cscope-find-called-functions . args)
  "Find the functions that a function calls.  ARGS is optionally the function."
  (cscope--search 2 "Called by" (lookup--word args "Find functions called by this function")))

(define-command (cscope-find-functions-calling-this-function . args)
  "Find the functions that call a function.  ARGS is optionally the function."
  (cscope--search 3 "Calling" (lookup--word args "Find functions calling this function")))

(define-command (cscope-find-this-text-string . args)
  "Find a text string.  ARGS is optionally the string."
  (cscope--search 4 "Text" (lookup--word args "Find this text string")))

(define-command (cscope-find-egrep-pattern . args)
  "Find an egrep pattern.  ARGS is optionally the pattern."
  (cscope--search 6 "Pattern" (lookup--word args "Find this egrep pattern")))

(define-command (cscope-find-this-file . args)
  "Find a file by its name.  ARGS is optionally the name."
  (cscope--search 7 "File" (lookup--word args "Find this file")))

(define-command (cscope-find-files-including-file . args)
  "Find the files that include a file.  ARGS is optionally the file."
  (cscope--search 8 "Including" (lookup--word args "Find files including this file")))

(define-command (cscope-pop-mark)
  "Go back to where the last search started."
  (xref-go-back))

(define (cscope--next-file step)
  "Call STEP, `next-error' or `previous-error', until another file is visited."
  (let ((file (buffer-file-name)))
    (step)
    (let loop ()
      (when (equal? (buffer-file-name) file)
        (step)
        (loop)))))

(define-command (cscope-history-forward-line)
  "Go to the next hit."
  (next-error))

(define-command (cscope-history-backward-line)
  "Go to the previous hit."
  (previous-error))

(define-command (cscope-history-forward-file)
  "Go to the first hit of the next file."
  (cscope--next-file next-error))

(define-command (cscope-history-backward-file)
  "Go to the last hit of the previous file."
  (cscope--next-file previous-error))

(define-command (cscope-display-buffer)
  "Show the buffer of the results."
  (unless (get-buffer "*xref*") (user-error "No cscope results"))
  (display-buffer "*xref*"))

(define-command (cscope-display-buffer-toggle)
  "Toggle whether a search shows the buffer of the results."
  (set! cscope-display-cscope-buffer (not cscope-display-cscope-buffer))
  (message "The cscope buffer is %s" (if cscope-display-cscope-buffer "shown" "hidden")))

(for-each (lambda (binding) (global-set-key (car binding) (cadr binding)))
          '(("C-<f3>" cscope-set-initial-directory) ("C-<f4>" cscope-unset-initial-directory)
            ("C-<f5>" cscope-find-this-symbol) ("C-<f6>" cscope-find-global-definition)
            ("C-<f7>" cscope-find-global-definition-no-prompting) ("C-<f8>" cscope-pop-mark)
            ("C-<f9>" cscope-history-forward-line) ("C-<f10>" cscope-history-forward-file)
            ("C-<f11>" cscope-history-backward-line) ("C-<f12>" cscope-history-backward-file)
            ("M-<f9>" cscope-display-buffer) ("M-<f10>" cscope-display-buffer-toggle)))

(provide 'cscope)

;;; cscope.scm ends here

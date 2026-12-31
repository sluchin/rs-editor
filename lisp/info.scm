;;; info.scm --- read Info manuals -*- scheme -*-

;; Emacs の info.el に当たるものの, 簡単な版. マニュアル (`.info` か `.info.gz`) の全ての節を, 1 つのバッファ `*info*` に出す.
;; `n`, `p`, `u` は, 次, 前, 上の節の見出しへ動く. `m` と `RET` はメニューをたどる. `f` と, 索引の検索 (`i`) は無い. 探すときは, isearch を使う.

(define Info-directory-list '("/usr/share/info" "/usr/local/share/info")
  "List of directories to search for Info files.")

(define (info--file manual)
  "Return the file of MANUAL in `Info-directory-list', or #f."
  (let loop ((dirs Info-directory-list))
    (if (null? dirs)
        #f
        (let ((found (let try ((suffixes '(".info.gz" ".info" ".gz" "")))
                       (cond ((null? suffixes) #f)
                             ((file-exists? (string-append (car dirs) "/" manual (car suffixes)))
                              (string-append (car dirs) "/" manual (car suffixes)))
                             (else (try (cdr suffixes)))))))
          (or found (loop (cdr dirs)))))))

(define (info--read file)
  "Return the text of the Info FILE (decompressed, if it ends in .gz)."
  (if (regexp-match "\\.gz$" file)
      (let ((result (call-shell-command (string-append "gzip -dc " (shell-quote-argument file)) #f #f)))
        (if (not (= (car result) 0))
            (error "Cannot read %s" file))
        (cadr result))
      (read-file-string file)))

(define info--header-regexp "^File: [^\n]*Node: "
  "The start of the header line of a node.")

(define (info--header)
  "Return the header line of the node that point is in (the first node, if point is before it)."
  (save-excursion
    (end-of-line)
    (unless (re-search-backward info--header-regexp #f #t)
      (goto-char (point-min))
      (unless (re-search-forward info--header-regexp #f #t)
        (user-error "No Info node here")))
    (buffer-substring (line-beginning-position) (line-end-position))))

(define (info--goto field)
  "Move to the node named in FIELD (\"Next\", \"Prev\" or \"Up\") of the header of this node."
  (let ((found (regexp-match (string-append field ": ([^,\t\n]+)") (info--header)))
        (start (point)))
    (unless found
      (user-error "Node has no %s" field))
    (goto-char (point-min))
    (if (re-search-forward (string-append info--header-regexp (regexp-quote (cadr found)) "\\(,\\|\t\\|$\\)") #f #t)
        (goto-char (line-beginning-position))
        (begin (goto-char start)
               (user-error "No such node: %s" (cadr found))))))

(define-command (Info-next)
  "Go to the next node of this Info node."
  (info--goto "Next"))

(define-command (Info-prev)
  "Go to the previous node of this Info node."
  (info--goto "Prev"))

(define-command (Info-up)
  "Go to the superior node of this Info node."
  (info--goto "Up"))

(define info--menu-regexp "^\\* ([^:\n]+):(?::|[ \t\n]+(?:\\(([^)\n]+)\\))?([^.,\t\n]*)[.,\t\n])"
  "A menu entry: \"* NODE::\" or \"* NAME: (MANUAL)NODE.\".")

(define (info--menu-target text)
  "Return (MANUAL NODE) for the menu entry at the start of TEXT, or #f.  MANUAL is #f for this manual."
  (let ((found (regexp-match info--menu-regexp text)))
    (and found
         (let ((name (car (cdr found)))
               (manual (car (cdr (cdr found))))
               (node (car (cdr (cdr (cdr found))))))
           (cond ((not node) (list #f name))
                 ((and manual (not (equal? manual ""))) (list manual node))
                 (else (list #f node)))))))

(define (info--goto-node node)
  "Move to the header of NODE."
  (let ((start (point)))
    (goto-char (point-min))
    (if (re-search-forward (string-append info--header-regexp (regexp-quote node) "\\(,\\|\t\\|$\\)") #f #t)
        (goto-char (line-beginning-position))
        (begin (goto-char start)
               (user-error "No such node: %s" node)))))

(define (info--follow target)
  "Go to TARGET, a list (MANUAL NODE) of a menu entry."
  (let ((manual (car target)) (node (cadr target)))
    (when manual (info--show manual #f))
    (unless (equal? node "") (info--goto-node node))))

(define-command (Info-follow-nearest-node . args)
  "Follow the menu entry of the line at point.
ARGS is ignored."
  (let ((target (info--menu-target
                 (buffer-substring (line-beginning-position) (min (point-max) (+ (line-end-position) 80))))))
    (unless target (user-error "No menu item on this line"))
    (info--follow target))
  #f)

(define (info--menu-entries)
  "Return the menu entries of the node at point as a list of (NAME TARGET)."
  (save-excursion
    (end-of-line)
    (unless (re-search-backward info--header-regexp #f #t)
      (goto-char (point-min))
      (re-search-forward info--header-regexp #f #t))
    (forward-line 1)
    (let* ((start (point))
           (end (if (re-search-forward info--header-regexp #f #t) (line-beginning-position) (point-max))))
      (let loop ((lines (split-string (buffer-substring start end) "\n")) (found '()))
        (if (null? lines)
            (reverse found)
            (let* ((line (car lines))
                   (text (if (pair? (cdr lines)) (string-append line "\n" (car (cdr lines))) line))
                   (target (and (string-prefix? "* " line) (info--menu-target text)))
                   (name (and target (cadr (regexp-match info--menu-regexp text)))))
              (loop (cdr lines) (if target (cons (list name target) found) found))))))))

(define-command (Info-menu . args)
  "Go to the node of a menu entry of this node, read with completion.
ARGS is optionally the name of the entry."
  (let ((entries (info--menu-entries)))
    (when (null? entries) (user-error "No menu in this node"))
    (let* ((name (if (pair? args) (car args) (completing-read "Menu item: " (map car entries))))
           (entry (assoc name entries)))
      (unless entry (user-error "No such item in menu"))
      (info--follow (cadr entry))))
  #f)

(define (info--set-keys)
  "Bind the keys of an Info buffer in the current buffer."
  (local-set-key "n" 'Info-next)
  (local-set-key "p" 'Info-prev)
  (local-set-key "u" 'Info-up)
  (local-set-key "m" 'Info-menu)
  (local-set-key "RET" 'Info-follow-nearest-node)
  (local-set-key "q" 'quit-window))

(define (info--show manual other-window)
  "Show MANUAL in the *info* buffer and return the buffer name.
OTHER-WINDOW is true to use another window."
  (let ((file (info--file manual)))
    (if (not file)
        (user-error "Info file %s not found" manual))
    (let ((text (info--read file)))
      (with-current-buffer (get-buffer-create "*info*")
        (set-buffer-read-only #f)
        (erase-buffer)
        (insert (string-join (split-string text (char-to-string 31)) ""))
        (goto-char (point-min))
        (info--set-keys)
        (set-buffer-modified-p #f)
        (set-buffer-read-only #t))
      (if other-window
          (window--pop-to-buffer-other-window "*info*")
          (pop-to-buffer-same-window "*info*"))
      "*info*")))

(define (info--manual-argument args prompt)
  "Return the manual name in ARGS, or read one with PROMPT."
  (if (pair? args) (car args) (read-string prompt)))

(define-command (info . args)
  "Enter Info, the documentation browser.
Show the Info directory, the list of the manuals.  With a file name argument,
show that manual.
ARGS is optionally the node name."
  (info--show (if (pair? args) (car args) "dir") #f)
  #f)

(define-command (info-other-window . args)
  "Like `info' but show the manual in another window.
ARGS is optionally the node name."
  (info--show (if (pair? args) (car args) "dir") #t)
  #f)

(define-command (info-display-manual . args)
  "Display an Info buffer showing MANUAL, a manual name such as \"elisp\".
ARGS is optionally the manual name."
  (info--show (info--manual-argument args "Manual name: ") #f)
  #f)

(define-command (info-emacs-manual . args)
  "Display the Emacs manual in Info mode.
ARGS is ignored."
  (info--show "emacs" #f)
  #f)

(define (info--goto-index-entry name . manual)
  "In the Emacs manual, go to the node of the index entry NAME.
MANUAL is optionally another manual."
  (info--show (if (pair? manual) (car manual) "emacs") #f)
  (goto-char (point-min))
  (if (not (re-search-forward (string-append "^\\* " (regexp-quote name) ":[ \t]+\\([^.\n]+\\)\\.") #f #t))
      (user-error "Couldn't find documentation for %s" name))
  (let ((node (match-string 1)))
    (goto-char (point-min))
    (if (re-search-forward (string-append "Node: " (regexp-quote node) ",") #f #t)
        (goto-char (line-beginning-position))))
  #f)

(define-command (Info-goto-emacs-command-node . args)
  "Go to the Info node in the Emacs manual for command COMMAND.
ARGS is optionally the command."
  (info--goto-index-entry
   (symbol->string (if (pair? args)
                       (car args)
                       (help--read-symbol "Find documentation for command" (help--command-names) help--command-p)))))

(define-command (Info-goto-emacs-key-command-node . args)
  "Go to the node in the Emacs manual which describes the command bound to KEY.
KEY is a string such as \"C-x C-f\".
ARGS is optionally the key sequence."
  (let* ((keys (if (pair? args) (car args) (help--read-key-sequence "Find documentation for key: ")))
         (command (help--key-command keys)))
    (if (not command)
        (user-error "%s is undefined" keys))
    (info--goto-index-entry command)))

(provide 'info)

;;; info.scm ends here

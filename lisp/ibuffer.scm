;;; ibuffer.scm --- an advanced buffer list -*- scheme -*-

;; Emacs の ibuffer.el に当たるもの (`ibuffer`).
;; 見出しの行 (header-line) が無いので, 見出しを本文に書く (Emacs のバッチモードと同じ).
;; フィルター (`/ n` など) と, フィルターのグループ (`/ g`) がある. どれにも入らないものは, 最後の "Default" に入る.

(define ibuffer--marks '())

(define ibuffer--killed '())

(define ibuffer--names '())

(define ibuffer--sorting-mode 'recency)

(define ibuffer--sorting-reversep #f)

(define ibuffer-sorting-modes '(recency alphabetic filename/process major-mode size))

(define ibuffer--first-line 4)

;; The filter groups, the newest first: each is (NAME FILTER...), and a buffer is in the group if it
;; passes all the filters.  The buffers that are in no group go to the last group, "Default".
(define ibuffer--groups '())

;; The names of the groups whose buffers are hidden (RET on the header of a group toggles that).
(define ibuffer--hidden-groups '())

;; What each line from the third one holds: (group NAME) for a group header, or a buffer name.
(define ibuffer--layout '())

;; The filters in effect, the newest first.  A filter is (TYPE VALUE) such as ("name" "o"),
;; or ("not" FILTER), ("and" FILTER...), ("or" FILTER...), or ("saved" NAME).
(define ibuffer--filters '())

;; The saved filters and the saved sets of filter groups: an alist from a name to a list of filters
;; (all of them have to match), or to a list of groups as `ibuffer--groups'.  The commands that save
;; and delete them write `ibuffer-save-file', which is read at startup before the init file.
(define ibuffer-saved-filters
  '(("programming" ("or" ("derived-mode" "prog-mode") ("mode" "ess-mode") ("mode" "compilation-mode")))
    ("text document" ("derived-mode" "text-mode") ("not" ("starred-name")))
    ("TeX" ("or" ("derived-mode" "tex-mode") ("mode" "latex-mode") ("mode" "context-mode")
            ("mode" "ams-tex-mode") ("mode" "bibtex-mode")))
    ("web" ("or" ("derived-mode" "sgml-mode") ("derived-mode" "css-base-mode")
            ("derived-mode" "js-base-mode") ("derived-mode" "typescript-ts-base-mode")
            ("mode" "js2-mode") ("derived-mode" "haml-mode") ("mode" "sass-mode")))
    ("gnus" ("or" ("mode" "message-mode") ("mode" "mail-mode") ("mode" "gnus-group-mode")
             ("mode" "gnus-summary-mode") ("mode" "gnus-article-mode"))))
  "Alist from a name to the list of filters saved under it.")

(define ibuffer-save-file #f
  "The file that keeps the saved filters and filter groups between sessions, or #f not to keep them.")

(define (ibuffer--load-saved file)
  "Keep the saved filters and groups in FILE from now on, and read it if it exists."
  (set! ibuffer-save-file file)
  (when (file-exists? file)
    (load file)))

(define (ibuffer--literal value)
  "Return the expression that reads back as the list VALUE."
  (if (null? value) "'()" (format "'%S" value)))

(define (ibuffer--write-saved)
  "Write the saved filters and filter groups to `ibuffer-save-file'."
  (when ibuffer-save-file
    (write-file-string
     ibuffer-save-file
     (format "(set! ibuffer-saved-filters %s)\n(set! ibuffer-saved-filter-groups %s)\n"
             (ibuffer--literal ibuffer-saved-filters)
             (ibuffer--literal ibuffer-saved-filter-groups)))))

(define ibuffer-old-time 72
  "Hours after which a buffer that was not shown counts as old.")

(define ibuffer-saved-filter-groups '()
  "Alist from a name to the set of filter groups saved under it.")

;; Pad or elide TEXT to WIDTH columns, then add the one space between columns.
;; Regexps of the names of the buffers that are never listed (`-'), and of those that are listed
;; whatever the filters say (`+'), for this Ibuffer session.
(define ibuffer--tmp-hide '())

(define ibuffer--tmp-show '())

;; The filter groups removed by C-k, the last one first.
(define ibuffer--killed-groups '())

(define (ibuffer--listed-p name)
  (not (or (equal? (substring name 0 1) " ")
           (equal? name "*Ibuffer*"))))

;; Return #t if the buffer NAME passes the FILTER.
(define (ibuffer--every pred items)
  (or (null? items) (and (pred (car items)) (ibuffer--every pred (cdr items)))))

(define (ibuffer--any pred items)
  (and (pair? items) (or (pred (car items)) (ibuffer--any pred (cdr items)))))

(define (ibuffer--filter-match-p filter name)
  (let ((type (car filter))
        (value (and (pair? (cdr filter)) (cadr filter)))
        (file (buffer-file-name name)))
    (cond ((equal? type "name") (string-match value name))
          ((equal? type "filename") (and file (string-match value file)))
          ((equal? type "basename") (and file (string-match value (file-name-nondirectory file))))
          ((equal? type "file-extension")
           (and file (string-match "\\.\\([^./]*\\)$" file) (string-match value (match-string 1 file))))
          ((equal? type "directory") (and file (string-match value (file-name-directory file))))
          ((equal? type "used-mode") (equal? (ibuffer--mode-name name) value))
          ((equal? type "content")
           (with-current-buffer name
             (save-excursion
               (goto-char (point-min))
               (and (re-search-forward value #f #t) #t))))
          ((equal? type "predicate") (and (with-current-buffer name (eval (read value))) #t))
          ((equal? type "mode") (equal? (with-current-buffer name major-mode) (string->symbol value)))
          ((equal? type "derived-mode")
           (let loop ((modes (split-string value ",")))
             (and (pair? modes)
                  (or (and (with-current-buffer name (derived-mode-p (string->symbol (string-trim (car modes))))) #t)
                      (loop (cdr modes))))))
          ((equal? type "modified") (buffer-modified-p name))
          ((equal? type "visiting-file") (and file #t))
          ((equal? type "starred-name") (equal? (substring name 0 1) "*"))
          ((equal? type "size-gt") (> (ibuffer--buffer-size name) value))
          ((equal? type "size-lt") (< (ibuffer--buffer-size name) value))
          ((equal? type "not") (not (ibuffer--filter-match-p value name)))
          ((equal? type "and") (ibuffer--every (lambda (f) (ibuffer--filter-match-p f name)) (cdr filter)))
          ((equal? type "or") (ibuffer--any (lambda (f) (ibuffer--filter-match-p f name)) (cdr filter)))
          ((equal? type "saved")
           (ibuffer--every (lambda (f) (ibuffer--filter-match-p f name)) (ibuffer--saved-filter value)))
          (else #f))))

;; Return the filters saved as NAME.  If there are none, drop the filters and the groups in effect.
(define (ibuffer--saved-filter name)
  (let ((entry (assoc name ibuffer-saved-filters)))
    (unless entry
      (set! ibuffer--filters '())
      (set! ibuffer--groups '())
      (ibuffer--redraw 'keep)
      (error "Unknown saved filter %s" name))
    (cdr entry)))

(define (ibuffer--filtered-p name)
  (ibuffer--every (lambda (filter) (ibuffer--filter-match-p filter name)) ibuffer--filters))

(define (ibuffer--matches-any-p regexps name)
  (ibuffer--any (lambda (regexp) (string-match regexp name)) regexps))

;; Return #t if NAME is to be listed, by the temporary regexps and the filters.
(define (ibuffer--shown-p name)
  (or (ibuffer--matches-any-p ibuffer--tmp-show name)
      (and (not (ibuffer--matches-any-p ibuffer--tmp-hide name))
           (ibuffer--filtered-p name))))

(define (ibuffer--buffer-size name)
  (with-current-buffer name (buffer-size)))

;; The name of the major mode of the buffer NAME, as Emacs's `mode-name' says it.
(define (ibuffer--mode-name name)
  (let* ((mode (symbol->string (with-current-buffer name major-mode)))
         (special (assoc mode ibuffer--mode-names)))
    (cond (special (cadr special))
          (else (let* ((base (if (string-match "-mode$" mode)
                                 (substring mode 0 (- (string-length mode) 5))
                                 mode))
                       (words (split-string base "-")))
                  (string-join (map (lambda (word)
                                      (if (equal? word "")
                                          word
                                          (string-append (string-upcase (substring word 0 1))
                                                         (substring word 1 (string-length word)))))
                                    words)
                               " "))))))

(define ibuffer--mode-names
  '(("emacs-lisp-mode" "ELisp") ("messages-buffer-mode" "Messages") ("dired-mode" "Dired by name")))

;; Return the predicate that orders two buffer names for the sorting MODE.
(define (ibuffer--sort-key-less mode)
  (case mode
    ((alphabetic) string<)
    ((filename/process) (lambda (a b) (string< (or (buffer-file-name a) "") (or (buffer-file-name b) ""))))
    ((major-mode) (lambda (a b) (string< (ibuffer--mode-name a) (ibuffer--mode-name b))))
    ((size) (lambda (a b) (< (ibuffer--buffer-size a) (ibuffer--buffer-size b))))
    (else #f)))

(define (ibuffer--insert-sort less names)
  (let loop ((rest names) (sorted '()))
    (if (null? rest)
        sorted
        (loop (cdr rest)
              (let place ((before '()) (after sorted))
                (cond ((null? after) (append (reverse before) (list (car rest))))
                      ((less (car rest) (car after))
                       (append (reverse before) (cons (car rest) after)))
                      (else (place (cons (car after) before) (cdr after)))))))))

(define (ibuffer--sorted names)
  (let* ((less (ibuffer--sort-key-less ibuffer--sorting-mode))
         (sorted (if less (ibuffer--insert-sort less names) names)))
    (if ibuffer--sorting-reversep (reverse sorted) sorted)))

(define (ibuffer--mark name)
  (let ((entry (assoc name ibuffer--marks)))
    (if entry (cadr entry) " ")))

;;; The columns (`ibuffer-formats')

(define ibuffer-formats
  '((mark modified read-only locked " " (name 18 18 :left :elide) " " (size 9 -1 :right) " "
          (mode 16 16 :left :elide) " " filename-and-process)
    (mark " " (name 16 -1) " " filename))
  "The formats of the lines of Ibuffer, switched with `ibuffer-switch-format'.
Each is a list of strings, which are shown as they are, and columns.  A column is one of the symbols
mark, modified, read-only, locked, name, size, mode, filename and filename-and-process, or a list
\(COLUMN MIN MAX ALIGN ELIDE): it is padded to MIN characters and cut to MAX (-1 means never),
ALIGN is :left or :right, and :elide ends a cut text with \"...\".")

(define ibuffer--format 0
  "The index in `ibuffer-formats' of the format in use.")

(define (ibuffer--current-format)
  "Return the format in use."
  (list-ref ibuffer-formats (if (< ibuffer--format (length ibuffer-formats)) ibuffer--format 0)))

(define (ibuffer--truncate text width elide)
  "Return TEXT cut to WIDTH columns, ending with \"...\" if ELIDE is true."
  (let ((room (max 0 (if elide (- width 3) width))))
    (let loop ((end (min (string-length text) room)))
      (if (> (string-width (substring text 0 end)) room)
          (loop (- end 1))
          (string-append (substring text 0 end) (if elide "..." ""))))))

(define (ibuffer--fit text spec)
  "Return TEXT padded and cut as the column SPEC says."
  (if (not (pair? spec))
      text
      (let* ((width (cadr spec))
             (most (if (pair? (cddr spec)) (caddr spec) -1))
             (right (and (member ':right spec) #t))
             (text (if (and (> most 0) (> (string-width text) most))
                       (ibuffer--truncate text most (and (member ':elide spec) #t))
                       text))
             (fill (buff-menu--spaces (max 0 (- width (string-width text))))))
        (if right (string-append fill text) (string-append text fill)))))

(define (ibuffer--line cell)
  "Return the line of the format in use, the text of each column made by CELL from its name."
  (apply string-append
         (map (lambda (part)
                (cond ((string? part) part)
                      ((pair? part) (ibuffer--fit (cell (car part)) part))
                      (else (cell part))))
              (ibuffer--current-format))))

(define (ibuffer--row name)
  "Return the line of the buffer NAME."
  (let* ((file (buffer-file-name name))
         (path (if file (buff-menu--file-name file) "")))
    (string-append
     (ibuffer--line
      (lambda (column)
        (case column
          ((mark) (ibuffer--mark name))
          ((modified) (if (buffer-modified-p name) "*" " "))
          ((read-only) (if (with-current-buffer name (buffer-read-only)) "%" " "))
          ((locked) (if (emacs-lock--locked-p name) "L" " "))
          ((name) name)
          ((size) (number->string (ibuffer--buffer-size name)))
          ((mode) (ibuffer--mode-name name))
          (else path))))
     "\n")))

(define (ibuffer--header)
  "Return the two lines of the titles of the columns."
  (let ((line (lambda (titles)
                (string-append
                 (ibuffer--line (lambda (column)
                                  (let ((title (assoc column titles)))
                                    (if title (cadr title) " "))))
                 "\n"))))
    (string-append
     (line '((mark " ") (modified "M") (read-only "R") (locked "L") (name "Name") (size "Size")
             (mode "Mode") (filename "Filename") (filename-and-process "Filename/Process")))
     (line '((mark " ") (modified "-") (read-only "-") (locked "-") (name "----") (size "----")
             (mode "----") (filename "--------") (filename-and-process "----------------"))))))

(define (ibuffer--summary names)
  "Return the last line, which counts the buffers NAMES, their characters and their files."
  (let* ((files (length (filter buffer-file-name names)))
         (total (apply + (map ibuffer--buffer-size names)))
         (file-text (cond ((= files 0) "No files")
                          ((= files 1) "1 file")
                          (else (format "%d files" files))))
         (count-text (if (null? names) "No buffers"
                         (format "%d buffer%s" (length names) (if (= (length names) 1) "" "s")))))
    (ibuffer--line
     (lambda (column)
       (case column
         ((name) count-text)
         ((size) (number->string total))
         ((filename) file-text)
         ((filename-and-process) (string-append file-text ", no processes"))
         ((mode) "")
         (else " "))))))

;; Rewrite the list in *Ibuffer*.
;; The point goes to the line of the buffer CURRENT, or, if CURRENT is `keep', stays where it was.
;; If REUSE (the first of the other arguments) is non-nil, sort the lines as they are, instead of
;; the list of buffers (as `ibuffer-redisplay' does after a change of the sorting).
(define (ibuffer--redraw current . reuse)
  (let* ((old-point (point))
         (listed (filter (lambda (name) (and (ibuffer--listed-p name) (not (member name ibuffer--killed))
                                             (ibuffer--shown-p name)))
                         (buffer-list)))
         (base (if (and (pair? reuse) (car reuse))
                   (filter (lambda (name) (member name listed)) ibuffer--names)
                   listed))
         (claimed '())
         (parts (append
                 (map (lambda (group)
                        (let ((members (filter (lambda (name)
                                                 (and (not (member name claimed))
                                                      (ibuffer--every (lambda (f) (ibuffer--filter-match-p f name)) (cdr group))))
                                               base)))
                          (set! claimed (append members claimed))
                          (list (car group) (ibuffer--sorted members))))
                      ibuffer--groups)
                 (list (list "Default" (ibuffer--sorted (filter (lambda (name) (not (member name claimed))) base))))))
         (shown (map (lambda (part)
                       (list (car part) (if (member (car part) ibuffer--hidden-groups) '() (cadr part))))
                     parts))
         (names (apply append (map cadr shown))))
    (set! ibuffer--names names)
    (set! ibuffer--layout (apply append (map (lambda (part) (cons (list 'group (car part)) (cadr part))) shown)))
    (set! ibuffer--marks (filter (lambda (entry) (member (car entry) (apply append (map cadr parts)))) ibuffer--marks))
    (set-buffer-read-only #f)
    (delete-region (point-min) (point-max))
    (insert (string-append (ibuffer--header)
                           (apply string-append
                                  (map (lambda (part)
                                         (string-append (if (member (car part) ibuffer--hidden-groups)
                                                            (format "[ %s ... ]\n" (car part))
                                                            (format "[ %s ]\n" (car part)))
                                                        (apply string-append (map ibuffer--row (cadr part)))))
                                       shown))
                           "\n"
                           (ibuffer--summary names)))
    (set-buffer-modified-p #f)
    (set-buffer-read-only #t)
    (goto-char (point-min))
    (forward-line (+ (- ibuffer--first-line 2)
                     (let loop ((rest ibuffer--layout) (i 0))
                       (cond ((null? rest) 0)
                             ((string? (car rest)) i)
                             (else (loop (cdr rest) (+ i 1)))))))
    (if (eq? current 'keep)
        (begin (goto-char (min old-point (point-max))) (beginning-of-line))
        (let ((index (let loop ((rest ibuffer--layout) (i 0))
                       (cond ((null? rest) #f)
                             ((equal? (car rest) current) i)
                             (else (loop (cdr rest) (+ i 1)))))))
          (when index
            (goto-char (point-min))
            (forward-line (+ (- ibuffer--first-line 2) index)))))))

;; Return the entry of `ibuffer--layout' on the current line, or #f.
(define (ibuffer--line-entry)
  (let ((n (- (simple--count-lines (point-min) (line-beginning-position)) (- ibuffer--first-line 2))))
    (and (>= n 0) (< n (length ibuffer--layout)) (list-ref ibuffer--layout n))))

(define (ibuffer-current-buffer . args)
  "Return the name of the buffer on the current line.
If there is none, signal an error unless OPTIONAL (the first argument) is non-nil.
ARGS is optionally the flag to use another window."
  (let* ((entry (ibuffer--line-entry))
         (name (and (string? entry) entry)))
    (cond ((and name (member name (buffer-list))) name)
          ((and (pair? args) (car args)) #f)
          (name (error "This buffer has been killed"))
          (else (error "No buffer on this line")))))

(define (ibuffer--current-or-false)
  (ibuffer-current-buffer #t))

(define (ibuffer--set-mark name mark)
  (set! ibuffer--marks
        (let ((rest (filter (lambda (entry) (not (equal? (car entry) name))) ibuffer--marks)))
          (if (equal? mark " ") rest (cons (list name mark) rest)))))

;; The names of the buffers marked with MARK.
(define (ibuffer--marked mark)
  (filter (lambda (name) (equal? (ibuffer--mark name) mark)) ibuffer--names))

;; The buffers the operation works on: the marked ones, or else the one of the current line.
(define (ibuffer--targets)
  (let ((marked (ibuffer--marked ">")))
    (if (null? marked)
        (let ((name (ibuffer-current-buffer)))
          (ibuffer--set-mark name ">")
          (list name))
        marked)))

;; Redraw the list, keeping the point on the buffer of the current line if it is still listed.
(define (ibuffer--refresh)
  (let ((name (ibuffer--current-or-false)))
    (ibuffer--redraw (if (and name (ibuffer--listed-p name)) name 'keep))))

;; Move N lines over the lines of the list, wrapping around (group headers are skipped if SKIP-HEADER).
(define (ibuffer--forward-line n skip-header)
  (let* ((lines (let loop ((rest ibuffer--layout) (i (- ibuffer--first-line 1)) (acc '()))
                  (cond ((null? rest) (reverse acc))
                        ((and skip-header (pair? (car rest))) (loop (cdr rest) (+ i 1) acc))
                        (else (loop (cdr rest) (+ i 1) (cons i acc))))))
         (here (+ 1 (simple--count-lines (point-min) (line-beginning-position)))))
    (when (pair? lines)
      (let* ((span (length lines))
             (position (let loop ((rest lines) (k 0))
                         (cond ((null? rest) 0)
                               ((>= (car rest) here) k)
                               (else (loop (cdr rest) (+ k 1))))))
             (target (list-ref lines (modulo (+ position n) span))))
        (goto-char (point-min))
        (forward-line (- target 1))))))

(define-command (ibuffer-forward-line . args)
  "Move down by ARG lines over the buffers, wrapping around at the end.
ARGS is optionally the prefix argument."
  (ibuffer--forward-line (simple--arg args) #f)
  #f)

(define-command (ibuffer-backward-line . args)
  "Move up by ARG lines over the buffers, wrapping around at the start.
ARGS is optionally the prefix argument."
  (ibuffer--forward-line (- (simple--arg args)) #f)
  #f)

;; The message that ends an operation on TARGETS: "Operation finished; killed 2 buffers".
(define (ibuffer--finished what targets)
  (message "Operation finished; %s %d buffer%s" what (length targets) (if (= (length targets) 1) "" "s")))

;; Ask before a dangerous operation (VERB is "kill" or "revert") on TARGETS.
(define (ibuffer--confirm verb targets)
  (y-or-n-p (if (= (length targets) 1)
                (format "Really %s buffer %s? " verb (car targets))
                (format "Really %s %d buffers? " verb (length targets)))))

;; Put MARK on the current line, then move MOVE lines.
(define (ibuffer--mark-line mark move)
  (let ((entry (ibuffer--line-entry)))
    (if (pair? entry)
        ;; On a group header, mark every buffer of the group (the point stays).
        (let ((members (ibuffer--group-members (cadr entry))))
          (for-each (lambda (name) (ibuffer--set-mark name mark)) members)
          (ibuffer--redraw 'keep)
          (message "Marked %d buffers" (length members)))
        (let ((name (ibuffer-current-buffer)))
          (ibuffer--set-mark name mark)
          (ibuffer--redraw 'keep)
          (ibuffer--forward-line move #t)))))

;; The names of the buffers listed under the group GROUP.
(define (ibuffer--group-members group)
  (let loop ((rest ibuffer--layout) (in-group #f) (acc '()))
    (cond ((null? rest) (reverse acc))
          ((pair? (car rest)) (loop (cdr rest) (equal? (cadr (car rest)) group) acc))
          (in-group (loop (cdr rest) #t (cons (car rest) acc)))
          (else (loop (cdr rest) #f acc)))))

(define-command (ibuffer-mark-forward . args)
  "Mark the buffers on the next ARG lines with `>' (the one on this line first).
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (let loop ((i (abs n)))
      (when (> i 0)
        (ibuffer--mark-line ">" (if (< n 0) -1 1))
        (loop (- i 1)))))
  #f)

(define-command (ibuffer-unmark-forward . args)
  "Unmark the buffers on the next ARG lines.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (let loop ((i (abs n)))
      (when (> i 0)
        (ibuffer--mark-line " " (if (< n 0) -1 1))
        (loop (- i 1)))))
  #f)

(define-command (ibuffer-unmark-backward . args)
  "Move up and unmark the buffer there.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (let loop ((i (abs n)))
      (when (> i 0)
        (ibuffer--forward-line (if (< n 0) 1 -1) #f)
        (if (ibuffer--current-or-false) (ibuffer--mark-line " " 0))
        (loop (- i 1)))))
  #f)

(define-command (ibuffer-mark-for-delete . args)
  "Mark the buffers on the next ARG lines for deletion with `x'.
ARGS is optionally the prefix argument."
  (let ((n (simple--arg args)))
    (let loop ((i (abs n)))
      (when (> i 0)
        (ibuffer--mark-line "D" (if (< n 0) -1 1))
        (loop (- i 1)))))
  #f)

(define-command (ibuffer-toggle-marks)
  "Toggle which buffers are marked with `>'."
  (begin
    (for-each (lambda (name)
                (let ((mark (ibuffer--mark name)))
                  (cond ((equal? mark ">") (ibuffer--set-mark name " "))
                        ((equal? mark " ") (ibuffer--set-mark name ">")))))
              ibuffer--names)
    (ibuffer--redraw 'keep))
  #f)

(define-command (ibuffer-unmark-all-marks)
  "Unmark all buffers."
  (ibuffer-unmark-all "Enter")
  #f)

(define-command (ibuffer-update . args)
  "Regenerate the list of all buffers, and show the killed lines again.
ARGS is ignored."
  (set! ibuffer--killed '())
  (message "Updating buffer list...")
  (ibuffer--refresh)
  (message "Updating buffer list...done")
  #f)

(define-command (ibuffer-do-kill-lines)
  "Hide all of the marked lines in the Ibuffer list."
  (let ((marked (filter (lambda (name) (not (equal? (ibuffer--mark name) " "))) ibuffer--names)))
    (set! ibuffer--killed (append marked ibuffer--killed))
    (set! ibuffer--marks (filter (lambda (entry) (not (member (car entry) ibuffer--killed))) ibuffer--marks))
    (ibuffer--redraw 'keep))
  #f)

;; Kill the buffers TARGETS, and report those that are gone (a locked one stays).
(define (ibuffer--kill targets)
  (for-each (lambda (name) (if (get-buffer name) (kill-buffer name))) targets)
  (ibuffer--refresh)
  (ibuffer--finished "killed" (filter (lambda (name) (not (get-buffer name))) targets)))

(define-command (ibuffer-do-kill-on-deletion-marks)
  "Kill buffers marked for deletion as with `d'."
  (let ((marked (ibuffer--marked "D")))
    (if (null? marked)
        (message "No buffers marked; use `d' to mark a buffer")
        (when (ibuffer--confirm "kill" marked)
          (ibuffer--kill marked))))
  #f)

(define-command (ibuffer-toggle-filter-group)
  "Toggle whether the buffers of the group on this line are shown."
  (let ((entry (ibuffer--line-entry)))
    (unless (pair? entry) (error "No filter group at point"))
    (let ((group (cadr entry)))
      (set! ibuffer--hidden-groups
            (if (member group ibuffer--hidden-groups)
                (filter (lambda (name) (not (equal? name group))) ibuffer--hidden-groups)
                (cons group ibuffer--hidden-groups)))
      (ibuffer--redraw 'keep)))
  #f)

(define-command (ibuffer-visit-buffer)
  "Visit the buffer on this line (on the header of a group, show or hide the group)."
  (if (pair? (ibuffer--line-entry))
      (ibuffer-toggle-filter-group)
      (switch-to-buffer (ibuffer-current-buffer)))
  #f)

(define-command (ibuffer-do-isearch)
  "Do an Isearch through the marked buffers (or the one on this line)."
  (isearch-multi-files-search (ibuffer--marked-or-current) #f))

(define-command (ibuffer-do-isearch-regexp)
  "Do a regexp Isearch through the marked buffers (or the one on this line)."
  (isearch-multi-files-search (ibuffer--marked-or-current) #t))

(define-command (ibuffer-visit-tags-table)
  "Visit the tags file of the directory of the buffer on this line."
  (let ((file (buffer-file-name (ibuffer-current-buffer))))
    (visit-tags-table (read-file-name "Visit tags table (default TAGS): "
                                      (if file (file-name-directory file) (dired--default-directory))))))

(define-command (ibuffer-visit-buffer-other-frame)
  "Visit the buffer on this line in a new frame."
  (frame--show (ibuffer-current-buffer)))

(define-command (ibuffer-visit-buffer-other-window)
  "Visit the buffer on this line in another window."
  (switch-to-buffer-other-window (ibuffer-current-buffer))
  #f)

;; Show the target buffers in the selected frame, splitting with SPLIT for each one after the first.
(define (ibuffer--view split)
  (let ((targets (reverse (ibuffer--marked-or-current))))
    (delete-other-windows)
    (switch-to-buffer (car targets))
    (for-each (lambda (name)
                (split)
                (other-window 1)
                (switch-to-buffer name))
              (cdr targets))
    (if (pair? (cdr targets)) (other-window 1))))

(define-command (ibuffer-do-view)
  "View marked buffers, or the buffer on the current line, each in its own window."
  (ibuffer--view split-window-below)
  #f)

(define-command (ibuffer-do-view-horizontally)
  "As `ibuffer-do-view', but split windows horizontally."
  (ibuffer--view split-window-right)
  #f)

(define (ibuffer--replace query regexp)
  (let* ((strings (replace--read-args regexp))
         (targets (ibuffer--targets)))
    (for-each (lambda (name)
                (let ((config (current-window-configuration)))
                  (switch-to-buffer name)
                  (save-excursion
                    (goto-char (point-min))
                    (perform-replace (car strings) (cadr strings) query regexp #f #f #f #f))
                  (set-window-configuration config)))
              targets)
    (ibuffer--refresh)
    (message "Operation finished; replaced in %d buffer%s" (length targets)
             (if (= (length targets) 1) "" "s"))))

(define-command (ibuffer-do-replace-regexp)
  "Replace by a regexp in marked buffers."
  (ibuffer--replace #f #t)
  #f)

(define-command (ibuffer-do-query-replace)
  "Query-replace in marked buffers."
  (ibuffer--replace #t #f)
  #f)

(define-command (ibuffer-do-query-replace-regexp)
  "Query-replace-regexp in marked buffers."
  (ibuffer--replace #t #t)
  #f)

(define-command (ibuffer-do-occur)
  "View lines which match REGEXP in all marked buffers."
  (let* ((regexp (read-string "List lines matching regexp: "))
         (targets (ibuffer--targets)))
    (occur--run regexp #f targets))
  #f)

;; Run PROC with the name of each target buffer, then report that WHAT was done.
(define (ibuffer--for-each-target what targets proc)
  (for-each proc targets)
  (ibuffer--refresh)
  (ibuffer--finished what targets))

;; The buffer the output of the shell commands goes to, emptied.
(define (ibuffer--empty-shell-output)
  (get-buffer-create shell-command-buffer-name)
  (with-current-buffer shell-command-buffer-name
    (set-buffer-read-only #f)
    (erase-buffer)))

(define (ibuffer--append-shell-output text)
  (with-current-buffer shell-command-buffer-name
    (goto-char (point-max))
    (insert text)))

(define-command (ibuffer-do-shell-command-pipe . args)
  "Pipe the contents of each marked buffer to shell command COMMAND.
ARGS is optionally the command."
  (let ((command (if (null? args) (read-string "Pipe to shell command: ") (car args)))
        (targets (ibuffer--targets)))
    (ibuffer--empty-shell-output)
    (ibuffer--for-each-target
     "Shell command executed on" targets
     (lambda (name)
       (let ((result (with-current-buffer name
                       (call-shell-command command (buffer-string) default-directory))))
         (ibuffer--append-shell-output (cadr result))))))
  #f)

(define-command (ibuffer-do-shell-command-pipe-replace . args)
  "Replace the contents of marked buffers with output of pipe to COMMAND.
ARGS is optionally the command."
  (let ((command (if (null? args) (read-string "Pipe to shell command (replace): ") (car args)))
        (targets (ibuffer--targets)))
    (when (ibuffer--confirm "replace buffer contents in" targets)
      (ibuffer--for-each-target
       "Buffer contents replaced in" targets
       (lambda (name)
         (with-current-buffer name
           (let ((result (call-shell-command command (buffer-string) default-directory)))
             (erase-buffer)
             (insert (cadr result))
             (goto-char (point-min))))))))
  #f)

;; Run COMMAND on the file of the current buffer, or on a temporary copy of its contents when the
;; buffer is modified or has no file.
(define (ibuffer--shell-command-on-file command)
  (let* ((file (buffer-file-name))
         (usable (and file (not (buffer-modified-p)) (file-exists? file)))
         (path (if usable
                   file
                   (let* ((name (buffer-name))
                          (temp (make-temp-file (substring name 0 (min 10 (string-length name))))))
                     (write-file-string temp (buffer-string))
                     temp)))
         (result (call-shell-command (string-append command " " (shell-quote-argument path))
                                     #f default-directory)))
    (if (not usable) (delete-file path))
    (cadr result)))

(define-command (ibuffer-do-shell-command-file . args)
  "Run shell command COMMAND separately on files of marked buffers.
ARGS is optionally the command."
  (let ((command (if (null? args) (read-string "Shell command on buffer's file: ") (car args)))
        (targets (ibuffer--targets)))
    (ibuffer--empty-shell-output)
    (ibuffer--for-each-target
     "Shell command executed on" targets
     (lambda (name)
       (ibuffer--append-shell-output
        (with-current-buffer name (ibuffer--shell-command-on-file command))))))
  #f)

(define-command (ibuffer-do-eval . args)
  "Evaluate FORM in each of the marked buffers, without displaying them.
ARGS is optionally the expression."
  (let ((form (read (if (null? args) (read-string "Eval in buffers (form): ") (car args))))
        (targets (ibuffer--targets)))
    (ibuffer--for-each-target
     "evaluated in" targets
     (lambda (name) (with-current-buffer name (eval form)))))
  #f)

(define-command (ibuffer-do-view-and-eval . args)
  "Evaluate FORM while displaying each of the marked buffers.
ARGS is optionally the expression."
  (let ((form (read (if (null? args) (read-string "Eval viewing in buffers (form): ") (car args))))
        (targets (ibuffer--targets))
        (list-buffer (buffer-name)))
    (ibuffer--for-each-target
     "evaluated in" targets
     (lambda (name)
       (switch-to-buffer name)
       (unwind-protect (eval form) (switch-to-buffer list-buffer)))))
  #f)

;; Append the differences between the file of BUFFER and its contents to the current buffer.
(define (ibuffer--diff-buffer-with-file name)
  (let ((file (buffer-file-name name)))
    (when file
      (let* ((quoted (shell-quote-argument file))
             (command (string-append "diff -u --label " quoted " --label "
                                     (shell-quote-argument (format "#<buffer %s>" name))
                                     " " quoted " -"))
             (input (with-current-buffer name (buffer-string)))
             (result (call-shell-command command input #f))
             (code (car result)))
        (insert "\n" command "\n" (cadr result))
        (insert (format "\nDiff finished%s.  %s\n"
                        (cond ((equal? code 0) " (no differences)")
                              ((equal? code 1) "")
                              (else " (diff error)"))
                        (format-time-string "%a %b %e %H:%M:%S %Y")))))))

(define-command (ibuffer-diff-with-file)
  "View the differences between marked buffers and their associated files.
If no buffers are marked, use the buffer at point."
  (let ((targets (ibuffer--marked-or-current)))
    (get-buffer-create "*Ibuffer Diff*")
    (with-current-buffer "*Ibuffer Diff*"
      (set-buffer-read-only #f)
      (erase-buffer)
      (for-each ibuffer--diff-buffer-with-file targets)
      (goto-char (point-min))
      (if (looking-at "\n") (delete-char 1))
      (set-buffer-read-only #t)
      (when (fboundp 'diff-mode) (diff-mode)))
    (switch-to-buffer "*Ibuffer Diff*"))
  #f)

(define-command (ibuffer-find-file . args)
  "Like `find-file', but default to the directory of the buffer at point.
ARGS is optionally the file name."
  (let ((filename (if (null? args)
                      (let ((name (ibuffer--current-or-false)))
                        (read-file-name "Find file: "
                                        (if name
                                            (with-current-buffer name default-directory)
                                            default-directory)))
                      (car args))))
    (find-file filename #t))
  #f)

(define-command (ibuffer-visit-buffer-other-window-noselect)
  "Visit the buffer on this line in another window, but don't select it."
  (display-buffer (ibuffer-current-buffer))
  #f)

(define-command (ibuffer-do-save)
  "Save marked buffers as with `save-buffer'."
  (let ((targets (ibuffer--targets)))
    (let ((saved (filter (lambda (name) (and (buffer-file-name name) (buffer-modified-p name))) targets)))
      (for-each (lambda (name) (with-current-buffer name (save-buffer))) saved)
      (ibuffer--refresh)
      (ibuffer--finished "saved" saved)))
  #f)

(define ibuffer-print-command "lpr"
  "The command that `ibuffer-do-print' gives the text of each buffer to.")

(define-command (ibuffer-do-print)
  "Print the marked buffers (or the one on this line) with `ibuffer-print-command'."
  (let ((targets (ibuffer--targets)))
    (for-each (lambda (name)
                (let ((result (call-shell-command ibuffer-print-command
                                                  (with-current-buffer name (buffer-string)) #f)))
                  (unless (= (car result) 0)
                    (error "%s failed: %s" ibuffer-print-command (string-trim (cadr result))))))
              targets)
    (ibuffer--refresh)
    (ibuffer--finished "printed" targets))
  #f)

(define-command (ibuffer-do-toggle-read-only)
  "Toggle read only status in marked buffers."
  (let ((targets (ibuffer--targets)))
    (for-each (lambda (name) (with-current-buffer name (set-buffer-read-only (not (buffer-read-only)))))
              targets)
    (ibuffer--refresh)
    (ibuffer--finished "toggled read only status in" targets))
  #f)

(define-command (ibuffer-do-revert)
  "Revert marked buffers as with `revert-buffer'."
  (let ((targets (ibuffer--targets)))
    (when (ibuffer--confirm "revert" targets)
      (for-each (lambda (name) (with-current-buffer name (revert-buffer #t #t))) targets)
      (ibuffer--refresh)
      (ibuffer--finished "reverted" targets)))
  #f)

(define-command (ibuffer-do-delete)
  "Kill marked buffers as with `kill-this-buffer'."
  (let ((targets (ibuffer--targets)))
    (when (ibuffer--confirm "kill" targets)
      (ibuffer--kill targets)))
  #f)

(define (ibuffer--mark-matching test)
  (let ((count 0))
    (for-each (lambda (name)
                (when (test name)
                  (ibuffer--set-mark name ">")
                  (set! count (+ count 1))))
              ibuffer--names)
    (ibuffer--redraw 'keep)
    (message "Marked %d buffers" count)))

;;; Marking by a property of the buffers

;; rs-editor has no major mode for the help buffers, so they are known by their names.
(define ibuffer-help-buffer-names '("*Help*" "*Apropos*" "*info*")
  "Names of the buffers that `ibuffer-mark-help-buffers' marks.")

(define ibuffer-compressed-file-name-regexp "\\.\\(arj\\|bgz\\|bz2\\|gz\\|lzh\\|taz\\|tgz\\|xz\\|zip\\|z\\)$"
  "Regexp to match compressed file names.")

;; The buffers that `% g' does not search, as in Emacs.
(define ibuffer-never-search-content-name
  '("^\\*\\(Completions\\|Help\\|Messages\\|Pp Eval Output\\|CompileLog\\|Info\\|Buffer List\\|Ibuffer\\|Apropos\\)\\*$"
    "^\\*\\(Customize Option: \\|Async Shell Command\\*\\|Shell Command Output\\*\\|ediff \\)")
  "Regexps of the names of the buffers that `ibuffer-mark-by-content-regexp' does not search.")

(define (ibuffer--dissociated-p name)
  (let ((file (buffer-file-name name))
        (entry (assoc name dired--directories)))
    (cond (file (not (file-exists? file)))
          (entry (not (file-exists? (cadr entry))))
          (else #f))))

(define (ibuffer--content-match-p regexp name)
  (and (not (assoc name dired--directories))
       (not (ibuffer--any (lambda (skip) (string-match skip name)) ibuffer-never-search-content-name))
       (with-current-buffer name
         (save-excursion
           (goto-char (point-min))
           (and (re-search-forward regexp #f #t) #t)))))

(define-command (ibuffer-mark-modified-buffers)
  "Mark all modified buffers."
  (ibuffer--mark-matching buffer-modified-p)
  #f)

(define-command (ibuffer-mark-special-buffers)
  "Mark all buffers whose name begins and ends with `*'."
  (ibuffer--mark-matching (lambda (name) (string-match "^\\*.+\\*$" name)))
  #f)

(define-command (ibuffer-mark-dired-buffers)
  "Mark all Dired buffers."
  (ibuffer--mark-matching (lambda (name) (and (assoc name dired--directories) #t)))
  #f)

(define-command (ibuffer-mark-dissociated-buffers)
  "Mark all buffers whose file, or Dired directory, does not exist."
  (ibuffer--mark-matching ibuffer--dissociated-p)
  #f)

(define-command (ibuffer-mark-help-buffers)
  "Mark the help buffers."
  (ibuffer--mark-matching (lambda (name) (member name ibuffer-help-buffer-names)))
  #f)

(define-command (ibuffer-mark-compressed-file-buffers)
  "Mark the buffers that visit a compressed file."
  (ibuffer--mark-matching (lambda (name)
                            (let ((file (buffer-file-name name)))
                              (and file (string-match ibuffer-compressed-file-name-regexp file)))))
  #f)

(define-command (ibuffer-mark-by-file-name-regexp . args)
  "Mark all buffers whose file name, as listed, matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Mark by file name (regexp): "))))
    (ibuffer--mark-matching (lambda (name)
                              (let ((file (buffer-file-name name)))
                                (and file (string-match regexp (buff-menu--file-name file)))))))
  #f)

(define-command (ibuffer-mark-by-content-regexp . args)
  "Mark all buffers whose text matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Mark by content (regexp): "))))
    (ibuffer--mark-matching (lambda (name) (ibuffer--content-match-p regexp name))))
  #f)

(define-command (ibuffer-change-marks . args)
  "Change all the marks of one character to another one.
ARGS is optionally the old mark and the new mark."
  (let* ((old (if (pair? args) (car args) (read-key "Change (old mark): ")))
         (new (if (pair? args) (cadr args)
                  (read-key (format "Change %s marks to (new mark): " old)))))
    (if (or (equal? old "Enter") (equal? new "Enter"))
        (ding)
        (let ((names (ibuffer--marked old)))
          (for-each (lambda (name) (ibuffer--set-mark name new)) names)
          (ibuffer--redraw 'keep)
          (message "%d marks changed" (length names)))))
  #f)

(define-command (ibuffer-unmark-all . args)
  "Remove the marks of one character, or with RET all the marks.
ARGS is optionally the mark."
  (let ((mark (if (pair? args) (car args) (read-key "Remove marks (RET means all):"))))
    (if (null? (filter (lambda (name) (not (equal? (ibuffer--mark name) " "))) ibuffer--names))
        (message "No buffers marked; use m to mark a buffer")
        (begin
          (for-each (lambda (name)
                      (when (or (equal? mark "Enter") (equal? (ibuffer--mark name) mark))
                        (ibuffer--set-mark name " ")))
                    ibuffer--names)
          (ibuffer--redraw 'keep))))
  #f)

(define-command (ibuffer-mark-unsaved-buffers)
  "Mark all modified buffers that have an associated file."
  (ibuffer--mark-matching (lambda (name) (and (buffer-file-name name) (buffer-modified-p name))))
  #f)

(define-command (ibuffer-mark-read-only-buffers)
  "Mark all read-only buffers."
  (ibuffer--mark-matching (lambda (name) (with-current-buffer name (buffer-read-only))))
  #f)

(define-command (ibuffer-mark-by-name-regexp . args)
  "Mark all buffers whose name matches REGEXP.
Interactively, read REGEXP in the minibuffer.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Mark by name (regexp): "))))
    (ibuffer--mark-matching (lambda (name) (string-match regexp name))))
  #f)

(define-command (ibuffer-mark-by-mode . args)
  "Mark all buffers whose major mode is MODE (by default that of the buffer on this line).
ARGS is optionally the mode name."
  (let* ((current (ibuffer--current-or-false))
         (default (if current (symbol->string (with-current-buffer current major-mode)) ""))
         (input (if (pair? args)
                    (car args)
                    (read-string (format "Mark by major mode (default %s): " default))))
         (mode (if (equal? input "") default input)))
    (ibuffer--mark-matching
     (lambda (name) (equal? (symbol->string (with-current-buffer name major-mode)) mode))))
  #f)

(define-command (ibuffer-mark-by-mode-regexp . args)
  "Mark all buffers whose major mode name matches REGEXP.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Mark by major mode (regexp): "))))
    (ibuffer--mark-matching (lambda (name) (string-match regexp (ibuffer--mode-name name)))))
  #f)

(define-command (ibuffer-mark-by-locked)
  "Mark all locked buffers."
  (ibuffer--mark-matching emacs-lock--locked-p)
  #f)

(define-command (ibuffer-do-toggle-lock . args)
  "Toggle locked status in marked buffers.
ARGS is optionally the prefix argument."
  (let ((targets (ibuffer--targets))
        (arg (simple--raw-arg args)))
    (ibuffer--for-each-target
     "toggled lock status in" targets
     (lambda (name)
       (with-current-buffer name
         (if arg (emacs-lock-mode (prefix-numeric-value arg)) (emacs-lock-mode))))))
  #f)

(define-command (ibuffer-mark-old-buffers)
  "Mark buffers which have not been viewed in `ibuffer-old-time' hours."
  (ibuffer--mark-matching
   (lambda (name)
     (let ((shown (with-current-buffer name buffer-display-time)))
       (and shown (< (* 60 60 ibuffer-old-time) (- (current-time) shown))))))
  #f)

(define (ibuffer--sort-by mode)
  (if (eq? ibuffer--sorting-mode mode)
      (set! ibuffer--sorting-reversep (not ibuffer--sorting-reversep))
      (set! ibuffer--sorting-mode mode))
  (ibuffer--redraw 'keep #t))

(define-command (ibuffer-do-sort-by-alphabetic)
  "Sort the buffers by their names."
  (ibuffer--sort-by 'alphabetic)
  #f)

(define-command (ibuffer-do-sort-by-recency)
  "Sort the buffers by how recently they were used."
  (ibuffer--sort-by 'recency)
  #f)

(define-command (ibuffer-do-sort-by-major-mode)
  "Sort the buffers by their major modes."
  (ibuffer--sort-by 'major-mode)
  #f)

(define-command (ibuffer-do-sort-by-filename/process)
  "Sort the buffers by their file names."
  (ibuffer--sort-by 'filename/process)
  #f)

(define-command (ibuffer-do-sort-by-size)
  "Sort the buffers by their sizes."
  (ibuffer--sort-by 'size)
  #f)

;; Switch between the formats of the list (the columns).
(define-command (ibuffer-switch-format)
  "Select the next default format in Ibuffer."
  (let ((entry (ibuffer--line-entry)))
    (set! ibuffer--format (modulo (+ ibuffer--format 1) (length ibuffer-formats)))
    (ibuffer--redraw (or entry 'keep))))

(define-command (ibuffer-invert-sorting)
  "Toggle whether or not sorting is in reverse order."
  (set! ibuffer--sorting-reversep (not ibuffer--sorting-reversep))
  (ibuffer--redraw 'keep #t)
  #f)

(define-command (ibuffer-toggle-sorting-mode)
  "Toggle the current sorting mode."
  (let ((rest (member ibuffer--sorting-mode ibuffer-sorting-modes)))
    (set! ibuffer--sorting-mode
          (if (and rest (pair? (cdr rest))) (cadr rest) (car ibuffer-sorting-modes))))
  (ibuffer--redraw 'keep #t)
  #f)

(define (ibuffer--longer-p list n)
  ;; Return #t if LIST has more than N elements.
  (> (length list) n))

;;; Filters

(define (ibuffer--push-filter filter description)
  ;; Add FILTER to the filters in effect, unless it is there already, and show the list again.
  (if (member filter ibuffer--filters)
      (message "Filter by %s already applied:  %s" (car description) (cadr description))
      (begin
        (set! ibuffer--filters (cons filter ibuffer--filters))
        (message "Filter by %s added:  %s" (car description) (cadr description))))
  (ibuffer--redisplay-filtered))

(define (ibuffer--redisplay-filtered)
  (ibuffer--redraw 'keep)
  (when (null? ibuffer--names)
    (message "No buffers! (note: filtering in effect)")))

(define-command (ibuffer-filter-by-name . args)
  "Add a filter that keeps the buffers whose name matches the regexp (case is ignored).
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by name (regexp): "))))
    (ibuffer--push-filter (list "name" regexp) (list "buffer name" regexp))))

(define-command (ibuffer-filter-by-filename . args)
  "Add a filter that keeps the buffers whose full file name matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by full file name (regexp): "))))
    (ibuffer--push-filter (list "filename" regexp) (list "full file name" regexp))))

(define-command (ibuffer-filter-by-basename . args)
  "Add a filter that keeps the buffers whose file name, without its directory, matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by file basename (regexp): "))))
    (ibuffer--push-filter (list "basename" regexp) (list "file basename" regexp))))

(define-command (ibuffer-filter-by-file-extension . args)
  "Add a filter that keeps the buffers whose file extension matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by file extension (regexp): "))))
    (ibuffer--push-filter (list "file-extension" regexp) (list "filename extension" regexp))))

(define-command (ibuffer-filter-by-directory . args)
  "Add a filter that keeps the buffers whose directory matches the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by directory name (regexp): "))))
    (ibuffer--push-filter (list "directory" regexp) (list "directory name" regexp))))

(define-command (ibuffer-filter-by-used-mode . args)
  "Add a filter that keeps the buffers in the major mode of the buffer on this line.
ARGS is optionally the mode name."
  (let* ((current (ibuffer--current-or-false))
         (mode (cond ((pair? args) (car args))
                     (current (ibuffer--mode-name current))
                     (else (read-string "Filter by major mode: ")))))
    (ibuffer--push-filter (list "used-mode" mode) (list "major mode in use" mode))))

(define-command (ibuffer-filter-by-content . args)
  "Add a filter that keeps the buffers whose contents match the regexp.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args) (read-string "Filter by content (regexp): "))))
    (ibuffer--push-filter (list "content" regexp) (list "content" regexp))))

(define-command (ibuffer-filter-by-predicate . args)
  "Add a filter that keeps the buffers for which the form returns non-nil.
ARGS is optionally the expression."
  (let ((form (if (pair? args) (car args) (read-string "Filter by predicate (form): "))))
    (ibuffer--push-filter (list "predicate" form) (list "predicate" form))))

(define-command (ibuffer-filter-by-derived-mode . args)
  "Add a filter that keeps the buffers whose major mode is, or derives from, MODE.
Several modes may be given, separated by commas.
ARGS is optionally the mode name."
  (let ((mode (if (pair? args) (car args) (read-string "Filter by derived mode: "))))
    (ibuffer--push-filter (list "derived-mode" mode) (list "derived mode" mode))))

(define-command (ibuffer-filter-by-modified)
  "Add a filter that keeps the modified buffers."
  (ibuffer--push-filter (list "modified") (list "modified" "")))

(define-command (ibuffer-filter-by-visiting-file)
  "Add a filter that keeps the buffers that visit a file."
  (ibuffer--push-filter (list "visiting-file") (list "visiting a file" "")))

(define-command (ibuffer-filter-by-starred-name)
  "Add a filter that keeps the buffers whose name starts with a star."
  (ibuffer--push-filter (list "starred-name") (list "starred buffer name" "")))

(define-command (ibuffer-filter-by-size-gt . args)
  "Add a filter that keeps the buffers larger than a size.
ARGS is optionally the size."
  (let ((size (if (pair? args) (car args) (read-number "Filter by size greater than: "))))
    (ibuffer--push-filter (list "size-gt" size) (list "size greater than" (number->string size)))))

(define-command (ibuffer-filter-by-size-lt . args)
  "Add a filter that keeps the buffers smaller than a size.
ARGS is optionally the size."
  (let ((size (if (pair? args) (car args) (read-number "Filter by size less than: "))))
    (ibuffer--push-filter (list "size-lt" size) (list "size less than" (number->string size)))))

(define-command (ibuffer-negate-filter)
  "Negate the sense of the top filter."
  (when (null? ibuffer--filters) (error "No filters in effect"))
  (let ((top (car ibuffer--filters)))
    (set! ibuffer--filters
          (cons (if (equal? (car top) "not") (cadr top) (list "not" top)) (cdr ibuffer--filters))))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-pop-filter)
  "Remove the top filter."
  (when (null? ibuffer--filters) (error "No filters in effect"))
  (set! ibuffer--filters (cdr ibuffer--filters))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-filters-to-filter-group . args)
  "Make the filters in effect into a filtering group, named by a string read.
ARGS is optionally the name."
  (let ((name (if (pair? args) (car args) (read-string "Name for filtering group: "))))
    (when (null? ibuffer--filters) (error "No filters in effect"))
    (set! ibuffer--groups (cons (cons name ibuffer--filters) ibuffer--groups))
    (set! ibuffer--filters '())
    (ibuffer--redisplay-filtered))
  #f)

(define-command (ibuffer-clear-filter-groups)
  "Remove all filtering groups."
  (set! ibuffer--groups '())
  (ibuffer--redisplay-filtered)
  #f)

;; Move to the next group header (N > 0) or the previous one (N < 0), wrapping around.
(define (ibuffer--move-group n)
  (let* ((headers (let loop ((rest ibuffer--layout) (i (- ibuffer--first-line 1)) (acc '()))
                    (cond ((null? rest) (reverse acc))
                          ((pair? (car rest)) (loop (cdr rest) (+ i 1) (cons i acc)))
                          (else (loop (cdr rest) (+ i 1) acc)))))
         (here (+ 1 (simple--count-lines (point-min) (line-beginning-position)))))
    (when (pair? headers)
      (let* ((after (filter (lambda (line) (> line here)) headers))
             (before (filter (lambda (line) (< line here)) headers))
             (target (if (> n 0)
                         (if (pair? after) (car after) (car headers))
                         (if (pair? before) (car (reverse before)) (car (reverse headers))))))
        (goto-char (point-min))
        (forward-line (- target 1))))))

(define-command (ibuffer-forward-filter-group)
  "Move point to the beginning of the next filtering group."
  (ibuffer--move-group 1)
  #f)

(define-command (ibuffer-backward-filter-group)
  "Move point to the beginning of the previous filtering group."
  (ibuffer--move-group -1)
  #f)

(define-command (ibuffer-filter-disable)
  "Remove all the filters."
  (set! ibuffer--filters '())
  (ibuffer--redisplay-filtered))

(define (ibuffer--combine type)
  ;; Replace the two top filters by one filter of TYPE ("and" or "or") that holds them.
  (when (or (null? ibuffer--filters) (null? (cdr ibuffer--filters)))
    (error "Need two filters to combine"))
  (set! ibuffer--filters
        (cons (list type (cadr ibuffer--filters) (car ibuffer--filters)) (cddr ibuffer--filters)))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-or-filter)
  "Replace the top two filters by one that keeps the buffers that pass either of them."
  (ibuffer--combine "or"))

(define-command (ibuffer-and-filter)
  "Replace the top two filters by one that keeps the buffers that pass both of them."
  (ibuffer--combine "and"))

(define-command (ibuffer-decompose-filter)
  "Split the top filter (`and', `or', `not' or saved filters) into its parts."
  (when (null? ibuffer--filters) (error "No filters in effect"))
  (let* ((top (car ibuffer--filters))
         (parts (cond ((member (car top) '("and" "or" "not")) (cdr top))
                      ((equal? (car top) "saved") (ibuffer--saved-filter (cadr top)))
                      (else (error "Filter type %s is not compound" (car top))))))
    (set! ibuffer--filters (append parts (cdr ibuffer--filters))))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-exchange-filters)
  "Exchange the top two filters."
  (when (or (null? ibuffer--filters) (null? (cdr ibuffer--filters)))
    (error "Need two filters to exchange"))
  (set! ibuffer--filters
        (cons (cadr ibuffer--filters) (cons (car ibuffer--filters) (cddr ibuffer--filters))))
  (ibuffer--redisplay-filtered))

;; As in Emacs, a hidden group stays marked as hidden: a new group of the same name is hidden too.
(define-command (ibuffer-pop-filter-group)
  "Remove the first filter group."
  (when (null? ibuffer--groups) (error "No filter groups active"))
  (set! ibuffer--groups (cdr ibuffer--groups))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-decompose-filter-group . args)
  "Remove a filter group and make its filters the filters in effect.
ARGS is optionally the name."
  (when (null? ibuffer--groups) (error "No filter groups active"))
  (let* ((name (if (pair? args) (car args)
                   (completing-read "Decompose filter group: " (map car ibuffer--groups) #f #t)))
         (group (assoc name ibuffer--groups)))
    (set! ibuffer--filters (if group (cdr group) '()))
    (set! ibuffer--groups (ibuffer--alist-remove name ibuffer--groups)))
  (ibuffer--redisplay-filtered))

;;; Saved filters and saved filter groups

(define (ibuffer--alist-remove name alist)
  (filter (lambda (entry) (not (equal? (car entry) name))) alist))

;; Return ALIST with NAME bound to VALUE, in the place of the old entry, or first.
(define (ibuffer--alist-store name value alist)
  (if (assoc name alist)
      (map (lambda (entry) (if (equal? (car entry) name) (cons name value) entry)) alist)
      (cons (cons name value) alist)))

;; Return the name given in ARGS, or read one of the names of ALIST with PROMPT.
;; If ALIST is empty, call NONE, which signals an error (the text is literal there, to be translated).
(define (ibuffer--read-saved args prompt alist none)
  (when (null? alist) (none))
  (if (pair? args) (car args) (completing-read prompt (map car alist) #f #t)))

(define-command (ibuffer-save-filters . args)
  "Save the filters in effect under a name.
ARGS is optionally the name."
  (when (null? ibuffer--filters) (error "No filters currently in effect"))
  (let ((name (if (pair? args) (car args) (read-string "Save current filters as: "))))
    (set! ibuffer-saved-filters (ibuffer--alist-store name ibuffer--filters ibuffer-saved-filters))
    (ibuffer--write-saved))
  #f)

(define-command (ibuffer-delete-saved-filters . args)
  "Delete the saved filters of a name.
ARGS is optionally the name of the saved filters."
  (let ((name (ibuffer--read-saved args "Delete saved filters: " ibuffer-saved-filters (lambda () (error "No saved filters")))))
    (set! ibuffer-saved-filters (ibuffer--alist-remove name ibuffer-saved-filters))
    (ibuffer--write-saved))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-add-saved-filters . args)
  "Add saved filters to the filters in effect.
ARGS is optionally the name of the saved filters."
  (let ((name (ibuffer--read-saved args "Add saved filters: " ibuffer-saved-filters (lambda () (error "No saved filters")))))
    (set! ibuffer--filters (cons (list "saved" name) ibuffer--filters)))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-switch-to-saved-filters . args)
  "Replace the filters in effect by saved filters.
ARGS is optionally the name of the saved filters."
  (let ((name (ibuffer--read-saved args "Switch to saved filters: " ibuffer-saved-filters (lambda () (error "No saved filters")))))
    (set! ibuffer--filters (list (list "saved" name))))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-save-filter-groups . args)
  "Save the filter groups under a name.
ARGS is optionally the name."
  (when (null? ibuffer--groups) (error "No filter groups active"))
  (let ((name (if (pair? args) (car args) (read-string "Save current filter groups as: "))))
    (set! ibuffer-saved-filter-groups
          (ibuffer--alist-store name ibuffer--groups ibuffer-saved-filter-groups))
    (ibuffer--write-saved))
  #f)

(define-command (ibuffer-delete-saved-filter-groups . args)
  "Delete the saved filter groups of a name.  The groups in effect stay.
ARGS is optionally the name of the saved filters."
  (let ((name (ibuffer--read-saved args "Delete saved filter group: " ibuffer-saved-filter-groups
                                   (lambda () (error "No saved filter groups")))))
    (set! ibuffer-saved-filter-groups (ibuffer--alist-remove name ibuffer-saved-filter-groups))
    (ibuffer--write-saved))
  (ibuffer--redisplay-filtered))

(define-command (ibuffer-switch-to-saved-filter-groups . args)
  "Replace the filter groups by saved ones.  With only one saved set, do not ask for its name.
ARGS is optionally the name of the saved filters."
  (let* ((only (and (null? args) (pair? ibuffer-saved-filter-groups)
                    (null? (cdr ibuffer-saved-filter-groups))))
         (name (ibuffer--read-saved (if only (list (car (car ibuffer-saved-filter-groups))) args)
                                    "Switch to saved filter group: " ibuffer-saved-filter-groups
                                    (lambda () (error "No saved filters"))))
         (entry (assoc name ibuffer-saved-filter-groups)))
    (set! ibuffer--groups (if entry (cdr entry) '()))
    (set! ibuffer--hidden-groups '()))
  (ibuffer--redisplay-filtered))

;;; Moving, copying, and the other operations

;; The line number of the entry at INDEX of `ibuffer--layout'.
(define (ibuffer--line-of index)
  (+ index (- ibuffer--first-line 1)))

;; Move to the line of the first entry of `ibuffer--layout' equal to ENTRY.  Return #f if none.
(define (ibuffer--goto-entry entry)
  (let loop ((rest ibuffer--layout) (i 0))
    (cond ((null? rest) #f)
          ((equal? (car rest) entry)
           (goto-char (point-min))
           (forward-line (- (ibuffer--line-of i) 1))
           #t)
          (else (loop (cdr rest) (+ i 1))))))

(define-command (ibuffer-jump-to-buffer . args)
  "Move point to the line of a buffer, showing its filter group if it is hidden.
ARGS is optionally the name."
  (let ((name (if (pair? args) (car args)
                  (completing-read "Jump to buffer: " (filter ibuffer--listed-p (buffer-list)) #f #t))))
    (unless (ibuffer--goto-entry name)
      (set! ibuffer--hidden-groups '())
      (ibuffer--redraw 'keep)
      (unless (ibuffer--goto-entry name)
        (error "No buffer with name %s" name))))
  #f)

(define-command (ibuffer-jump-to-filter-group . args)
  "Move point to the header of a filter group.
ARGS is optionally the name."
  (let ((name (if (pair? args) (car args)
                  (completing-read "Jump to filter group: "
                                   (append (map car ibuffer--groups) (list "Default")) #f #t))))
    (unless (ibuffer--goto-entry (list 'group name))
      (error "No filter group with name %s" name)))
  #f)

(define-command (ibuffer-redisplay)
  "Show the listed buffers again, without looking for new ones."
  (ibuffer--redraw (or (ibuffer--current-or-false) 'keep) #t)
  #f)

;; Move to the next (STEP 1) or previous (STEP -1) line of a buffer marked with `>', wrapping around.
(define (ibuffer--next-marked step)
  (let* ((marked (ibuffer--marked ">"))
         (size (length ibuffer--layout))
         (here (- (simple--count-lines (point-min) (line-beginning-position))
                  (- ibuffer--first-line 2))))
    (when (null? marked) (error "No buffers with mark >"))
    (let loop ((i (modulo (+ here step) size)) (left size))
      (when (> left 0)
        (if (member (list-ref ibuffer--layout i) marked)
            (ibuffer--goto-entry (list-ref ibuffer--layout i))
            (loop (modulo (+ i step) size) (- left 1)))))))

(define-command (ibuffer-forward-next-marked)
  "Move point to the next marked buffer."
  (ibuffer--next-marked 1)
  #f)

(define-command (ibuffer-backwards-next-marked)
  "Move point to the previous marked buffer."
  (ibuffer--next-marked -1)
  #f)

(define-command (ibuffer-mark-for-delete-backwards . args)
  "Mark the previous ARG buffers for deletion with `x'.
ARGS is optionally the prefix argument."
  (let ((entry (ibuffer--line-entry)))
    (if (pair? entry)
        (ibuffer--mark-line "D" 0)
        (let loop ((i (abs (simple--arg args))))
          (when (> i 0)
            (ibuffer--forward-line -1 #t)
            (ibuffer--set-mark (ibuffer-current-buffer) "D")
            (ibuffer--redraw 'keep)
            (loop (- i 1))))))
  #f)

;; Copy TEXTS, separated by spaces, to the kill ring.
(define (ibuffer--copy texts)
  (let ((string (let loop ((rest texts) (acc ""))
                  (cond ((null? rest) acc)
                        ((equal? acc "") (loop (cdr rest) (car rest)))
                        (else (loop (cdr rest) (string-append acc " " (car rest))))))))
    (unless (equal? string "")
      (kill-new string)
      (message "%s" string))))

;; The marked buffers, or else the one of the current line (without marking it).
(define (ibuffer--marked-or-current)
  (let ((marked (ibuffer--marked ">")))
    (if (null? marked) (list (ibuffer-current-buffer)) marked)))

(define-command (ibuffer-copy-buffername-as-kill)
  "Copy the names of the marked buffers (or of this one) to the kill ring."
  (ibuffer--copy (ibuffer--marked-or-current))
  #f)

(define-command (ibuffer-copy-filename-as-kill)
  "Copy the file names, without directory, of the marked buffers (or of this one) to the kill ring."
  (ibuffer--copy (map file-name-nondirectory
                      (filter (lambda (file) file) (map buffer-file-name (ibuffer--marked-or-current)))))
  #f)

(define-command (ibuffer-do-toggle-modified)
  "Toggle the modification flag of the marked buffers."
  (let ((targets (ibuffer--targets)))
    (for-each (lambda (name)
                (with-current-buffer name (set-buffer-modified-p (not (buffer-modified-p name)))))
              targets)
    (ibuffer--refresh)
    (ibuffer--finished "(un)marked as modified" targets))
  #f)

(define-command (ibuffer-do-rename-uniquely)
  "Rename the marked buffers to names not already taken."
  (let ((targets (ibuffer--targets)))
    ;; The marks are kept by name, so they are moved to the new names.
    (for-each (lambda (name)
                (let ((mark (ibuffer--mark name))
                      (renamed (with-current-buffer name (rename-uniquely) (buffer-name))))
                  (ibuffer--set-mark name " ")
                  (ibuffer--set-mark renamed mark)))
              targets)
    (ibuffer--redraw 'keep)
    (ibuffer--finished "renamed" targets))
  #f)

(define-command (ibuffer-bury-buffer)
  "Put the buffer of this line at the end of the list of all buffers."
  (let ((name (ibuffer-current-buffer))
        (line (+ 1 (simple--count-lines (point-min) (line-beginning-position)))))
    (bury-buffer name)
    (ibuffer--redraw 'keep)
    (goto-char (point-min))
    (forward-line (- line 1)))
  #f)

(define-command (ibuffer-visit-buffer-1-window)
  "Visit the buffer of this line, and delete the other windows."
  (switch-to-buffer (ibuffer-current-buffer))
  (delete-other-windows)
  #f)

(define-command (ibuffer-add-to-tmp-hide . args)
  "Do not list the buffers whose name matches a regexp, in this session.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args)
                    (read-string "Never show buffers matching: " (regexp-quote (ibuffer-current-buffer))))))
    (set! ibuffer--tmp-hide (cons regexp ibuffer--tmp-hide)))
  #f)

(define-command (ibuffer-add-to-tmp-show . args)
  "Always list the buffers whose name matches a regexp, in this session.
ARGS is optionally the regexp."
  (let ((regexp (if (pair? args) (car args)
                    (read-string "Always show buffers matching: " (regexp-quote (ibuffer-current-buffer))))))
    (set! ibuffer--tmp-show (cons regexp ibuffer--tmp-show)))
  #f)

;; The name of the filter group of the current line (its header, or the group that lists it).
(define (ibuffer--group-at-point)
  (let ((here (- (simple--count-lines (point-min) (line-beginning-position)) (- ibuffer--first-line 2))))
    (let loop ((rest ibuffer--layout) (i 0) (group #f))
      (cond ((null? rest) #f)
            (else (let ((group (if (pair? (car rest)) (cadr (car rest)) group)))
                    (if (= i here) group (loop (cdr rest) (+ i 1) group))))))))

(define-command (ibuffer-kill-line . args)
  "Remove the filter group whose header is on this line; elsewhere, do as `kill-line'.
ARGS is optionally the prefix argument."
  (let ((entry (ibuffer--line-entry)))
    (if (not (pair? entry))
        (apply kill-line args)
        (let* ((name (cadr entry))
               (group (assoc name ibuffer--groups)))
          (when (equal? name "Default") (error "Can't kill default filter group"))
          (set! ibuffer--killed-groups (cons group ibuffer--killed-groups))
          (set! ibuffer--groups (ibuffer--alist-remove name ibuffer--groups))
          (set! ibuffer--hidden-groups
                (filter (lambda (hidden) (not (equal? hidden name))) ibuffer--hidden-groups))
          (ibuffer--redisplay-filtered))))
  #f)

(define-command (ibuffer-yank)
  "Put the last removed filter group back, before the group of this line."
  (let ((before (ibuffer--group-at-point)))
    (unless before (error "No filter group at point"))
    (when (null? ibuffer--killed-groups) (error "The Ibuffer filter group kill-ring is empty"))
    (let ((group (car ibuffer--killed-groups)))
      (set! ibuffer--killed-groups (cdr ibuffer--killed-groups))
      (set! ibuffer--groups
            (let loop ((rest ibuffer--groups))
              (cond ((null? rest) (list group))
                    ((equal? (car (car rest)) before) (cons group rest))
                    (else (cons (car rest) (loop (cdr rest)))))))
      (ibuffer--redisplay-filtered)))
  #f)

(define (ibuffer--install-keys)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("m" ibuffer-mark-forward) ("u" ibuffer-unmark-forward) ("DEL" ibuffer-unmark-backward)
              ("d" ibuffer-mark-for-delete) ("C-d" ibuffer-mark-for-delete-backwards) ("t" ibuffer-toggle-marks)
              ("U" ibuffer-unmark-all-marks) ("g" ibuffer-update) ("k" ibuffer-do-kill-lines)
              ("x" ibuffer-do-kill-on-deletion-marks) ("q" quit-window)
              ("RET" ibuffer-visit-buffer) ("e" ibuffer-visit-buffer) ("f" ibuffer-visit-buffer)
              ("o" ibuffer-visit-buffer-other-window) ("A" ibuffer-do-view) ("v" ibuffer-do-view)
              ("C-x v" ibuffer-do-view-horizontally) ("C-x 4 RET" ibuffer-visit-buffer-other-window)
              ("C-x C-f" ibuffer-find-file) ("=" ibuffer-diff-with-file) ("h" describe-mode)
              ("|" ibuffer-do-shell-command-pipe) ("X" ibuffer-do-shell-command-pipe)
              ("N" ibuffer-do-shell-command-pipe-replace)
              ("!" ibuffer-do-shell-command-file) ("F" ibuffer-do-shell-command-file)
              ("E" ibuffer-do-eval) ("L" ibuffer-do-toggle-lock) ("% L" ibuffer-mark-by-locked)
              ("* M" ibuffer-mark-by-mode) ("% m" ibuffer-mark-by-mode-regexp)
              ("." ibuffer-mark-old-buffers) ("/ M" ibuffer-filter-by-derived-mode) ("/ c" ibuffer-filter-by-content) ("/ e" ibuffer-filter-by-predicate) ("W" ibuffer-do-view-and-eval) ("M-s a C-o" ibuffer-do-occur) ("M-s a C-s" ibuffer-do-isearch) ("M-s a C-M-s" ibuffer-do-isearch-regexp) ("C-t" ibuffer-visit-tags-table) ("H" ibuffer-visit-buffer-other-frame) ("P" ibuffer-do-print) ("C-x 5 RET" ibuffer-visit-buffer-other-frame) ("V" ibuffer-do-revert) ("O" ibuffer-do-occur) ("r" ibuffer-do-replace-regexp) ("Q" ibuffer-do-query-replace) ("I" ibuffer-do-query-replace-regexp) ("C-o" ibuffer-visit-buffer-other-window-noselect) ("S" ibuffer-do-save) ("T" ibuffer-do-toggle-read-only)
              ("D" ibuffer-do-delete) ("n" ibuffer-forward-line) ("p" ibuffer-backward-line) ("SPC" ibuffer-forward-line)
              ("s a" ibuffer-do-sort-by-alphabetic) ("s v" ibuffer-do-sort-by-recency)
              ("s m" ibuffer-do-sort-by-major-mode) ("s f" ibuffer-do-sort-by-filename/process)
              ("s s" ibuffer-do-sort-by-size) ("s i" ibuffer-invert-sorting) ("," ibuffer-toggle-sorting-mode) ("`" ibuffer-switch-format)
              ("* u" ibuffer-mark-unsaved-buffers) ("* r" ibuffer-mark-read-only-buffers)
              ("% n" ibuffer-mark-by-name-regexp)
              ("% f" ibuffer-mark-by-file-name-regexp) ("% g" ibuffer-mark-by-content-regexp)
              ("* m" ibuffer-mark-modified-buffers) ("* s" ibuffer-mark-special-buffers)
              ("* /" ibuffer-mark-dired-buffers) ("* e" ibuffer-mark-dissociated-buffers)
              ("* h" ibuffer-mark-help-buffers) ("* z" ibuffer-mark-compressed-file-buffers)
              ("j" ibuffer-jump-to-buffer) ("M-g" ibuffer-jump-to-buffer) ("M-j" ibuffer-jump-to-filter-group)
              ("l" ibuffer-redisplay) ("M-}" ibuffer-forward-next-marked) ("M-{" ibuffer-backwards-next-marked)
              ("B" ibuffer-copy-buffername-as-kill) ("w" ibuffer-copy-filename-as-kill)
              ("~" ibuffer-do-toggle-modified) ("M" ibuffer-do-toggle-modified) ("R" ibuffer-do-rename-uniquely)
              ("b" ibuffer-bury-buffer) ("M-o" ibuffer-visit-buffer-1-window)
              ("-" ibuffer-add-to-tmp-hide) ("+" ibuffer-add-to-tmp-show)
              ("C-k" ibuffer-kill-line) ("C-y" ibuffer-yank) ("S-TAB" ibuffer-backward-filter-group)
              ("* c" ibuffer-change-marks) ("* *" ibuffer-unmark-all) ("M-DEL" ibuffer-unmark-all)
              ("/ n" ibuffer-filter-by-name) ("/ f" ibuffer-filter-by-filename) ("/ b" ibuffer-filter-by-basename)
              ("/ ." ibuffer-filter-by-file-extension) ("/ F" ibuffer-filter-by-directory)
              ("/ m" ibuffer-filter-by-used-mode) ("/ i" ibuffer-filter-by-modified)
              ("/ v" ibuffer-filter-by-visiting-file) ("/ *" ibuffer-filter-by-starred-name)
              ("/ >" ibuffer-filter-by-size-gt) ("/ <" ibuffer-filter-by-size-lt)
              ("/ !" ibuffer-negate-filter) ("/ p" ibuffer-pop-filter) ("/ /" ibuffer-filter-disable)
              ("/ o" ibuffer-or-filter) ("/ &" ibuffer-and-filter) ("/ d" ibuffer-decompose-filter) ("/ g" ibuffer-filters-to-filter-group)
              ("/ s" ibuffer-save-filters) ("/ r" ibuffer-switch-to-saved-filters)
              ("/ a" ibuffer-add-saved-filters) ("/ x" ibuffer-delete-saved-filters)
              ("/ S" ibuffer-save-filter-groups) ("/ R" ibuffer-switch-to-saved-filter-groups)
              ("/ X" ibuffer-delete-saved-filter-groups)
              ("/ t" ibuffer-exchange-filters) ("/ TAB" ibuffer-exchange-filters)
              ("/ P" ibuffer-pop-filter-group) ("/ S-<up>" ibuffer-pop-filter-group)
              ("/ D" ibuffer-decompose-filter-group) ("/ <up>" ibuffer-pop-filter) ("/ |" ibuffer-or-filter)
              ("/ \\" ibuffer-clear-filter-groups) ("M-n" ibuffer-forward-filter-group) ("TAB" ibuffer-forward-filter-group) ("M-p" ibuffer-backward-filter-group))))

(define-command (ibuffer . args)
  "Begin using Ibuffer to edit a list of buffers.
Type `h' after entering ibuffer for more information.
The optional arguments are OTHER-WINDOW-P (use another window), NAME (the name of the
Ibuffer buffer), QUALIFIERS (ignored) and NOSELECT (do not select the Ibuffer buffer).
ARGS is optionally the flag to use another window, the name, the filters and the flag not to select the buffer."
  (let* ((other-window (and (pair? args) (car args)))
         (name (or (and (pair? args) (pair? (cdr args)) (cadr args)) "*Ibuffer*"))
         (noselect (and (ibuffer--longer-p args 3) (list-ref args 3))))
    (get-buffer-create name)
    (set! ibuffer--killed '())
    (set! ibuffer--marks '())
    (set! ibuffer--filters '())
    (set! ibuffer--groups '())
    (set! ibuffer--hidden-groups '())
    (set! ibuffer--tmp-hide '())
    (set! ibuffer--tmp-show '())
    (set! ibuffer--format 0)
    (with-current-buffer name
      (ibuffer--install-keys)
      (ibuffer--redraw #f))
    (cond (noselect (display-buffer name))
          (other-window (switch-to-buffer-other-window name))
          (else (switch-to-buffer name)))
    (message "Commands: m, u, t, RET, g, k, S, D, Q; q to quit; h for help"))
  #f)

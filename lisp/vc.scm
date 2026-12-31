;;; vc.scm --- version control with Git -*- scheme -*-

;; Emacs の vc.el と vc-git.el と vc-dir.el に当たるもの (C-x v). 対応するのは Git だけ.
;; 起動のときに読む (core/src/scheme/loadup.rs).

(define vc--log-files '()
  "The files to commit from the *vc-log* buffer.")

(define vc--log-directory #f
  "The directory in which the files of the *vc-log* buffer are committed.")

(define vc--dir #f
  "The root directory of the repository shown in the *vc-diff*, log or annotate buffer.")

(define vc--dir-root #f
  "The root directory shown in the *vc-dir* buffer.")

(define vc--dir-files '()
  "A list of (STATE FILE) for the lines of the *vc-dir* buffer.
A renamed file also has its old name: (STATE FILE OLD).")

(define vc--dir-marked '()
  "The files marked in the *vc-dir* buffer.")

(define (vc--quote words)
  "Return the strings WORDS quoted for the shell and joined with spaces."
  (string-join (map shell-quote-argument words) " "))

(define (vc--git-status directory words . input)
  "Run git with WORDS in DIRECTORY and return (CODE OUTPUT).  INPUT is optionally the standard input."
  (call-shell-command (string-append "git --no-pager " (vc--quote words))
                      (if (pair? input) (car input) #f)
                      directory))

(define (vc--git directory words . input)
  "Run git with WORDS in DIRECTORY and return its output, or signal an error.
INPUT is optionally the standard input."
  (let ((result (apply vc--git-status directory words input)))
    (unless (equal? (car result) 0) (error "%s" (string-trim (cadr result))))
    (cadr result)))

(define (vc--directory)
  "Return the absolute directory of the current buffer."
  (expand-file-name (dired--default-directory)))

(define (vc--abbreviate directory)
  "Return DIRECTORY with the home directory written as ~."
  (let ((home (expand-file-name "~")))
    (if (string-prefix? (string-append home "/") directory)
        (string-append "~" (substring directory (string-length home)))
        directory)))

(define (vc--root directory)
  "Return the root of the Git repository of DIRECTORY, ending with a slash, or #f."
  (let ((result (vc--git-status directory (list "rev-parse" "--show-toplevel"))))
    (if (equal? (car result) 0) (string-append (string-trim (cadr result)) "/") #f)))

(define (vc--required-root)
  "Return the root of the repository of the current buffer, or signal an error."
  (or (cond ((and vc--dir-root (equal? (buffer-name) "*vc-dir*")) vc--dir-root)
            ((and vc--dir (string-prefix? "*vc-" (buffer-name))) vc--dir)
            (else (vc--root (vc--directory))))
      (error "Not in a Git repository")))

(define (vc--lines text)
  "Return the non-empty lines of TEXT."
  (filter (lambda (line) (not (equal? line ""))) (split-string text "\n")))

(define (vc--file)
  "Return the file that a command acts on: that of the *vc-dir* line, or of the buffer."
  (cond ((equal? (buffer-name) "*vc-dir*") (string-append vc--dir-root (cadr (vc--dir-entry))))
        ((buffer-file-name) (buffer-file-name))
        (else (error "Buffer is not associated with a file"))))

(define (vc--state file)
  "Return the state of FILE: unregistered, added, edited or up-to-date."
  (let* ((directory (file-name-directory file))
         (status (vc--git directory (list "status" "--porcelain" "--ignored" "--" file))))
    (cond ((equal? status "") 'up-to-date)
          ((or (string-prefix? "??" status) (string-prefix? "!!" status)) 'unregistered)
          ((string-prefix? "A " status) 'added)
          (else 'edited))))

(define (vc--save)
  "Offer to save the current buffer if it is modified."
  (when (and (buffer-file-name) (buffer-modified-p (buffer-name)))
    (when (y-or-n-p (format "Save file %s? " (buffer-file-name)))
      (save-buffer))))

(define (vc--under-root-p file root)
  "Return #t if FILE, the file of a buffer or #f, is under the directory ROOT."
  (and file (string-prefix? root file)))

(define (vc--revert-buffer name)
  "Read the file of the buffer NAME again, if it still exists."
  (when (file-exists? (buffer-file-name name))
    (with-current-buffer name (revert-buffer #t #t))))

(define (vc--refresh-buffers root)
  "Read again the unmodified buffers whose files under ROOT were changed on the disk."
  (for-each (lambda (name)
              (when (and (vc--under-root-p (buffer-file-name name) root)
                         (not (buffer-modified-p name))
                         (not (with-current-buffer name (verify-visited-file-modtime))))
                (vc--revert-buffer name)))
            (buffer-list)))

(define (vc--buffer name text)
  "Put TEXT in the buffer NAME, read-only, and show it in another window, which is selected."
  (switch-to-buffer-other-window name)
  (set-buffer-read-only #f)
  (erase-buffer)
  (insert text)
  (goto-char (point-min))
  (set-buffer-read-only #t))

(define (vc--keys bindings)
  "Bind the BINDINGS, a list of (KEY COMMAND), in the current buffer."
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) bindings))

(define (vc--show-diff directory words empty)
  "Show the output of git diff with WORDS in DIRECTORY in *vc-diff*, or the message EMPTY."
  (let ((output (vc--git directory (append (list "diff") words))))
    (if (equal? output "")
        (message "%s" empty)
        (begin
          (set! vc--dir (vc--root directory))
          (vc--buffer "*vc-diff*" output)
          (diff-mode)))))

(define-command (vc-diff)
  "Show the changes of the current file since the last commit."
  (vc--save)
  (let ((file (vc--file)))
    (vc--show-diff (file-name-directory file) (list "HEAD" "--" file)
                   (format "No changes between %s and the last commit" (file-name-nondirectory file)))))

(define-command (vc-root-diff)
  "Show the changes of the whole repository since the last commit."
  (vc--save)
  (vc--show-diff (vc--required-root) (list "HEAD") "No changes"))

(define-command (vc-register)
  "Register the current file with Git."
  (vc--save)
  (let ((file (vc--file)))
    (vc--git (file-name-directory file) (list "add" "--" file))
    (message "Registered %s" (file-name-nondirectory file))
    (vc--dir-refresh)))

(define (vc--start-log directory files)
  "Read a log message in *vc-log* to commit FILES in DIRECTORY."
  (set! vc--log-directory directory)
  (set! vc--log-files files)
  (switch-to-buffer-other-window "*vc-log*")
  (erase-buffer)
  (vc--keys '(("C-c C-c" vc-log-finish) ("C-c C-k" vc-log-cancel)))
  (message "Enter a change comment.  Type C-c C-c when done"))

(define-command (vc-log-finish)
  "Commit the files with the message in the *vc-log* buffer."
  (let ((text (string-trim (buffer-string))))
    (when (equal? text "") (error "Empty log message"))
    (for-each (lambda (file)
                (when (and (file-exists? file) (eq? (vc--state file) 'unregistered))
                  (vc--git vc--log-directory (list "add" "--" file))))
              vc--log-files)
    (vc--git vc--log-directory (append (list "commit" "-F" "-" "--") vc--log-files) (string-append text "\n"))
    (quit-window)
    (kill-buffer "*vc-log*")
    (set! vc--dir-marked '())
    (message "Committed")
    (vc--dir-refresh)))

(define-command (vc-log-cancel)
  "Leave the *vc-log* buffer without committing."
  (quit-window)
  (kill-buffer "*vc-log*")
  (message "Commit cancelled"))

(define (vc--with-old-names files)
  "Return FILES of *vc-dir*, and the old names of those that were renamed."
  (apply append (map (lambda (file)
                       (let ((entry (filter (lambda (e) (equal? (cadr e) file)) vc--dir-files)))
                         (if (and (pair? entry) (pair? (cddr (car entry))))
                             (list file (caddr (car entry)))
                             (list file))))
                     files)))

(define (vc--mode-string file)
  "Return the version control state of FILE for the mode line, such as \"Git-main\", or \"\"."
  (let ((directory (file-name-directory file)))
    (if (not (vc--root directory))
        ""
        (let ((state (vc--state file)))
          (if (eq? state 'unregistered)
              ""
              (let ((branch (vc--git-status directory (list "symbolic-ref" "-q" "--short" "HEAD"))))
                (string-append
                 "Git"
                 (cond ((eq? state 'added) "@") ((eq? state 'edited) ":") (else "-"))
                 (string-trim
                  (if (equal? (car branch) 0)
                      (cadr branch)
                      (vc--git directory (list "rev-parse" "--short" "HEAD")))))))))))

(define (vc-refresh-state)
  "Show the version control state of the file of the current buffer in the mode line."
  (let ((file (buffer-file-name)))
    (when (and file (not noninteractive) (file-exists? file))
      ;; git が無いか失敗しても, ファイルは開ける
      (condition-case e
          (set-vc-mode (vc--mode-string file))
        (error #f)))))

(define (vc--refresh-states)
  "Show the version control state again in all the buffers that visit a file."
  (for-each (lambda (name)
              (when (buffer-file-name name)
                (with-current-buffer name (vc-refresh-state))))
            (buffer-list)))

(add-hook 'find-file-hook 'vc-refresh-state)
(add-hook 'after-save-hook 'vc-refresh-state)

(define-command (vc-next-action)
  "Do the next version control step for the file: register it, or commit its changes."
  (if (not (or (equal? (buffer-name) "*vc-dir*") (vc--root (vc--directory))))
      (when (y-or-n-p "Create a Git repository here? ")
        (vc--git (vc--directory) (list "init"))
        (message "Repository created"))
      (begin
        (vc--save)
        (if (and (equal? (buffer-name) "*vc-dir*") (pair? vc--dir-marked))
            (vc--start-log vc--dir-root
                           (map (lambda (file) (string-append vc--dir-root file))
                                (vc--with-old-names vc--dir-marked)))
            (let* ((file (vc--file))
                   (state (vc--state file)))
              (cond ((eq? state 'unregistered) (vc-register))
                    ((eq? state 'up-to-date) (message "%s is up-to-date" (file-name-nondirectory file)))
                    (else (vc--start-log (file-name-directory file) (list file)))))))))

(define-command (vc-revert)
  "Discard the changes of the current file since the last commit, after confirmation."
  (let ((file (vc--file)))
    (when (y-or-n-p (format "Discard changes in %s? " (file-name-nondirectory file)))
      (vc--git (file-name-directory file) (list "checkout" "HEAD" "--" file))
      (let ((buffer (find-buffer-visiting file)))
        (when buffer (vc--revert-buffer buffer)))
      (vc--dir-refresh))))

(define (vc--show-log directory words)
  "Show the output of git log with WORDS in DIRECTORY in *vc-change-log*."
  (vc--buffer "*vc-change-log*" (vc--git directory (append (list "log") words)))
  (set! vc--dir (vc--root directory))
  (vc--keys '(("n" vc-log-next) ("p" vc-log-previous) ("d" vc-log-diff) ("RET" vc-log-show)
              ("q" quit-window))))

(define-command (vc-print-log)
  "Show the change log of the current file."
  (let ((file (vc--file)))
    (vc--show-log (file-name-directory file) (list "--" file))))

(define-command (vc-print-root-log)
  "Show the change log of the whole repository."
  (vc--show-log (vc--required-root) '()))

(define-command (vc-log-incoming)
  "Show the commits of the upstream branch that are not here (run git fetch first)."
  (let ((root (vc--required-root)))
    (vc--git root (list "fetch"))
    (vc--show-log root (list "HEAD..@{upstream}"))))

(define-command (vc-log-outgoing)
  "Show the commits that are not in the upstream branch."
  (vc--show-log (vc--required-root) (list "@{upstream}..HEAD")))

(define-command (vc-log-next)
  "Move to the next commit of the log."
  (end-of-line)
  (if (re-search-forward "^commit " #f #t) (beginning-of-line) (message "No more commits")))

(define-command (vc-log-previous)
  "Move to the previous commit of the log."
  (beginning-of-line)
  (unless (re-search-backward "^commit " #f #t) (message "No previous commit")))

(define (vc--log-revision)
  "Return the revision of the commit of the log at point."
  (save-excursion
    (end-of-line)
    (unless (re-search-backward "^commit \\([0-9a-f]+\\)" #f #t) (error "No commit here"))
    (match-string 1)))

(define (vc--show-commit words)
  "Show git show with WORDS in *vc-diff*."
  (let ((output (vc--git vc--dir (append (list "show") words))))
    (vc--buffer "*vc-diff*" output)
    (diff-mode)))

(define-command (vc-log-diff)
  "Show the changes of the commit at point."
  (vc--show-commit (list "--format=" (vc--log-revision))))

(define-command (vc-log-show)
  "Show the message and the changes of the commit at point."
  (vc--show-commit (list (vc--log-revision))))

(define-command (vc-annotate)
  "Show each line of the current file with the commit that last changed it."
  (let* ((file (vc--file))
         (output (vc--git (file-name-directory file) (list "blame" "--date=short" "--" file))))
    (set! vc--dir (vc--root (file-name-directory file)))
    (vc--buffer (format "*Annotate %s*" (file-name-nondirectory file)) output)
    (vc--keys '(("d" vc-annotate-diff) ("RET" vc-annotate-show) ("q" quit-window)))))

(define (vc--annotate-revision)
  "Return the revision of the annotated line at point."
  (save-excursion
    (beginning-of-line)
    (unless (looking-at "\\^?\\([0-9a-f]+\\) ") (error "No revision on this line"))
    (match-string 1)))

(define-command (vc-annotate-diff)
  "Show the changes of the commit of the line at point."
  (vc--show-commit (list "--format=" (vc--annotate-revision))))

(define-command (vc-annotate-show)
  "Show the message and the changes of the commit of the line at point."
  (vc--show-commit (list (vc--annotate-revision))))

(define (vc--revision-text file revision)
  "Return the contents of FILE at REVISION."
  (let* ((root (vc--root (file-name-directory file)))
         (name (car (vc--lines (vc--git (file-name-directory file) (list "ls-files" "--full-name" "--" file))))))
    (unless (and root name) (error "%s is not under version control" file))
    (vc--git root (list "show" (string-append revision ":" name)))))

(define-command (vc-revision-other-window . args)
  "Show the revision REVISION of the current file in another window.
ARGS is optionally the revision."
  (let* ((file (vc--file))
         (revision (if (pair? args) (car args) (read-string "Revision (default HEAD): ")))
         (revision (if (equal? revision "") "HEAD" revision))
         (text (vc--revision-text file revision)))
    (vc--buffer (format "%s.~%s~" (file-name-nondirectory file) revision) text)))

(define-command (vc-region-history . args)
  "Show the history of the lines of the region.
ARGS is optionally the start and the end."
  (let* ((beg (if (pair? args) (car args) (region-beginning)))
         (end (if (pair? args) (cadr args) (region-end)))
         (file (vc--file))
         (first (save-excursion (goto-char beg) (line-number-at-pos)))
         (last (save-excursion (goto-char end) (line-number-at-pos))))
    (vc--show-log (file-name-directory file) (list (format "-L%s,%s:%s" first last file)))))

(define (vc--run-in-root words done)
  "Run git with WORDS at the root of the repository and show the message DONE."
  (let* ((root (vc--required-root))
         (result (vc--git-status root words)))
    ;; a merge with conflicts fails, but it has changed the files
    (vc--refresh-buffers root)
    (vc--dir-refresh)
    (unless (equal? (car result) 0) (error "%s" (string-trim (cadr result))))
    (message "%s" done)))

(define-command (vc-update)
  "Pull the upstream changes (only by fast-forward)."
  (vc--run-in-root (list "pull" "--ff-only") "Updated"))

(define-command (vc-push)
  "Push the current branch to its upstream."
  (vc--run-in-root (list "push") "Pushed"))

(define (vc--ask args prompt)
  "Return the first of ARGS, or read a string with PROMPT."
  (if (pair? args) (car args) (read-string prompt)))

(define-command (vc-create-tag . args)
  "Make a tag NAME at the last commit.  ARGS is optionally the name."
  (vc--run-in-root (list "tag" (vc--ask args "New tag name: ")) "Tag created"))

(define-command (vc-retrieve-tag . args)
  "Check out the tag or revision NAME.  ARGS is optionally the name."
  (vc--run-in-root (list "checkout" (vc--ask args "Tag name to retrieve: ")) "Retrieved"))

(define-command (vc-create-branch . args)
  "Make the branch NAME and switch to it.  ARGS is optionally the name."
  (vc--run-in-root (list "checkout" "-b" (vc--ask args "New branch name: ")) "Branch created"))

(define-command (vc-switch-branch . args)
  "Switch to the branch NAME.  ARGS is optionally the name."
  (vc--run-in-root (list "checkout" (vc--ask args "Switch to branch: ")) "Switched"))

(define-command (vc-print-branch-log . args)
  "Show the change log of the branch NAME.  ARGS is optionally the name."
  (let ((branch (vc--ask args "Branch to log: ")))
    (vc--show-log (vc--required-root) (list branch))))

(define-command (vc-merge . args)
  "Merge the branch NAME into the current one.  ARGS is optionally the name."
  (vc--run-in-root (list "merge" "--no-edit" (vc--ask args "Branch to merge from: ")) "Merged"))

(define-command (vc-ignore . args)
  "Add a pattern to the .gitignore of the repository.  ARGS is optionally the pattern."
  (let* ((file (string-append (vc--required-root) ".gitignore"))
         (pattern (vc--ask args "Ignore: "))
         (old (if (file-exists? file) (read-file-string file) "")))
    (write-file-string file (string-append old
                                           (if (or (equal? old "") (string-suffix? "\n" old)) "" "\n")
                                           pattern "\n"))
    (message "Ignoring %s" pattern)
    (vc--dir-refresh)))

(define-command (vc-delete-file)
  "Delete the current file from the repository and the disk, after confirmation."
  (let ((file (vc--file)))
    (when (y-or-n-p (format "Delete %s? " (file-name-nondirectory file)))
      (vc--git (file-name-directory file) (list "rm" "--" file))
      (when (equal? (buffer-file-name) file) (kill-buffer (buffer-name)))
      (vc--dir-refresh))))

(define-command (vc-rename-file . args)
  "Rename the current file with git mv.  ARGS is optionally the new name."
  (let* ((file (vc--file))
         (new (expand-file-name (vc--ask args "New name: "))))
    (vc--git (file-name-directory file) (list "mv" "--" file new))
    (when (equal? (buffer-file-name) file)
      (kill-buffer (buffer-name))
      (find-file new))
    (vc--dir-refresh)))

;;; vc-dir

(define (vc--dir-state code)
  "Return the name of the state of the porcelain status CODE."
  (cond ((equal? code "??") "unregistered")
        ((equal? (substring code 0 1) "A") "added")
        ((equal? (substring code 0 1) "R") "renamed")
        ((string-search "D" code) "removed")
        ((string-search "U" code) "conflict")
        (else "edited")))

(define (vc--dir-records output)
  "Return the entries (STATE FILE) of OUTPUT of git status -z, its NULs turned into newlines."
  (let loop ((lines (vc--lines output)) (entries '()))
    (if (null? lines)
        (reverse entries)
        (let* ((line (car lines))
               (code (substring line 0 2))
               (file (substring line 3 (string-length line))))
          ;; the old name of a renamed or copied file follows it
          (if (or (string-search "R" code) (string-search "C" code))
              (loop (cddr lines) (cons (list (vc--dir-state code) file (cadr lines)) entries))
              (loop (cdr lines) (cons (list (vc--dir-state code) file) entries)))))))

(define (vc--dir-refresh)
  "Read the status again if the *vc-dir* buffer exists."
  (vc--refresh-states)
  (when (get-buffer "*vc-dir*")
    (let* ((branch (car (vc--lines (cadr (vc--git-status vc--dir-root (list "branch" "--show-current"))))))
           (stash (vc--lines (vc--git vc--dir-root (list "stash" "list"))))
           ;; -z: the names are not quoted
           (output (cadr (call-shell-command
                          "git --no-pager status --porcelain --untracked-files=all -z | tr '\\0' '\\n'"
                          #f vc--dir-root))))
      (set! vc--dir-files (vc--dir-records output))
      (with-current-buffer "*vc-dir*"
        (let ((line (line-number-at-pos)))
          (set-buffer-read-only #f)
          (erase-buffer)
          (insert "VC backend : Git\nWorking dir: " (vc--abbreviate vc--dir-root)
                  "\nBranch     : " (if branch branch "none (detached)")
                  "\nStash      : " (if (null? stash) "Nothing stashed" (number->string (length stash)))
                  "\n\n")
          (for-each (lambda (entry)
                      (insert (if (member (cadr entry) vc--dir-marked) "  * " "    ")
                              (car entry)
                              (simple--spaces (- 16 (string-length (car entry))))
                              (cadr entry) "\n"))
                    vc--dir-files)
          (set-buffer-read-only #t)
          (goto-char (point-min))
          (forward-line (- (if (< line 6) 6 line) 1)))))))

(define (vc--dir-entry)
  "Return the (STATE FILE) of the line of point, or signal an error."
  (let ((index (- (line-number-at-pos) 6)))
    (if (and (>= index 0) (< index (length vc--dir-files)))
        (list-ref vc--dir-files index)
        (error "No file on this line"))))

(define-command (vc-dir . args)
  "Show the status of the files of the repository of DIRECTORY in *vc-dir*.
Interactively, read the directory in the minibuffer.
ARGS is optionally the directory."
  (let ((root (or (vc--root (if (pair? args)
                                (car args)
                                (expand-file-name
                                 (read-file-name "VC status for directory: "
                                                 (dired--default-directory)))))
                  (error "Not in a Git repository"))))
    (set! vc--dir-root root)
    (set! vc--dir-marked '())
    (switch-to-buffer-other-window "*vc-dir*")
    (vc--keys '(("n" next-line) ("p" previous-line) ("m" vc-dir-mark) ("u" vc-dir-unmark)
                ("v" vc-next-action) ("i" vc-register) ("=" vc-diff) ("D" vc-root-diff)
                ("l" vc-print-log) ("L" vc-print-root-log) ("g" vc-dir-refresh)
                ("RET" vc-dir-find-file) ("P" vc-push) ("+" vc-update) ("G" vc-ignore) ("q" quit-window)))
    (vc--dir-refresh)))

(define-command (vc-dir-root)
  "Show the status of the repository of the current buffer in *vc-dir*."
  (vc-dir (vc--required-root)))

(define-command (vc-dir-refresh)
  "Read the status of the repository again."
  (vc--dir-refresh))

(define-command (vc-dir-mark)
  "Mark the file of this line and move to the next one."
  (let ((file (cadr (vc--dir-entry))))
    (unless (member file vc--dir-marked)
      (set! vc--dir-marked (cons file vc--dir-marked)))
    (vc--dir-refresh)
    (forward-line 1)))

(define-command (vc-dir-unmark)
  "Remove the mark of the file of this line and move to the next one."
  (let ((file (cadr (vc--dir-entry))))
    (set! vc--dir-marked (filter (lambda (marked) (not (equal? marked file))) vc--dir-marked))
    (vc--dir-refresh)
    (forward-line 1)))

(define-command (vc-dir-find-file)
  "Visit the file of this line in another window."
  (find-file-other-window (string-append vc--dir-root (cadr (vc--dir-entry)))))

(global-set-key "C-x v v" 'vc-next-action)
(global-set-key "C-x v i" 'vc-register)
(global-set-key "C-x v =" 'vc-diff)
(global-set-key "C-x v D" 'vc-root-diff)
(global-set-key "C-x v l" 'vc-print-log)
(global-set-key "C-x v L" 'vc-print-root-log)
(global-set-key "C-x v I" 'vc-log-incoming)
(global-set-key "C-x v O" 'vc-log-outgoing)
(global-set-key "C-x v g" 'vc-annotate)
(global-set-key "C-x v ~" 'vc-revision-other-window)
(global-set-key "C-x v u" 'vc-revert)
(global-set-key "C-x v h" 'vc-region-history)
(global-set-key "C-x v +" 'vc-update)
(global-set-key "C-x v P" 'vc-push)
(global-set-key "C-x v s" 'vc-create-tag)
(global-set-key "C-x v r" 'vc-retrieve-tag)
(global-set-key "C-x v b c" 'vc-create-branch)
(global-set-key "C-x v b s" 'vc-switch-branch)
(global-set-key "C-x v b l" 'vc-print-branch-log)
(global-set-key "C-x v m" 'vc-merge)
(global-set-key "C-x v G" 'vc-ignore)
(global-set-key "C-x v x" 'vc-delete-file)
(global-set-key "C-x v d" 'vc-dir)

(provide 'vc)

;;; vc.scm ends here

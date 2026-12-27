;;; project-tree.scm --- the project tree in a window -*- scheme -*-

;; 端末版のプロジェクトのツリー (画面版のサイドバーに当たる). 左のウィンドウの "*Project Tree*" に出す.
;; 起動のときに読む (core/src/scheme/loadup.rs).

(define project-tree-window-width 30
  "The width of the window of the project tree.")

(define project-tree--root #f
  "The root directory of the tree, ending with a slash.")

(define project-tree--open '()
  "The directories that are open in the tree.")

(define project-tree--entries '()
  "The file of each line of the tree, from the first line after the root.")

(define (project-tree--resolve directory)
  "Return the root of the tree for DIRECTORY (\"\" means the project of the current buffer)."
  (file-name-as-directory
   (expand-file-name
    (cond ((not (equal? directory "")) directory)
          (else (let ((project (project-current)))
                  (if project (project-root project) (dired--default-directory))))))))

(define (project-tree--list directory depth)
  "Return a list of (FILE DEPTH DIRECTORY?) for the files under DIRECTORY, the directories first."
  (let* ((names (filter (lambda (name) (not (member name '("." ".." ".git"))))
                        (directory-files directory)))
         (entry (lambda (name)
                  (let ((file (string-append directory name)))
                    (if (file-directory? file)
                        (list (string-append file "/") depth #t)
                        (list file depth #f)))))
         (entries (map entry names)))
    (apply append
           (map (lambda (e)
                  (if (and (caddr e) (member (car e) project-tree--open))
                      (cons e (project-tree--list (car e) (+ depth 1)))
                      (list e)))
                (append (filter (lambda (e) (caddr e)) entries)
                        (filter (lambda (e) (not (caddr e))) entries))))))

(define (project-tree--line entry)
  "Return the line of ENTRY of the tree."
  (let* ((directory (caddr entry))
         (file (if directory (substring (car entry) 0 (- (string-length (car entry)) 1)) (car entry))))
    (string-append (simple--spaces (* 2 (cadr entry)))
                   (cond ((not directory) "  ")
                         ((member (car entry) project-tree--open) "- ")
                         (else "+ "))
                   (file-name-nondirectory file)
                   (if directory "/" ""))))

(define (project-tree--draw)
  "Draw the tree in the current buffer, keeping the line of point."
  (let ((line (line-number-at-pos)))
    (set! project-tree--entries (project-tree--list project-tree--root 0))
    (set-buffer-read-only #f)
    (erase-buffer)
    (insert project-tree--root)
    (for-each (lambda (entry) (insert "\n" (project-tree--line entry))) project-tree--entries)
    (set-buffer-read-only #t)
    (set-buffer-modified-p #f)
    (goto-char (point-min))
    (forward-line (- line 1))))

(define (project-tree--window)
  "Return the window showing the tree, or #f."
  (get-buffer-window "*Project Tree*"))

(define (project-tree--show)
  "Show the tree in a new window on the left and select it.
Return the window that now shows the buffer that was selected."
  (split-window 'right)
  (switch-to-buffer "*Project Tree*")
  (window-resize (selected-window) (- project-tree-window-width (window-total-width (selected-window))) #t)
  (set-window-dedicated-p (selected-window) #t)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("n" next-line) ("p" previous-line) ("RET" project-tree-visit)
              ("f" project-tree-visit) ("b" project-tree-close-directory)
              ("g" project-tree-revert) ("q" project-tree-quit)))
  (let ((tree (selected-window)))
    (other-window 1)
    (let ((moved (selected-window)))
      (select-window tree)
      moved)))

(define (project-tree-text mode directory)
  "Show or hide the tree window as MODE (`toggle', `focus' or `set') says, with DIRECTORY as the root."
  (let ((window (project-tree--window))
        (previous (selected-window)))
    (if (and window (eq? mode 'toggle))
        (delete-window window)
        (let ((root (if (or (eq? mode 'set) (not window) (not (equal? directory "")))
                        (project-tree--resolve directory)
                        project-tree--root)))
          (if window (select-window window) (set! previous (project-tree--show)))
          (set! project-tree--root root)
          (project-tree--draw)
          (unless (eq? mode 'focus)
            (select-window previous))))
    #f))

(define (project-tree--entry)
  "Return the entry of the line of point, or signal an error."
  (let ((index (- (line-number-at-pos) 2)))
    (if (and (>= index 0) (< index (length project-tree--entries)))
        (list-ref project-tree--entries index)
        (error "No file on this line"))))

(define-command (project-tree-visit)
  "Open or close the directory of this line, or visit its file in another window."
  (let ((entry (project-tree--entry)))
    (if (caddr entry)
        (begin
          (set! project-tree--open
                (if (member (car entry) project-tree--open)
                    (filter (lambda (d) (not (equal? d (car entry)))) project-tree--open)
                    (cons (car entry) project-tree--open)))
          (project-tree--draw))
        (begin
          (other-window 1)
          (find-file (car entry))))
    #f))

(define-command (project-tree-close-directory)
  "Close the directory of this line."
  (let ((entry (project-tree--entry)))
    (set! project-tree--open (filter (lambda (d) (not (equal? d (car entry)))) project-tree--open))
    (project-tree--draw)
    #f))

(define-command (project-tree-revert)
  "Read the directories of the tree again."
  (project-tree--draw)
  #f)

(define-command (project-tree-quit)
  "Leave the tree and return to the other window."
  (other-window 1)
  #f)

(provide 'project-tree)

;;; project-tree.scm ends here

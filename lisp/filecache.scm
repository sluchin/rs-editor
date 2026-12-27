;;; filecache.scm --- open files by their names without their directories -*- scheme -*-

;; Emacs の filecache.el に当たるもの. (require 'filecache) で読む.

(define file-cache-alist '()
  "A list of (NAME DIRECTORY ...): the directories in which each file name of the cache is.")

(define file-cache-save-file "~/.rseditor.d/filecache"
  "The file in which `file-cache-save-to-file' keeps the cache.")

(define (file-cache--add file)
  "Add FILE, an absolute name, to the cache."
  (let* ((name (file-name-nondirectory file))
         (directory (file-name-directory file))
         (entry (assoc name file-cache-alist)))
    (cond ((not entry) (set! file-cache-alist (cons (list name directory) file-cache-alist)))
          ((not (member directory (cdr entry)))
           (set! file-cache-alist
                 (cons (cons name (cons directory (cdr entry)))
                       (filter (lambda (e) (not (equal? (car e) name))) file-cache-alist)))))))

(define-command (file-cache-add-directory-recursively . args)
  "Add the files under DIRECTORY to the cache.
ARGS is optionally the directory."
  (let* ((directory (if (pair? args) (car args) (read-file-name "Add directory: ")))
         (files (filter (lambda (file) (not (file-directory? file)))
                        (directory-files-recursively (expand-file-name directory) ""))))
    (for-each file-cache--add files)
    (message "Filecache: %d files added" (length files))))

(define-command (file-cache-add-dir-from-file . args)
  "Add the files of the directories named in FILE, one on each line.
ARGS is optionally the file."
  (let ((file (if (pair? args) (car args) (read-file-name "Directory list: "))))
    (for-each (lambda (line)
                (unless (equal? (string-trim line) "")
                  (file-cache-add-directory-recursively (string-trim line))))
              (split-string (read-file-string (expand-file-name file)) "\n"))))

(define-command (file-cache-save-to-file)
  "Write the cache to `file-cache-save-file'."
  (let ((file (expand-file-name file-cache-save-file)))
    (make-directory (file-name-directory file) #t)
    (write-file-string file (format "%S\n" file-cache-alist))
    (message "Filecache saved")))

(define-command (file-cache-recovery-from-file)
  "Read the cache from `file-cache-save-file'."
  (set! file-cache-alist (read (read-file-string (expand-file-name file-cache-save-file))))
  (message "Filecache: %d names" (length file-cache-alist)))

(define-command (file-cache-clear-cache)
  "Forget all the files of the cache."
  (set! file-cache-alist '())
  (message "Filecache cleared"))

(define-command (file-cache-find-file . args)
  "Open a file of the cache, chosen by its name and then, if there are several, by its directory.
ARGS is optionally the name."
  (let* ((name (if (pair? args) (car args) (completing-read "Cached file: " (map car file-cache-alist) #f #t)))
         (entry (or (assoc name file-cache-alist) (user-error "%s is not in the file cache" name)))
         (directory (if (null? (cddr entry))
                        (cadr entry)
                        (completing-read "Directory: " (cdr entry) #f #t))))
    (find-file (string-append directory name))))

(provide 'filecache)

;;; filecache.scm ends here

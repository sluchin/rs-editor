;;; etags.scm --- find definitions in a tags table -*- scheme -*-

;; Emacs の etags.el のうち, TAGS ファイルから定義を探す部分. 起動のときに読む (core/src/scheme/loadup.rs).

(define tags-file-name #f
  "The tags file that `xref-find-definitions' looks in, or #f.")

(define-command (visit-tags-table . args)
  "Look for definitions in the tags file FILE.  ARGS is optionally FILE."
  (let* ((given (if (pair? args)
                    (car args)
                    (read-file-name "Visit tags table (default TAGS): " (dired--default-directory))))
         (name (expand-file-name given))
         (file (if (file-directory? name) (string-append (file-name-as-directory name) "TAGS") name)))
    (unless (file-exists? file) (error "File %s does not exist" file))
    (set! tags-file-name file)
    #f))

(define (etags--identifier text)
  "Return the last identifier of TEXT, the part of a line before the tag."
  (if (string-match "\\([A-Za-z0-9_?!*<>=/:-]+\\)[^A-Za-z0-9_?!*<>=/:-]*$" text)
      (match-string 1 text)
      #f))

(define (etags--tag line)
  "Return (NAME LINE-NUMBER) for the LINE of a tags file, or #f."
  (let ((parts (split-string line (char-to-string 127))))
    (if (< (length parts) 2)
        #f
        (let* ((rest (split-string (cadr parts) (char-to-string 1)))
               (named (= (length rest) 2))
               (name (if named (car rest) (etags--identifier (car parts))))
               (place (car (split-string (if named (cadr rest) (car rest)) ","))))
          (list name (string->number place))))))

(define (etags-definition name)
  "Return (FILE LINE) of the definition of NAME in `tags-file-name', or #f."
  (and tags-file-name
       (file-exists? tags-file-name)
       (let ((directory (file-name-directory tags-file-name)))
         (let loop ((sections (split-string (read-file-string tags-file-name)
                                            (string-append (char-to-string 12) "\n"))))
           (if (null? sections)
               #f
               (let* ((lines (split-string (car sections) "\n"))
                      (tags (filter (lambda (tag) (and tag (equal? (car tag) name)))
                                    (map etags--tag (cdr lines)))))
                 (if (null? tags)
                     (loop (cdr sections))
                     (let ((file (car (split-string (car lines) ","))))
                       (list (if (string-prefix? "/" file) file (string-append directory file))
                             (cadr (car tags)))))))))))

(provide 'etags)

;;; etags.scm ends here

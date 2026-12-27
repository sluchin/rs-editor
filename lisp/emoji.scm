;;; emoji.scm --- insert emoji by their names -*- scheme -*-

;; Emacs の emoji.el のうち, 名前で入れる `C-x 8 e e` (emoji-insert) と `C-x 8 e s` (emoji-search),
;; 最近使ったものの `C-x 8 e r` (emoji-recent).

(define emoji--recent '()
  "A list of (NAME EMOJI) of the emoji inserted last, newest first.")

(define (emoji--insert entry)
  "Insert the emoji of ENTRY, a list of (NAME EMOJI), and remember it."
  (set! emoji--recent
        (cons entry (filter (lambda (e) (not (equal? e entry))) emoji--recent)))
  (insert (cadr entry)))

(define (emoji--read prompt choices)
  "Read with PROMPT the name of one of CHOICES, a list of (NAME EMOJI), and return that entry."
  (let* ((labels (map (lambda (entry) (string-append (car entry) " " (cadr entry))) choices))
         (answer (completing-read prompt labels #f #t)))
    (let loop ((labels labels) (choices choices))
      (cond ((null? labels) (user-error "No emoji named %s" answer))
            ((equal? (car labels) answer) (car choices))
            (else (loop (cdr labels) (cdr choices)))))))

(define-command (emoji-insert)
  "Insert an emoji chosen by its name."
  (emoji--insert (emoji--read "Emoji: " (emoji-names))))

(define-command (emoji-recent)
  "Insert one of the emoji inserted last."
  (when (null? emoji--recent) (user-error "No recent emoji"))
  (emoji--insert (emoji--read "Recent emoji: " emoji--recent)))

(global-set-key "C-x 8 e e" 'emoji-insert)
(global-set-key "C-x 8 e s" 'emoji-insert)
(global-set-key "C-x 8 e r" 'emoji-recent)

(provide 'emoji)

;;; emoji.scm ends here

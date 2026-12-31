;;; agent-shell-markdown.scm --- showing the Markdown of agents -*- scheme -*-

;; agent-shell (agent-shell.scm の始めを参照) の Markdown の表示に当たる. 記号を取り, 色を付ける.
;; 起動のときに読む (core/src/scheme/loadup.rs).

(define agent-shell-render-markdown #t
  "Non-nil means the messages of agents are shown without the marks of Markdown, in colors.")

(define agent-shell--markdown-inline
  "`([^`]+)`|\\*\\*([^*]+)\\*\\*|\\[([^\\]]+)\\]\\(([^)]+)\\)")

(define (agent-shell--markdown-line line at)
  "Return (TEXT SPANS) of LINE, shown at AT."
  (let loop ((rest line) (at at) (parts '()) (spans '()))
    (let ((found (regexp-match-positions agent-shell--markdown-inline rest)))
      (if (not found)
          (list (apply string-append (reverse (cons rest parts))) (reverse spans))
          (let* ((whole (car found))
                 (group (lambda (n)
                          (let ((range (list-ref found n)))
                            (and range (substring rest (car range) (cadr range))))))
                 (code (group 1))
                 (bold (group 2))
                 (before (substring rest 0 (car whole)))
                 (shown (cond (code code)
                              (bold bold)
                              (else (string-append (group 3) " (" (group 4) ")"))))
                 (from (+ at (string-length before)))
                 (span (cond (code (list from (+ from (string-length shown)) "constant"))
                             (bold (list from (+ from (string-length shown)) "term-bold"))
                             (else (list (+ from (string-length (group 3)) 1)
                                         (+ from (string-length shown))
                                         "comment")))))
            (loop (substring rest (cadr whole) (string-length rest))
                  (+ from (string-length shown))
                  (cons shown (cons before parts))
                  (cons span spans)))))))

(define (agent-shell--markdown text)
  "Return (PLAIN SPANS): TEXT without the marks of Markdown, and the colors, each (START END FACE)."
  (if (not agent-shell-render-markdown)
      (list text '())
      (let loop ((lines (split-string text "\n")) (at 0) (fence #f) (shown '()) (spans '()))
        (if (null? lines)
            (list (string-join (reverse shown) "\n") spans)
            (let ((line (car lines)))
              (cond ((regexp-match "^ *```" line)
                     (loop (cdr lines) at (not fence) shown spans))
                    (fence
                     (loop (cdr lines) (+ at (string-length line) 1) fence (cons line shown)
                           (cons (list at (+ at (string-length line)) "string") spans)))
                    (else
                     (let* ((heading (regexp-match "^#{1,6} +(.*)$" line))
                            (parsed (agent-shell--markdown-line (if heading (cadr heading) line) at))
                            (plain (car parsed))
                            (end (+ at (string-length plain))))
                       (loop (cdr lines) (+ end 1) fence (cons plain shown)
                             (append spans
                                     (if heading (list (list at end "term-bold")) (cadr parsed))))))))))))

(provide 'agent-shell-markdown)

;;; agent-shell-markdown.scm ends here

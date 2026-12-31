;;; agent-shell-viewport.scm --- composing, reading and completing prompts -*- scheme -*-

;; agent-shell (agent-shell.scm の始めを参照) の, 入力の補完, 組み立てる画面 (compose),
;; やり取りを 1 つずつ読む画面 (viewport), `agent-shell-send-dwim'.
;; 起動のときに読む (core/src/scheme/loadup.rs).

;;; 補完

(define (agent-shell--project-files directory)
  "Return the files of DIRECTORY, those that git knows of if it is a repository."
  (let ((result (call-shell-command "git ls-files --cached --others --exclude-standard"
                                    #f directory)))
    (if (= (car result) 0)
        (agent-shell--lines (string-trim (cadr result)))
        (filter (lambda (name) (not (member name '("." ".."))))
                (directory-files directory)))))

(define (agent-shell--completion)
  "Return (START END CANDIDATES) for the `/command' or `@file' before point, or #f."
  (let ((input (marker-position agent-shell--input-marker))
        (end (point)))
    (and (>= end input)
         (let* ((text (buffer-substring input end))
                (command (regexp-match-positions "^/[^ \n]*$" text))
                (file (and (not command) (regexp-match-positions "(?:^|[ \n])(@[^ \n]*)$" text))))
           (cond (command
                  (list input end
                        (map (lambda (command) (string-append "/" (car command)))
                             (acp--commands))))
                 (file
                  (list (+ input (car (cadr file))) end
                        (map (lambda (name) (string-append "@" name))
                             (agent-shell--project-files agent-shell--directory))))
                 (else #f))))))

(define (agent-shell--complete)
  "Complete the `/command' or `@file' before point and return #t, or return #f."
  (let ((found (agent-shell--completion)))
    (and found
         (begin (completion-in-region (car found) (cadr found) (caddr found))
                #t))))

;;; 組み立てる画面

(define agent-shell--compose-shell #f)

(define (agent-shell--compose-open text)
  (let ((shell (agent-shell--shell-buffer)))
    (set! agent-shell--compose-shell shell)
    (get-buffer-create "*agent-shell compose*")
    (switch-to-buffer-other-window "*agent-shell compose*")
    (erase-buffer)
    (insert text)
    (local-set-key "C-c C-c" 'agent-shell-compose-send)
    (local-set-key "C-c C-k" 'agent-shell-compose-cancel)
    (message "Send with C-c C-c, cancel with C-c C-k")))

(define-command (agent-shell-prompt-compose)
  "Write a prompt in a buffer of its own.  An active region starts it."
  (agent-shell--compose-open
   (if (region-active-p) (buffer-substring (region-beginning) (region-end)) "")))

(define-command (agent-shell-compose-send)
  "Send the composed prompt to the shell, or queue it while the agent is busy."
  (let ((text (string-trim (buffer-string)))
        (shell agent-shell--compose-shell))
    (when (equal? text "") (user-error "No prompt given"))
    (unless (and shell (get-buffer shell)) (user-error "No shell to send to"))
    (kill-buffer "*agent-shell compose*")
    (switch-to-buffer shell)
    (agent-shell--ensure-agent shell)
    (goto-char (point-max))
    (agent-shell--clear-input)
    (insert text)
    (agent-shell--submit-with agent-shell--queue)))

(define-command (agent-shell-compose-cancel)
  "Close the composed prompt without sending it."
  (kill-buffer "*agent-shell compose*"))

;;; 読む画面

(define agent-shell--view-shell #f)
(define agent-shell--view-index 0)

(define (agent-shell--interactions shell)
  "Return the texts of the prompts of SHELL with their answers, oldest first."
  (agent-shell--select shell)
  (with-current-buffer shell
    (let loop ((fragments agent-shell--fragments)
               (end (marker-position agent-shell--prompt-marker))
               (texts '()))
      (cond ((null? fragments) texts)
            ((eq? (agent-shell--kind (car fragments)) 'input)
             (let ((start (agent-shell--start (car fragments))))
               (loop (cdr fragments) start
                     (cons (string-trim (buffer-substring start end)) texts))))
            (else (loop (cdr fragments) end texts))))))

(define (agent-shell--view-show index)
  "Show the interaction INDEX of the viewed shell."
  (unless (get-buffer agent-shell--view-shell) (user-error "The shell is gone"))
  (let ((texts (agent-shell--interactions agent-shell--view-shell)))
    (when (null? texts) (user-error "No interaction yet"))
    (set! agent-shell--view-index (max 0 (min index (- (length texts) 1))))
    (get-buffer-create "*agent-shell viewport*")
    (switch-to-buffer "*agent-shell viewport*")
    (set-inhibit-read-only #t)
    (set-buffer-read-only #f)
    (erase-buffer)
    (insert (list-ref texts agent-shell--view-index) "\n")
    (set-inhibit-read-only #f)
    (set-buffer-read-only #t)
    (goto-char (point-min))
    (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
              '(("n" agent-shell-viewport-next) ("p" agent-shell-viewport-previous)
                ("r" agent-shell-viewport-reply) ("q" agent-shell-viewport-quit)))
    (message "%s/%s  n: next, p: previous, r: reply, q: quit"
             (+ agent-shell--view-index 1) (length texts))))

(define-command (agent-shell-viewport)
  "Read the interactions of the shell one at a time, the latest first."
  (let ((shell (or (agent-shell--existing) (user-error "No agent shell"))))
    (set! agent-shell--view-shell shell)
    (agent-shell--view-show (- (length (agent-shell--interactions shell)) 1))))

(define-command (agent-shell-viewport-next)
  "Show the next interaction."
  (agent-shell--view-show (+ agent-shell--view-index 1)))

(define-command (agent-shell-viewport-previous)
  "Show the previous interaction."
  (agent-shell--view-show (- agent-shell--view-index 1)))

(define-command (agent-shell-viewport-reply)
  "Compose a reply to the shell that is read."
  (switch-to-buffer agent-shell--view-shell)
  (agent-shell--compose-open ""))

(define-command (agent-shell-viewport-quit)
  "Return to the shell."
  (switch-to-buffer agent-shell--view-shell)
  (kill-buffer "*agent-shell viewport*"))

;;; 場面に応じた送り方

(define (agent-shell--error-context)
  "Return the message of the error on this line and the line it points at, or #f."
  (let ((hit (compile--line-hit)))
    (and hit
         (let* ((message (buffer-substring (line-beginning-position) (line-end-position)))
                (file (car hit))
                (path (if (string-prefix? "/" file)
                          file
                          (string-append next-error-directory file)))
                (text (agent-shell--file-text path))
                (source (and text (agent-shell--lines-from text (cadr hit) 1))))
           (string-append path ":" (number->string (cadr hit)) "\n\nError: " message "\n"
                          (if source (string-append "\n```\n" source "\n```\n") ""))))))

(define-command (agent-shell-send-dwim)
  "Put into the agent input what suits the place.
That is the region, the error on the line of a compilation or grep buffer, or the current line."
  (let ((context (and (not (region-active-p)) (agent-shell--error-context))))
    (if context
        (agent-shell--insert-context context)
        (agent-shell-send-region))))

(provide 'agent-shell-viewport)

;;; agent-shell-viewport.scm ends here

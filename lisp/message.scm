;;; message.scm --- composing and sending mail -*- scheme -*-

;; Emacs の message.el のうち, 下書きと, sendmail での送信. 受信, 添付, SMTP は無い.

(define sendmail-program "/usr/sbin/sendmail"
  "The program that sends mail; it reads the recipients from the message (the -t option).")

(define mail-header-separator "--text follows this line--"
  "The line that separates the headers from the text of a message being composed.")

(define message--keys
  '(("C-c C-c" message-send-and-exit) ("C-c C-s" message-send) ("C-c C-k" message-kill-buffer)
    ("C-c C-f C-t" message-goto-to) ("C-c C-f C-s" message-goto-subject)
    ("C-c C-f C-c" message-goto-cc) ("C-c C-b" message-goto-body)))

(define (message--setup to subject)
  "Fill the current buffer with the headers of a new message to TO about SUBJECT."
  (set-major-mode-name 'message-mode)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) message--keys)
  (delete-region (point-min) (point-max))
  (insert "To: " to "\nSubject: " subject "\n"
          (if (equal? user-mail-address "") "" (string-append "From: " user-mail-address "\n"))
          mail-header-separator "\n")
  (set-buffer-modified-p #f)
  (cond ((equal? to "") (message-goto-to))
        ((equal? subject "") (message-goto-subject))
        (else (message-goto-body))))

(define (message--compose switch args)
  (let ((exists (get-buffer "*unsent mail*")))
    (switch "*unsent mail*")
    (when (or (not exists)
              (not (buffer-modified-p))
              (y-or-n-p "Unsent message being composed; erase it? "))
      (message--setup (if (pair? args) (car args) "")
                      (if (and (pair? args) (pair? (cdr args))) (cadr args) "")))))

(define-command (compose-mail . args)
  "Start composing a mail message.
ARGS is optionally the recipient and the subject."
  (message--compose switch-to-buffer args))

(define-command (compose-mail-other-window . args)
  "Like `compose-mail', but edit the message in another window.
ARGS is optionally the recipient and the subject."
  (message--compose switch-to-buffer-other-window args))

(define (message--goto-header name)
  "Move to the end of the header NAME, adding it to the headers if it is missing."
  (goto-char (point-min))
  (unless (re-search-forward (string-append "^" name ":") #f #t)
    (re-search-forward (string-append "^" (regexp-quote mail-header-separator) "$"))
    (beginning-of-line)
    (insert name ": \n")
    (backward-char 1))
  (end-of-line))

(define-command (message-goto-to)
  "Move to the To header."
  (message--goto-header "To"))

(define-command (message-goto-subject)
  "Move to the Subject header."
  (message--goto-header "Subject"))

(define-command (message-goto-cc)
  "Move to the Cc header."
  (message--goto-header "Cc"))

(define-command (message-goto-body)
  "Move to the beginning of the message text."
  (goto-char (point-min))
  (re-search-forward (string-append "^" (regexp-quote mail-header-separator) "\n")))

(define (message--encode-header line)
  (if (string-match "^Subject: " line)
      (string-append "Subject: " (mail-encode-header (substring line 9 (string-length line))))
      line))

(define (message--assemble text)
  "Return the message to give `sendmail-program' for the draft TEXT."
  (let loop ((lines (split-string text "\n")) (headers '()))
    (cond ((null? lines) (user-error "The header separator line is missing"))
          ((equal? (car lines) mail-header-separator)
           (when (null? (filter (lambda (line) (string-match "^\\(To\\|Cc\\|Bcc\\): *[^ ]" line)) headers))
             (user-error "No recipient"))
           (string-append
            (string-join
             (append (map message--encode-header
                          ;; 値の無い見出し (空の Cc など) は送らない
                          (filter (lambda (line) (not (string-match "^[A-Za-z-]+: *$" line)))
                                  (reverse headers)))
                     '("MIME-Version: 1.0"
                       "Content-Type: text/plain; charset=utf-8"
                       "Content-Transfer-Encoding: 8bit"
                       ""))
             "\n")
            "\n"
            (string-join (cdr lines) "\n")
            "\n"))
          (else (loop (cdr lines) (cons (car lines) headers))))))

(define-command (message-send)
  "Send the message in the current buffer with `sendmail-program'."
  (let ((result (call-shell-command
                 (string-append (shell-quote-argument sendmail-program) " -t -oi")
                 (message--assemble (buffer-substring (point-min) (point-max)))
                 #f)))
    (unless (= (car result) 0)
      (error "Sending failed: %s" (string-trim (cadr result))))
    (set-buffer-modified-p #f)
    (message "Sending...done")))

(define-command (message-send-and-exit)
  "Send the message and bury its buffer."
  (message-send)
  (bury-buffer))

(define-command (message-kill-buffer)
  "Kill the buffer of the message, asking first if it was edited."
  (when (or (not (buffer-modified-p))
            (y-or-n-p "Message modified; kill anyway? "))
    (set-buffer-modified-p #f)
    (kill-buffer (buffer-name))))

(global-set-key "C-x m" 'compose-mail)
(global-set-key "C-x 4 m" 'compose-mail-other-window)

(provide 'message)

;;; message.scm ends here

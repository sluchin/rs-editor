;;; agent-terminal.scm --- sending text to an agent that runs in a terminal -*- scheme -*-

;; `claude' などの端末で動くエージェントに, エディタの内容を送る. 起動のときに読む
;; (core/src/scheme/loadup.rs). 送り先は, `M-x term' の端末が動いていればそこ, 無ければ画面の下の
;; ターミナル. Enter は送らないので, 内容を確かめてから送れる.

(define (agent-terminal--paste text)
  "Return TEXT as a bracketed paste, so that its newlines do not submit it."
  (let ((escape (char-to-string 27)))
    (string-append escape "[200~"
                   ;; 貼り付けの終わりの印を, 中身に紛れ込ませない
                   (string-join (split-string text escape) "")
                   escape "[201~")))

(define (agent-terminal--send text)
  "Send TEXT to the agent in the terminal."
  (let ((data (agent-terminal--paste text)))
    (cond ((and (get-buffer "*terminal*")
                (with-current-buffer "*terminal*" (shell--send data)))
           (message "Sent to *terminal*"))
          (project-tree-in-window (user-error "Start the agent with M-x term first"))
          (else (terminal-send data)))))

(define-command (agent-terminal-send-dwim)
  "Send to the agent in the terminal what suits the place.
That is the region, the error on the line of a compilation or grep buffer, or the current line."
  (agent-terminal--send
   (or (and (not (region-active-p)) (agent-shell--error-context))
       (agent-shell--region-context))))

(define-command (agent-terminal-send-file)
  "Send the name of the current file to the agent in the terminal."
  (agent-terminal--send
   (string-append (or (buffer-file-name) (user-error "This buffer is not visiting a file")) " ")))

(provide 'agent-terminal)

;;; agent-terminal.scm ends here

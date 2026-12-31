;;; shell.scm --- run a shell in a buffer -*- scheme -*-

;; Emacs の shell.el と comint.el に当たるもの (`M-x shell`). シェルは疑似端末で裏で動かし (`core/src/process.rs`),
;; 出力をバッファに入れる. 行はバッファで編集し, RET で送る.

(define explicit-shell-file-name #f
  "The shell that `shell' runs.  #f means the shell of the SHELL environment variable.")

(define shell-prompt-pattern "^[^#$%>\n]*[#$%>] *"
  "Regexp matching the prompt, removed from an old line that is sent again.")

(define shell-input-history '()
  "The lines that were sent to shells, the newest first.")

(define shell--history-index -1)

(define (shell--mark-position)
  "Return the position where the input of the current buffer starts."
  (let ((mark (shell--mark)))
    (unless mark (error "Current buffer has no process"))
    (marker-position mark)))

(define (shell--input)
  "Return the input after the output of the shell."
  (buffer-substring (shell--mark-position) (point-max)))

(define (shell--replace-input text)
  "Replace the input with TEXT, and move to its end."
  (delete-region (shell--mark-position) (point-max))
  (goto-char (point-max))
  (insert text))

(define (shell--send-text string)
  "Send STRING to the shell of the current buffer."
  (unless (shell--send string)
    (error "Current buffer has no process")))

(define (shell--follow-cd line)
  "Change the directory of the buffer as the command LINE changes that of the shell."
  (let ((words (split-string line)))
    (when (and (pair? words) (equal? (car words) "cd") (<= (length words) 2))
      (let* ((target (if (null? (cdr words)) "~" (cadr words)))
             (directory (expand-file-name target (shell--directory))))
        (when (file-directory? directory)
          (set-buffer-directory directory))))))

(define (shell--directory)
  "Return the directory of the current *shell* buffer."
  (or (buffer-default-directory) (compile--default-directory)))

(define-command (shell-send-input . args)
  "Send the input after the last output to the shell.
On an earlier line, send that line again without its prompt.
ARGS is ignored."
  (let ((start (shell--mark-position)))
    (if (< (point) start)
        (let ((line (buffer-substring (line-beginning-position) (line-end-position))))
          (goto-char (point-max))
          (shell--replace-input
           (if (string-match shell-prompt-pattern line) (substring line (match-end 0)) line)))
        (goto-char (point-max))))
  (let ((line (shell--input)))
    (unless (equal? (string-trim line) "")
      (set! shell-input-history (cons line shell-input-history)))
    (set! shell--history-index -1)
    (insert "\n")
    (marker-set (shell--mark) (point-max))
    (shell--follow-cd line)
    (shell--send-text (string-append line "\n")))
  #f)

(define-command (shell-previous-input . args)
  "Replace the input with the previous line of the history.
ARGS is ignored."
  (when (< (+ shell--history-index 1) (length shell-input-history))
    (set! shell--history-index (+ shell--history-index 1))
    (shell--replace-input (list-ref shell-input-history shell--history-index)))
  #f)

(define-command (shell-next-input . args)
  "Replace the input with the next line of the history.
ARGS is ignored."
  (cond ((> shell--history-index 0)
         (set! shell--history-index (- shell--history-index 1))
         (shell--replace-input (list-ref shell-input-history shell--history-index)))
        ((= shell--history-index 0)
         (set! shell--history-index -1)
         (shell--replace-input "")))
  #f)

(define-command (shell-beginning-of-line . args)
  "Move to the beginning of the line, or to the start of the input if point is in it.
ARGS is ignored."
  (let ((start (shell--mark-position)))
    (if (and (>= (point) start) (>= start (line-beginning-position)))
        (goto-char start)
        (beginning-of-line)))
  #f)

(define-command (shell-kill-input . args)
  "Kill the input after the last output.
ARGS is ignored."
  (kill-region (shell--mark-position) (point-max))
  #f)

(define-command (shell-interrupt . args)
  "Interrupt the command that the shell is running (send C-c).
ARGS is ignored."
  (shell--send-text (char-to-string 3))
  #f)

(define-command (shell-send-eof . args)
  "Send an end of file (C-d) to the shell.
ARGS is ignored."
  (shell--send-text (char-to-string 4))
  #f)

(define-command (shell-delchar-or-send-eof . args)
  "Delete the next character, or send an end of file at the end of the buffer.
ARGS is ignored."
  (if (= (point) (point-max))
      (shell-send-eof)
      (delete-char 1))
  #f)

(define (shell--insert-output mark output exited . ignored)
  "Insert OUTPUT of the shell at MARK, before the input; EXITED means that the shell has finished.
IGNORED is the exit status."
  (let ((text (if exited (string-append output "\nProcess shell finished\n") output))
        (point (point))
        (start (marker-position mark)))
    (goto-char start)
    ;; マーカーより後ろ (入力中の文字) の前に入れ, マーカーを出力の後ろへ進める
    (insert text)
    (marker-set mark (+ start (string-length text)))
    (goto-char (if (>= point start) (+ point (string-length text)) point))
    (when exited (marker-release mark))))

(define (shell-tick)
  "Insert the pending output of the shells into their buffers.  Return the number of buffers changed."
  (let ((pending (shell--read)))
    ;; 1 つのバッファで失敗しても, 読み終えたほかのバッファの出力は失わない
    (for-each (lambda (entry)
                (idle--call
                 (lambda ()
                   (with-current-buffer (car entry)
                     (case (major-mode-name)
                       ((eshell-mode) (apply eshell--insert-output (cddr entry)))
                       ((term-mode) (apply term--insert-output (cddr entry)))
                       ((compilation-mode) (apply compilation--insert-output (cddr entry)))
                       (else (apply shell--insert-output (cdr entry))))))))
              pending)
    ;; ウィンドウの大きさが変わっていれば, 端末の大きさを合わせる
    (when (term--running-p) (term--fit))
    (+ (length pending) (grep--tick))))

(define (shell--setup-keys)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("RET" shell-send-input) ("M-p" shell-previous-input) ("M-n" shell-next-input)
              ("C-a" shell-beginning-of-line) ("C-d" shell-delchar-or-send-eof)
              ("C-c C-c" shell-interrupt) ("C-c C-d" shell-send-eof)
              ("C-c C-u" shell-kill-input))))

(define-command (shell . args)
  "Run an inferior shell, with input and output through the buffer *shell*.
RET sends the input, M-p and M-n go through the previous inputs, C-c C-c interrupts,
and C-c C-d sends an end of file.  With a prefix argument, read the name of the buffer.
ARGS is optionally the buffer name."
  (let ((name (cond ((pair? args) (car args))
                    ((current-prefix-arg)
                     (let ((default (generate-new-buffer-name "*shell*")))
                       (completing-read (format "Shell buffer (default %s): " default)
                                        (buffer-list) #f #f #f #f default)))
                    (else "*shell*")))
        (directory (expand-file-name (compile--default-directory))))
    (switch-to-buffer name)
    (unless (shell--mark)
      (set-major-mode-name 'shell-mode)
      (shell--setup-keys)
      (set-buffer-directory directory)
      (goto-char (point-max))
      (shell--start directory (or explicit-shell-file-name ""))
      (shell--set-mark (point-marker)))
    #f))

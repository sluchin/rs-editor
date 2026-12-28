;;; term.scm --- a terminal emulator in a buffer -*- scheme -*-

;; Emacs の term.el に当たるもの (`M-x term`). 端末の解釈は `core/src/term.rs` が受け持つ.
;; char mode では, キーをそのままプログラムに送る (`core/src/command_loop.rs`). line mode では, 行をバッファで編集して RET で送る.

(define explicit-term-file-name #f
  "The program that `term' offers to run.  #f means the shell of the SHELL environment variable.")

(define term-input-history '()
  "The lines that were sent in line mode, the newest first.")

(define term--history-index -1)

(define (term--window)
  "Return the size of the selected window, as (LINES COLUMNS)."
  (condition-case e (term--window-size) (error '(24 80))))

(define (term--show top)
  "Put the line at the position TOP at the top of the window.  #f for TOP does nothing."
  (when (and top (equal? (buffer-name) (window-buffer)))
    (let ((point (point)))
      (goto-char top)
      (condition-case e (recenter 0) (error #f))
      (goto-char point))))

(define (term--fit)
  "Make the terminal of the current buffer as large as the selected window."
  (term--show (apply term--resize (term--window))))

(define (term--insert-output output exited . ignored)
  "Show OUTPUT of the program of the terminal; EXITED means that it has finished.
IGNORED is the exit status."
  (term--show (term--output output))
  (when exited
    (set-buffer-read-only #f)
    (goto-char (point-max))
    (insert "\nProcess terminal finished\n")))

(define (term--send string)
  "Send STRING to the program of the current terminal."
  (unless (shell--send string)
    (error "Current buffer has no process")))

(define-command (term-line-mode . args)
  "Switch to line mode: edit the line in the buffer, and send it with RET.
ARGS is ignored."
  (term--line-mode #t)
  (message "Line mode")
  #f)

(define-command (term-char-mode . args)
  "Switch to char mode: send each key to the program, except for M-x, M-: and the C-c prefix.
The input that was not sent in line mode is sent.  ARGS is ignored."
  (let ((input (term--line-mode #f)))
    (unless (equal? input "") (term--send input)))
  (message "Char mode")
  #f)

(define-command (term-send-input . args)
  "Send the line that was typed in line mode to the program.
ARGS is ignored."
  (let ((line (term--take-input)))
    (unless (equal? (string-trim line) "")
      (set! term-input-history (cons line term-input-history)))
    (set! term--history-index -1)
    (term--send (string-append line "\r")))
  #f)

(define (term--replace-input text)
  "Replace the input of line mode with TEXT."
  (term--take-input)
  (goto-char (point-max))
  (insert text))

(define-command (term-previous-input . args)
  "Replace the input with the previous line of the history.
ARGS is ignored."
  (when (< (+ term--history-index 1) (length term-input-history))
    (set! term--history-index (+ term--history-index 1))
    (term--replace-input (list-ref term-input-history term--history-index)))
  #f)

(define-command (term-next-input . args)
  "Replace the input with the next line of the history.
ARGS is ignored."
  (cond ((> term--history-index 0)
         (set! term--history-index (- term--history-index 1))
         (term--replace-input (list-ref term-input-history term--history-index)))
        ((= term--history-index 0)
         (set! term--history-index -1)
         (term--replace-input "")))
  #f)

(define-command (term-interrupt-subjob . args)
  "Interrupt the program that the terminal is running (send C-c).
ARGS is ignored."
  (term--send (char-to-string 3))
  #f)

(define-command (term-send-eof . args)
  "Send an end of file (C-d) to the program of the terminal.
ARGS is ignored."
  (term--send (char-to-string 4))
  #f)

(define (term--setup-keys)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding)))
            '(("C-c C-j" term-line-mode) ("C-c C-k" term-char-mode)
              ("C-c C-c" term-interrupt-subjob) ("C-c C-d" term-send-eof)
              ("RET" term-send-input) ("M-p" term-previous-input) ("M-n" term-next-input))))

(define (term--running-p)
  "Return true if the program of the current terminal is running."
  (and (equal? (major-mode-name) 'term-mode) (shell--send "")))

(define-command (term . args)
  "Run a program in a terminal emulator, in the buffer *terminal*.
Keys are sent to the program (char mode).  M-x and M-: stay commands of the editor, and
C-c is the prefix: C-c C-c sends C-c, C-c C-j switches to line mode, C-c C-k back to
char mode, and C-c followed by another key works as C-x followed by it.
ARGS is optionally the program to run."
  (let ((directory (expand-file-name (compile--default-directory)))
        (program (if (pair? args)
                     (car args)
                     (let ((default (or explicit-term-file-name (getenv "SHELL") "/bin/sh")))
                       (read-string (format "Run program (default %s): " default) "" #f default)))))
    (switch-to-buffer "*terminal*")
    (unless (term--running-p)
      (set-buffer-read-only #f)
      (set-major-mode-name 'term-mode)
      (term--setup-keys)
      (set-buffer-directory directory)
      (goto-char (point-max))
      (apply term--start directory (if (equal? program "") "" program) (term--window)))
    #f))

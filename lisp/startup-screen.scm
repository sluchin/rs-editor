;;; startup-screen.scm --- the screen shown at startup -*- scheme -*-

;; Emacs の startup.el の始めの画面に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; ファイルを指定せずに起動したときに出す (--no-splash, -Q か `inhibit-startup-screen' で出さない).

(define inhibit-startup-screen #f
  "Non-nil means not to show the startup screen.")

(define startup--screen-text
  " ____    ____    _____   ____    ___   _____    ___    ____
|  _ \\  / ___|  | ____| |  _ \\  |_ _| |_   _|  / _ \\  |  _ \\
| |_) | \\___ \\  |  _|   | | | |  | |    | |   | | | | | |_) |
|  _ <   ___) | | |___  | |_| |  | |    | |   | |_| | |  _ <
|_| \\_\\ |____/  |_____| |____/  |___|   |_|    \\___/  |_| \\_\\

Welcome to rseditor, an editor that works like Emacs.

C-x C-f  Open a file              C-x C-s  Save the buffer
C-x C-c  Exit                     C-g      Quit the current command
C-h t    Tutorial                 C-h b    List the key bindings
C-h f    Describe a function      C-h v    Describe a variable
M-x      Run a command by name    M-x customize  Change the settings

Type q to close this screen.
To turn it off, put (set! inhibit-startup-screen #t) in the init file.
")

(define-command (display-splash-screen)
  "Show the startup screen."
  (let ((buffer (get-buffer-create "*rseditor*")))
    (switch-to-buffer buffer)
    (set-buffer-read-only #f)
    (erase-buffer)
    (insert startup--screen-text)
    (goto-char (point-min))
    (set-buffer-modified-p #f)
    (set-buffer-read-only #t)
    (local-set-key "q" 'quit-window)))

(define (startup--show-screen)
  "Show the startup screen, unless it is turned off or another buffer is shown already."
  (when (and (not inhibit-startup-screen) (equal? (buffer-name) "*scratch*"))
    (display-splash-screen)))

(provide 'startup-screen)

;;; startup-screen.scm ends here

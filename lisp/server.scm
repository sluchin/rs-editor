;;; server.scm --- let other programs open files in the running editor -*- scheme -*-

;; Emacs の server.el に当たるもの. ソケットと, やり取りの書き方は core/src/server.rs, 頼む側 (`rseditor --client'.
;; Emacs の emacsclient) は core/src/client.rs. 起動のときに読む (core/src/scheme/loadup.rs).

(define server-name "server"
  "The name of the Emacs server, or the path of its socket.
Set it before `server-start'.")

(define server-raise-frame #t
  "If true, raise and select the frame when switching to a buffer for a client.")

(define server-visit-hook '()
  "Hook run when visiting a file for a client of the server.")

(define server-switch-hook '()
  "Hook run when switching to a buffer for a client of the server.")

(define server-after-make-frame-hook '()
  "Hook run when the server creates a client frame.  The created frame is selected.")

(define server-done-hook '()
  "Hook run when done editing a buffer for a client of the server.")

(define server-kill-new-buffers #t
  "Whether to kill the buffers opened for clients when done with them.
Buffers that existed before the client asked for them are only buried.")

(define server-temp-file-regexp "\\`/tmp/Re\\|/draft\\'"
  "Regexp matching names of temporary files.
They are saved without asking, and their buffers are always killed when done.")

(define server-client-instructions #t
  "If true, show instructions on how to exit the client on connection.")

(define server-process #f
  "The path of the socket while the server is running, or #f.")

(define server-clients '()
  "The clients that wait for the editor.
Each is (ID KEYS FRAME): the buffers to edit (see `server--key') and the name of the frame made
for it, or #f.")

(define server--new-buffers '()
  "The keys of the buffers that were opened for clients.")

(define server--nowait-frames '()
  "The names of the frames made for clients that did not wait.")

(define server--daemon #f
  "The name of the server if the editor was started as a daemon, or #f.")

(define server--hidden #f
  "Whether the last window of a daemon is hidden.")

(define server--done-running #f
  "Whether `server--buffer-done' is running.")

(define (daemonp)
  "Return true if the editor was started as a daemon: the name of the server."
  server--daemon)

;;; Buffers and clients

(define (server--key name)
  "Return what identifies the buffer NAME even if it is renamed: its file, or its name."
  (or (buffer-file-name name) name))

(define (server--buffer key)
  "Return the name of the live buffer that `server--key' gave KEY for, or #f."
  (or (find-buffer-visiting key)
      (and (member key (buffer-list)) key)))

(define (server--without item items)
  "Return ITEMS without ITEM."
  (filter (lambda (other) (not (equal? other item))) items))

(define (server--frame-name)
  "Return the name of the selected frame."
  (frame--ensure)
  (car (tab-bar--list-ref frame--list frame--current)))

(define (server--clients-with key)
  "Return the clients that wait for the buffer KEY."
  (filter (lambda (client) (member key (cadr client))) server-clients))

(define (server--add-client id keys frame)
  "Remember the client ID, which waits for KEYS and has FRAME."
  (set! server-clients (append server-clients (list (list id keys frame)))))

(define (server--forget-client id)
  "Forget the client ID and return it, or #f if there is none."
  (let ((client (assoc id server-clients)))
    (when client (set! server-clients (server--without client server-clients)))
    client))

(define (server--delete-client id)
  "Tell the client ID that it is done, forget it and close its frame."
  (let ((client (server--forget-client id)))
    (server--disconnect id)
    (when client (server--close-frame (caddr client)))))

;;; Frames

(define (server--close-frame name)
  "Close the frame NAME, if it still exists.  The last one is hidden if the editor is a daemon."
  (let ((index (and name (frame--index name))))
    (cond ((not index) #f)
          ((pair? (cdr frame--list)) (frame--delete index))
          (else (server--hide-last-frame)))))

(define (server--hide-last-frame)
  "Hide the only frame if the editor is a daemon, and return whether it was hidden."
  (and server--daemon
       (begin
         (frame--ensure)
         (let ((name (server--frame-name)))
           (set! server--hidden #t)
           (frame--set-visible #f)
           (server--frame-deleted name))
         #t)))

(define (server--frame-deleted name)
  "Tell the clients whose frame is NAME that they are done, because it was deleted."
  (set! server--nowait-frames (server--without name server--nowait-frames))
  (for-each (lambda (client) (server--forget-client (car client)) (server--disconnect (car client)))
            (filter (lambda (client) (equal? (caddr client) name)) server-clients)))

(define (server--show-frame create)
  "Show a frame for a client, a new one if CREATE is true.
Return the name of the frame if it was made for the client, else #f."
  (cond (server--hidden
         (set! server--hidden #f)
         (delete-other-windows)
         (frame--set-visible #t)
         (server--frame-name))
        (create
         (make-frame-command)
         (server--frame-name))
        (else
         (when server-raise-frame (frame--set-visible #t))
         #f)))

;;; Requests

(define (server--goto line column)
  "Move point to LINE and COLUMN (from 1), if LINE is not #f."
  (when line
    (goto-char (point-min))
    (forward-line (- line 1))
    (when (and column (> column 0)) (move-to-column (- column 1)))))

(define (server--refresh)
  "Read the file of the current buffer again if it changed, or offer to write it if it is gone."
  (let ((file (buffer-file-name)))
    (cond ((not file) #f)
          ((file-exists? file)
           (unless (verify-visited-file-modtime) (revert-buffer #t (not (buffer-modified-p)))))
          ((y-or-n-p (format "File no longer exists: %s, write buffer to file? " file))
           (write-file file)))))

(define (server--visit file dir)
  "Visit FILE, a list (NAME LINE COLUMN), for a client in the directory DIR.
Return the key of its buffer."
  (let* ((name (apply expand-file-name (car file) (if dir (list dir) '())))
         (old (find-buffer-visiting name))
         (buffer (find-file-noselect name))
         (key (server--key buffer)))
    (with-current-buffer buffer
      (if old
          (server--refresh)
          (set! server--new-buffers (cons key (server--without key server--new-buffers))))
      (server--goto (cadr file) (caddr file))
      (run-hooks 'server-visit-hook))
    key))

(define (server--eval expression id)
  "Evaluate EXPRESSION, a string, and send the value to the client ID."
  (server--send id "-print" (format "%S" (eval (read expression)))))

(define (server--error id text)
  "Show TEXT, send it to the client ID as an error, and finish the client."
  (message "%s" text)
  (server--send id "-error" text)
  (server--delete-client id))

(define (server--request id dir files evals create nowait tty)
  "Do what the client ID asked for.
DIR is its directory, FILES the files to edit, EVALS the expressions to evaluate.  CREATE true
means a new frame, NOWAIT true that the client does not wait, and TTY true that it wants a frame
on its own terminal, which is not supported."
  (condition-case e
      (if tty
          (error "Frames on the terminal of a client are not supported; use rseditor-tui")
          (server--execute id dir files evals create nowait))
    (quit (server--error id "Quit"))
    (error (server--error id (error-message-string e)))))

(define (server--execute id dir files evals create nowait)
  "Visit FILES and evaluate EVALS for the client ID.
DIR, CREATE and NOWAIT are as in `server--request'."
  (let* ((frame (and (or create (pair? files)) (server--show-frame create)))
         (keys (map (lambda (file) (server--visit file dir)) files)))
    ;; フレームを閉じたら (か, 編集を済ませたら) 待つのをやめるように, 先に覚える
    (cond ((not nowait) (server--add-client id keys frame))
          (frame (set! server--nowait-frames (cons frame server--nowait-frames))))
    (for-each (lambda (expression) (server--eval expression id)) evals)
    (when (and create (null? files) (null? evals))
      (switch-to-buffer (get-buffer-create "*scratch*")))
    (when frame (run-hooks 'server-after-make-frame-hook))
    (when (pair? files)
      (server--switch-to (car keys))
      (server--goto (cadr (car files)) (caddr (car files)))
      (run-hooks 'server-switch-hook))
    (cond ((or nowait (and (null? keys) (not frame))) (server--delete-client id))
          ((not server-client-instructions) #f)
          ((pair? keys)
           (message "%s" (substitute-command-keys
                          (translate-message "When done with a buffer, type \\[server-edit]"))))
          (else
           (message "%s" (substitute-command-keys
                          (translate-message "When done with this frame, type \\[delete-frame]")))))))

(define (server-tick)
  "Do what the clients asked for since the last call.  Return the number of requests."
  (let loop ((count 0))
    (let ((event (and server-process (server--next-event))))
      (cond ((not event) count)
            ((null? (cdr event))
             ;; クライアントが, 済む前にいなくなった. バッファは残し, そのフレームは閉じる
             (server--delete-client (car event))
             (loop (+ count 1)))
            (else
             (apply server--request event)
             (loop (+ count 1)))))))

;;; Finishing

(define (server--switch-to key)
  "Select the window that shows the buffer KEY, or show it in the selected window."
  (let* ((buffer (server--buffer key))
         (window (get-buffer-window buffer)))
    (if window (select-window window) (switch-to-buffer buffer))))

(define (server--temp-file-p file)
  "Return true if FILE is a temporary file (`server-temp-file-regexp')."
  (and file (string-match-p server-temp-file-regexp file) #t))

(define (server--next-key key)
  "Return the key of the buffer to edit after KEY for one of its clients, or #f."
  (let loop ((clients (server--clients-with key)))
    (if (null? clients)
        #f
        (let ((rest (cdr (member key (cadr (car clients))))))
          (if (pair? rest) (car rest) (loop (cdr clients)))))))

(define (server--release key)
  "Take the buffer KEY away from its clients.  The clients with no other live buffer are done."
  (for-each
   (lambda (client)
     (let ((keys (filter server--buffer (server--without key (cadr client)))))
       (if (null? keys)
           (server--delete-client (car client))
           (set! server-clients
                 (map (lambda (other)
                        (if (equal? (car other) (car client))
                            (list (car client) keys (caddr client))
                            other))
                      server-clients)))))
   (server--clients-with key)))

(define (server--buffer-done name for-killing)
  "Mark the buffer NAME as done for its clients, and bury or kill it.
FOR-KILLING true means that the buffer is being killed.
Return (NEXT KILLED): the key of the next buffer to edit or #f, and whether the buffer was killed."
  (let* ((key (server--key name))
         (next (server--next-key key))
         (new (member key server--new-buffers))
         (kill (and (not for-killing)
                    (or (and new server-kill-new-buffers)
                        (server--temp-file-p (buffer-file-name name))))))
    (set! server--done-running #t)
    (unwind-protect
        (begin
          (with-current-buffer name (run-hooks 'server-done-hook))
          (set! server--new-buffers (server--without key server--new-buffers))
          (server--release key)
          (cond (for-killing #f)
                (kill
                 (with-current-buffer name (set-buffer-modified-p #f))
                 (kill-buffer name))
                (else (bury-buffer name))))
      (set! server--done-running #f))
    (list next (and kill #t))))

(define (server--kill-buffer)
  "Tell the clients of the current buffer that it is done.  For use on `kill-buffer-hook'."
  (when (and (pair? server-clients) (not server--done-running)
             (pair? (server--clients-with (server--key (buffer-name)))))
    (server--buffer-done (buffer-name) #t)))

(define (server-done)
  "Offer to save the current buffer, and mark it as done for its clients.
Return (NEXT KILLED) like `server--buffer-done', or #f if it has no clients."
  (let ((file (buffer-file-name)))
    (and (pair? (server--clients-with (server--key (buffer-name))))
         (begin
           (when (and file (buffer-modified-p)
                      (or (server--temp-file-p file)
                          (y-or-n-p (format "Save file %s? " file))))
             (save-buffer))
           (server--buffer-done (buffer-name) #f)))))

(define (server--switch-to-next done)
  "Show the next buffer that a client waits for, after DONE, the result of `server-done'."
  (let* ((waiting (filter pair? (map cadr server-clients)))
         (next (or (and done (car done))
                   (and (pair? waiting) (car (car waiting))))))
    (cond ((and next (server--buffer next)) (server--switch-to next))
          ((not (and done (cadr done))) (message "No server buffers remain to edit")))))

(define-command (server-edit . args)
  "Switch to next server editing buffer; say \"Done\" for current buffer.
If a server buffer is current, it is marked \"done\" and optionally saved.
The buffer is also killed if it did not exist before the clients asked for it.
When all of a client's buffers are marked as \"done\", the client is notified.
If there is no server running, or with a prefix argument, start the server.
ARGS is optionally the prefix argument."
  (cond ((or (simple--raw-arg args) (not server-process)) (server-start))
        ((pair? server-clients) (server--switch-to-next (server-done)))
        (else (message "No server editing buffers exist")))
  #f)

(define-command (server-edit-abort)
  "Abort editing the current buffer: its clients exit with an error."
  (let ((clients (server--clients-with (server--key (buffer-name)))))
    (if (null? clients)
        (message "This buffer has no clients")
        (for-each (lambda (client)
                    (server--send (car client) "-error" "Aborted by the user")
                    (server--delete-client (car client)))
                  clients))
    #f))

;;; Exiting

(define (server--exit-p)
  "Return true if the editor may exit: no client waits, or the user agrees."
  (or (null? (filter (lambda (client) (pair? (cadr client))) server-clients))
      (yes-or-no-p "This Emacs session has other clients; exit anyway? ")))

(define (server--kill-terminal)
  "Close the selected frame if it was made for a client or the editor is a daemon.
Return true if it was, and #f if the editor should exit instead."
  (let* ((name (server--frame-name))
         (made (or (pair? (filter (lambda (client) (equal? (caddr client) name)) server-clients))
                   (member name server--nowait-frames))))
    (and (or server--daemon (and made (pair? (cdr frame--list))))
         (begin
           (save-some-buffers)
           (server--close-frame name)
           #t))))

;;; Starting and stopping

(define-command (server-start . args)
  "Allow this editor to be a server for client processes.
Other programs open files in it with `rseditor --client FILE' (Emacs's `emacsclient').
With a prefix argument, just stop the server.
ARGS is optionally the prefix argument."
  (server--stop)
  (unless (simple--raw-arg args)
    (set! server-process (server--listen server-name)))
  #f)

(define (server--stop)
  "Stop the server, if it is running.  The clients exit."
  (when server-process
    (set! server-process #f)
    (set! server-clients '())
    (server--close)))

(define-command (server-mode . args)
  "Toggle the server: other programs can open files in this editor while it is on.
ARGS is optionally the argument that turns the mode on or off."
  (let* ((mode (simple--mode-arg args))
         (on (if (eq? mode 'toggle) (not server-process) (= mode 1))))
    (if on (server-start) (server--stop))
    (message (if on "%s enabled" "%s disabled") (translate-message "Server mode"))
    on))

(define (server--start-daemon)
  "Start the server of a daemon, whose window is hidden.  Exit if it cannot be started."
  (set! server--hidden #t)
  (condition-case e
      ;; 初期設定ファイルが同じ名前で始めていれば, 届いた頼みを失わないように, そのまま使う
      (unless (and server-process (equal? server-name server--daemon))
        (set! server-name server--daemon)
        (server-start))
    (error
     (message "Unable to start the daemon: %s" (cadr e))
     (kill-emacs 1))))

(add-hook 'kill-buffer-hook 'server--kill-buffer)
(add-hook 'kill-emacs-hook 'server--stop)
(global-set-key "C-x #" 'server-edit)

(provide 'server)

;;; server.scm ends here

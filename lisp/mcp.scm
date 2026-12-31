;;; mcp.scm --- let agents use the running editor through MCP -*- scheme -*-

;; エディタを MCP のサーバーにする. ソケットとやり取りは core/src/mcp.rs. エージェントは
;; `rseditor --mcp' を起動して話す. 起動のときに読む (core/src/scheme/loadup.rs).

(define mcp-server-name "mcp"
  "The name of the MCP server, or the path of its socket.
Set it before `mcp-server-start'.  `rseditor --mcp' takes it as an argument.")

(define-command (mcp-server-start)
  "Let MCP clients open files and read the buffers and the selection of this editor.
A client runs `rseditor --mcp', for example after `claude mcp add rseditor -- rseditor --mcp'."
  (message "MCP server started: %s" (mcp--listen mcp-server-name)))

(define-command (mcp-server-stop)
  "Stop the MCP server."
  (mcp--close)
  (message "MCP server stopped"))

(define (mcp--open file line)
  "Show FILE, at LINE if it is a number, and tell the client that asked for it."
  (condition-case error
      (begin
        (find-file file)
        (when line
          (goto-char (point-min))
          (forward-line (- line 1)))
        (mcp--reply #t (format "Opened %s" file)))
    (error (mcp--reply #f (error-message-string error)))))

(define (mcp-server-tick)
  "Answer the requests of MCP clients.  Return how many files were opened."
  (let ((next (mcp--next)))
    (if next
        (begin
          (mcp--open (car next) (cadr next))
          (+ 1 (mcp-server-tick)))
        0)))

(provide 'mcp)

;;; mcp.scm ends here

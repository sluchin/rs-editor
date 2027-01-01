;;; agent-shell.scm --- talking to coding agents with the Agent Client Protocol -*- scheme -*-

;; 次のものを Scheme に移したもの (GPL v3 以降). 名前, キー, 表示は移植元に合わせる.
;;
;; - agent-shell 1.1.12 (db128b23482e2cd686a0ae2f2d10cfeccecfefaa)
;;   https://github.com/xenodium/agent-shell Copyright (C) 2024 Alvaro Ramirez
;; - shell-maker 0.98.5 (6745635b4f5e62c3fe07a0f09b8dd4d92b79839d)
;;   https://github.com/xenodium/shell-maker Copyright (C) 2023 Alvaro Ramirez
;;
;; acp.el 0.21.1 に当たる通信は核 (`core/src/acp.rs`) が受け持つ.
;; 移したのは, 入力と送信, 割り込み, 順番待ち, 許可を聞く枠, ツールと思考の折りたたみ,
;; モデル, 思考の深さ, 設定の項目, 使用量と利用枠, 続いたツールと思考のまとめ, 始めの案内, 状態の色,
;; 応答の途中の指示, 認証, ファイルの読み書き, help と clear, エージェントごとの設定.
;; Markdown の表示は agent-shell-markdown.scm, 全画面の表示と入力の補完は agent-shell-viewport.scm.
;; バッファごとの変数が無いので, シェルごとの状態は `agent-shell--states' に入れ替えて持つ.
;; 画面の上の行 (header line) が無いので, その内容はモード行に出す.

(define agent-shell-anthropic-claude-acp-command "claude-agent-acp"
  "Command that runs the Claude agent, split at spaces; \"gemini --acp\" runs Gemini CLI.")

(define agent-shell-anthropic-default-session-mode-id ""
  "Mode to put a new session into.  The empty string keeps the mode the agent starts in.")

(define agent-shell-google-gemini-acp-command "gemini --acp"
  "Command that runs Gemini CLI as an agent, split at spaces.")

(define agent-shell-google-authentication ""
  "Method that Gemini CLI authenticates with.
It is \"oauth-personal\", \"gemini-api-key\" or \"vertex-ai\".  The empty string does not
authenticate and uses the login of the CLI.")

;; (ID 名前 プロンプト コマンド 認証の方法 session/new の _meta)
(define agent-shell-agent-configs
  '(("claude-code" "Claude" "Claude> " "claude-agent-acp" ""
     "{\"claudeCode\":{\"options\":{\"thinking\":{\"type\":\"adaptive\",\"display\":\"summarized\"}}}}")
    ("gemini-cli" "Gemini" "Gemini> " "gemini --acp" "" "")
    ("codex" "Codex" "Codex> " "codex-acp" "" "")
    ("antigravity" "Antigravity" "Antigravity> " "agy acp" "" "")
    ("auggie" "Auggie" "Auggie> " "auggie --acp" "" "")
    ("cline" "Cline" "Cline> " "cline --acp" "" "")
    ("codebuddy" "CodeBuddy" "CodeBuddy> " "codebuddy --acp" "" "")
    ("command-code" "Command Code" "cmd> " "command-code acp" "" "")
    ("copilot" "Copilot" "Copilot> " "copilot --acp" "" "")
    ("cursor" "Cursor" "Cursor> " "agent acp" "cursor_login" "")
    ("deepseek" "DeepSeek" "DeepSeek> " "dsh --profile acp" "" "")
    ("devin" "Devin" "Devin> " "devin acp" "devin-browser" "")
    ("droid" "Droid" "Droid> " "droid exec --output-format acp" "" "")
    ("goose" "Goose" "Goose> " "goose acp" "" "")
    ("grok-build" "Grok" "Grok> " "grok agent stdio" "cached_token" "")
    ("hermes" "Hermes" "Hermes> " "hermes acp" "" "")
    ("junie" "Junie" "Junie> " "junie --acp true" "" "")
    ("kimi" "Kimi" "Kimi> " "kimi acp" "" "")
    ("kiro" "Kiro" "Kiro> " "kiro-cli acp" "" "")
    ("maki" "Maki" "Maki> " "maki acp" "" "")
    ("mistral-vibe" "Mistral Vibe" "Vibe> " "vibe-acp" "" "")
    ("omp" "OMP" "OMP> " "omp acp" "" "")
    ("openclaw" "OpenClaw" "OpenClaw> " "openclaw acp" "" "")
    ("opencode" "OpenCode" "OpenCode> " "opencode acp" "" "")
    ("pi" "Pi" "Pi> " "pi-acp" "" "")
    ("qoder" "Qoder" "Qoder> " "qoder --acp" "" "")
    ("qwen-code" "Qwen Code" "qwen> " "qwen --experimental-acp" "qwen-oauth" ""))
  "Agents that a shell can run, each (ID NAME PROMPT COMMAND AUTH META).
COMMAND is split at spaces.  AUTH is the method of `authenticate' or \"\", and META the JSON
sent as `_meta' of a new session or \"\".  The commands of claude-code and gemini-cli are
`agent-shell-anthropic-claude-acp-command' and `agent-shell-google-gemini-acp-command', and
gemini-cli authenticates with `agent-shell-google-authentication'.")

(define agent-shell-preferred-agent-config "claude-code"
  "ID of the agent that `agent-shell' starts, or #f to ask.")

(define agent-shell-file-system-access #t
  "Non-nil means agents may read and write files through the editor.
They read the unsaved text of buffers.  They read and write only under the directory of their
session; the symbol `read-anywhere' lets them read all the files.")

(define agent-shell-show-busy-indicator #t
  "Non-nil means the mode line shows a moving indicator while the agent works.")

(define agent-shell-busy-indicator-frames 'wide
  "Frames of the busy indicator.
It is `wide', `circle', `wave', `dots-block', `dots-round' or a list of strings.")

(define agent-shell-confirm-interrupt #t
  "Non-nil means `agent-shell-interrupt' asks before it interrupts.")

(define agent-shell-show-context-usage-indicator 'detailed
  "How the mode line shows the context usage.
`detailed' shows the tokens and the percentage, #t shows a bar, and #f nothing.")

(define agent-shell-show-cost-indicator #f
  "Non-nil means the mode line shows the cost that the agent reports.")

(define agent-shell-activity-group-expand-by-default 'latest
  "Whether the groups of tool calls and thoughts start expanded.
`latest' expands the group the agent works in and folds it when the agent moves on,
#t expands every group, and #f none.")

(define agent-shell-show-welcome-message #t
  "Non-nil means a new shell starts with a welcome message.")

(define agent-shell--prompt "Claude> ")

;; 読み込んでいるシェルの状態. ほかのシェルの状態は `agent-shell--states' にある
(define agent-shell--buffer #f)
(define agent-shell--config "claude-code")
(define agent-shell--directory "")
;; 生きているプロンプトと, 入力の始まりの印
(define agent-shell--prompt-marker #f)
(define agent-shell--input-marker #f)
;; 新しい順の (ID 種類 印 長さ 開いているか 中身)
(define agent-shell--fragments '())
(define agent-shell--counter 0)
;; `latest' で開いたままのまとまりの ID
(define agent-shell--open-group #f)
(define agent-shell--ready #f)
(define agent-shell--mode-id "")
;; 頼んだ切り替えができたときと, 失敗したときに出す文
(define agent-shell--change-message "")
(define agent-shell--failure-message "")
(define agent-shell--active-prompt #f)
;; 古い順
(define agent-shell--pending-prompts '())
;; モード行の待ちの表示の, 何番目か
(define agent-shell--busy-frame #f)

;; 新しく使った順の (バッファの名前 状態...)
(define agent-shell--states '())

(define (agent-shell--state)
  (list agent-shell--buffer agent-shell--config agent-shell--directory agent-shell--prompt
        agent-shell--prompt-marker agent-shell--input-marker agent-shell--fragments
        agent-shell--counter agent-shell--open-group agent-shell--ready agent-shell--mode-id
        agent-shell--change-message agent-shell--failure-message agent-shell--active-prompt
        agent-shell--pending-prompts agent-shell--busy-frame))

(define (agent-shell--load state)
  (define (take)
    (let ((value (car state)))
      (set! state (cdr state))
      value))
  (set! agent-shell--buffer (take))
  (set! agent-shell--config (take))
  (set! agent-shell--directory (take))
  (set! agent-shell--prompt (take))
  (set! agent-shell--prompt-marker (take))
  (set! agent-shell--input-marker (take))
  (set! agent-shell--fragments (take))
  (set! agent-shell--counter (take))
  (set! agent-shell--open-group (take))
  (set! agent-shell--ready (take))
  (set! agent-shell--mode-id (take))
  (set! agent-shell--change-message (take))
  (set! agent-shell--failure-message (take))
  (set! agent-shell--active-prompt (take))
  (set! agent-shell--pending-prompts (take))
  (set! agent-shell--busy-frame (take)))

(define (agent-shell--save)
  "Keep the state of the loaded shell in `agent-shell--states'."
  (when agent-shell--buffer
    (set! agent-shell--states
          (map (lambda (state)
                 (if (equal? (car state) agent-shell--buffer) (agent-shell--state) state))
               agent-shell--states))))

(define (agent-shell--select name)
  "Load the state of the shell buffer NAME."
  (unless (equal? name agent-shell--buffer)
    (let ((state (assoc name agent-shell--states)))
      (when state
        (agent-shell--save)
        (agent-shell--load state)))))

(define (agent-shell--renamed old new)
  "Keep the state of the shell buffer OLD, which is now called NEW."
  (define (renamed name) (if (equal? name old) new name))
  (set! agent-shell--buffer (renamed agent-shell--buffer))
  (set! agent-shell--states
        (map (lambda (state) (cons (renamed (car state)) (cdr state))) agent-shell--states))
  (set! agent-shell--compose-shell (renamed agent-shell--compose-shell))
  (set! agent-shell--view-shell (renamed agent-shell--view-shell)))

(define (agent-shell--keeping thunk)
  "Call THUNK, which may read from the minibuffer, and load the same shell again."
  (let ((name agent-shell--buffer))
    (let ((result (thunk)))
      (agent-shell--select name)
      result)))

(define (agent-shell--config-entry id)
  (or (assoc id agent-shell-agent-configs) (user-error "Unknown agent: %s" id)))

(define agent-shell--keys
  '(("RET" agent-shell-submit) ("M-RET" agent-shell-submit-override) ("C-j" newline)
    ("C-c C-c" agent-shell-interrupt) ("TAB" agent-shell-next-item)
    ("S-TAB" agent-shell-previous-item) ("n" agent-shell-next-item)
    ("p" agent-shell-previous-item) ("y" agent-shell-permission-allow)
    ("!" agent-shell-permission-allow-always) ("v" agent-shell-permission-view)
    ("C-TAB" agent-shell-cycle-session-mode) ("C-c C-m" agent-shell-set-session-mode)
    ("C-c C-v" agent-shell-set-session-model) ("C-c C-t" agent-shell-set-session-thought-level)
    ("C-c C-s" agent-shell-set-session-config-option)))

;;; 文字列

(define (agent-shell--lines text)
  (if (equal? text "") '() (split-string text "\n")))

(define (agent-shell--first-line text)
  (let ((lines (agent-shell--lines (string-trim text))))
    (if (null? lines) "" (car lines))))

(define (agent-shell--capitalize text)
  (if (equal? text "")
      ""
      (string-append (string-upcase (substring text 0 1)) (substring text 1 (string-length text)))))

(define (agent-shell--status-icon status)
  (cond ((member status '("pending" "in_progress" "")) "◔")
        ((equal? status "completed") "✓")
        ((equal? status "failed") "✗")
        (else "?")))

(define (agent-shell--short-kind-label kind)
  (cond ((equal? kind "search") "find")
        ((equal? kind "execute") "command")
        (else kind)))

(define (agent-shell--drop-prefix lines other)
  "Return LINES without the leading lines they share with OTHER."
  (if (and (pair? lines) (pair? other) (equal? (car lines) (car other)))
      (agent-shell--drop-prefix (cdr lines) (cdr other))
      lines))

(define (agent-shell--changed-lines from other)
  "Return the lines of FROM that are outside the head and the tail shared with OTHER."
  (let ((head (agent-shell--drop-prefix from other))
        (other-head (agent-shell--drop-prefix other from)))
    (reverse (agent-shell--drop-prefix (reverse head) (reverse other-head)))))

(define (agent-shell--diff-text diff)
  "Return the text showing DIFF, a list (PATH OLD NEW)."
  (let ((old (agent-shell--lines (cadr diff)))
        (new (agent-shell--lines (caddr diff))))
    (string-join
     (append (list (car diff))
             (map (lambda (line) (string-append "-" line)) (agent-shell--changed-lines old new))
             (map (lambda (line) (string-append "+" line)) (agent-shell--changed-lines new old)))
     "\n")))

(define (agent-shell--diff-stats diffs)
  (if (null? diffs)
      ""
      (let loop ((diffs diffs) (added 0) (removed 0))
        (if (null? diffs)
            (format " +%s -%s" added removed)
            (let ((old (agent-shell--lines (cadr (car diffs))))
                  (new (agent-shell--lines (caddr (car diffs)))))
              (loop (cdr diffs)
                    (+ added (length (agent-shell--changed-lines new old)))
                    (+ removed (length (agent-shell--changed-lines old new)))))))))

;; ツールの中身は (ID 題名 種類 状態 コマンド 説明 出力 差分)
(define (agent-shell--tool-label tool)
  (let* ((title (list-ref tool 1))
         (kind (list-ref tool 2))
         (command (list-ref tool 4))
         (description (list-ref tool 5))
         (name (agent-shell--short-kind-label (if (equal? kind "") "other" kind)))
         (word (string-append (agent-shell--capitalize name) " "))
         (text (cond ((not (equal? kind "execute"))
                      (if (string-prefix? word title)
                          (substring title (string-length word) (string-length title))
                          title))
                     ((equal? description "")
                      (agent-shell--first-line (if (equal? command "") title command)))
                     (else description))))
    (string-append (agent-shell--status-icon (list-ref tool 3)) " "
                   (agent-shell--capitalize name)
                   " " (agent-shell--first-line text)
                   (agent-shell--diff-stats (list-ref tool 7)))))

(define (agent-shell--tool-body tool)
  (let ((command (list-ref tool 4))
        (output (string-trim (list-ref tool 6))))
    (string-join
     (append (if (equal? command "") '() (list (string-append "```console\n" command "\n```")))
             (if (equal? output "") '() (list output))
             (map agent-shell--diff-text (list-ref tool 7)))
     "\n\n")))

(define (agent-shell--diff-faces start indent body diffs)
  "Return the colors of the lines of DIFFS in BODY, shown at START with each line INDENTed."
  (let ((paths (map car diffs)))
    (let loop ((lines (split-string body "\n")) (at start) (inside #f) (spans '()))
      (if (null? lines)
          (reverse spans)
          (let* ((line (car lines))
                 (length (string-length line))
                 (from (if (= length 0) at (+ at indent)))
                 (mark (and inside (> length 0) (substring line 0 1)))
                 (face (cond ((equal? mark "+") "term-green")
                             ((equal? mark "-") "term-red")
                             (else #f))))
            (loop (cdr lines)
                  (+ from length 1)
                  (cond ((member line paths) #t)
                        ((= length 0) #f)
                        (else inside))
                  (if face (cons (list from (+ from length) face) spans) spans)))))))

;;; 許可を聞く枠

(define agent-shell--permission-choices
  '(("allow_once" "y") ("reject_once" "C-c C-c") ("allow_always" "!") ("reject_always" #f)))

(define (agent-shell--permission-title tool)
  (let* ((title (list-ref tool 1))
         (kind (list-ref tool 2))
         (command (list-ref tool 4))
         (output (string-trim (list-ref tool 6)))
         (head (cond ((or (equal? command "") (string-search command title)) title)
                     (else command)))
         (head (if (and (equal? kind "execute") (not (equal? head "")))
                   (string-append "```console\n" head "\n```")
                   head))
         (paths (filter (lambda (path) (not (string-search path head)))
                        (map car (list-ref tool 7)))))
    (string-join (append (list head)
                         (if (or (equal? output "") (string-search output head)) '() (list output))
                         paths)
                 "\n\n")))

(define (agent-shell--permission-buttons tool options)
  "Return the texts of the buttons for OPTIONS, each (KIND NAME), of TOOL."
  (append
   (if (null? (list-ref tool 7)) '() (list "[ View (v) ]"))
   (apply append
          (map (lambda (choice)
                 (let ((option (assoc (car choice) options)))
                   (if option
                       (list (string-append
                              "[ " (cadr option)
                              (if (cadr choice) (string-append " (" (cadr choice) ")") "")
                              " ]"))
                       '())))
               agent-shell--permission-choices))))

;;; 断片
;; 断片は, プロンプトより前の, まとまりのある文章. 後から書き直せる.

(define (agent-shell--fragment id) (assoc id agent-shell--fragments))
(define (agent-shell--kind fragment) (list-ref fragment 1))
(define (agent-shell--start fragment) (marker-position (list-ref fragment 2)))
(define (agent-shell--expanded fragment) (list-ref fragment 4))
(define (agent-shell--data fragment) (list-ref fragment 5))

;; 'group の中身は, ツールと思考を断片と同じ並び (ID 種類 #f 0 開いているか 中身) にした古い順の一覧.

(define (agent-shell--indicator fragment)
  (if (agent-shell--expanded fragment) "▼ " "▶ "))

(define (agent-shell--header fragment)
  "Return the first line of a FRAGMENT that folds, or #f."
  (let ((kind (agent-shell--kind fragment))
        (data (agent-shell--data fragment)))
    (cond ((eq? kind 'tool)
           (string-append
            (if (equal? (agent-shell--tool-body data) "") "  " (agent-shell--indicator fragment))
            (agent-shell--tool-label data)))
          ((eq? kind 'thought) (string-append (agent-shell--indicator fragment) "✶ Thinking"))
          ((eq? kind 'plan) (string-append (agent-shell--indicator fragment) "Plan"))
          ((eq? kind 'group)
           (string-append (agent-shell--indicator fragment) (agent-shell--group-label data)))
          (else #f))))

(define (agent-shell--body fragment)
  (let ((kind (agent-shell--kind fragment))
        (data (agent-shell--data fragment)))
    (cond ((eq? kind 'tool) (agent-shell--tool-body data))
          ((eq? kind 'plan)
           (string-join (map (lambda (entry)
                               (string-append (agent-shell--status-icon (car entry)) " " (cadr entry)))
                             data)
                        "\n"))
          ((eq? kind 'message) (cadr data))
          (else (string-trim data)))))

(define (agent-shell--indent text)
  (string-join (map (lambda (line) (if (equal? line "") "" (string-append "  " line)))
                    (split-string text "\n"))
               "\n"))

(define (agent-shell--render fragment)
  "Return the text of FRAGMENT."
  (let ((header (agent-shell--header fragment))
        (kind (agent-shell--kind fragment)))
    (cond ((eq? kind 'group)
           (string-append
            header
            "\n\n"
            (if (agent-shell--expanded fragment)
                (string-join (map (lambda (member)
                                    (agent-shell--indent (agent-shell--render member)))
                                  (agent-shell--data fragment))
                             "")
                "")))
          (header
           (let ((body (agent-shell--body fragment)))
             (string-append header
                            (if (and (agent-shell--expanded fragment) (not (equal? body "")))
                                (string-append "\n\n" body)
                                "")
                            "\n\n")))
          ((eq? kind 'input) (string-append agent-shell--prompt (agent-shell--data fragment) "\n\n"))
          ((eq? kind 'welcome) (agent-shell--data fragment))
          ((eq? kind 'permission)
           (let ((tool (car (agent-shell--data fragment))))
             (string-append
              "╭─\n\n    ⚠ Tool Permission ⚠\n\n\n    "
              (agent-shell--permission-title tool)
              "\n\n\n    "
              (string-join (agent-shell--permission-buttons tool (cadr (agent-shell--data fragment))) " ")
              "\n\n\n╰─\n\n")))
          (else (string-append (agent-shell--body fragment) "\n\n")))))

(define (agent-shell--sections fragment)
  "Return (OFFSET FRAGMENT) for each header shown by FRAGMENT, members of a group included."
  (cond ((not (agent-shell--header fragment)) '())
        ((and (eq? (agent-shell--kind fragment) 'group) (agent-shell--expanded fragment))
         (let loop ((members (agent-shell--data fragment))
                    (offset (+ (string-length (agent-shell--header fragment)) 2))
                    (sections (list (list 0 fragment))))
           (if (null? members)
               (reverse sections)
               (loop (cdr members)
                     (+ offset (string-length
                                (agent-shell--indent (agent-shell--render (car members)))))
                     (cons (list (+ offset 2) (car members)) sections)))))
        (else (list (list 0 fragment)))))

;;; まとまりの見出し

;; (動詞の過去形 現在形 名詞の単数形 複数形)
(define agent-shell--tool-call-kind-phrases
  '(("execute" "ran" "run" "command" "commands")
    ("read" "read" "read" "file" "files")
    ("edit" "edited" "edit" "file" "files")
    ("delete" "deleted" "delete" "file" "files")
    ("move" "moved" "move" "file" "files")
    ("search" "ran" "run" "search" "searches")
    ("fetch" "fetched" "fetch" "resource" "resources")))

(define (agent-shell--tool-call-kind tool)
  (if (equal? (list-ref tool 2) "") "other" (list-ref tool 2)))

(define (agent-shell--distinct items)
  (let loop ((items items) (seen '()))
    (cond ((null? items) (reverse seen))
          ((member (car items) seen) (loop (cdr items) seen))
          (else (loop (cdr items) (cons (car items) seen))))))

(define (agent-shell--tool-call-kind-phrase kind tools)
  "Return a phrase such as \"ran 2 commands\" for TOOLS, all of KIND."
  (let* ((entry (assoc kind agent-shell--tool-call-kind-phrases))
         (words (if entry (cdr entry) '("ran" "run" "tool call" "tool calls")))
         (unfinished (pair? (filter (lambda (tool)
                                      (member (list-ref tool 3) '("pending" "in_progress" "")))
                                    tools)))
         (paths (map (lambda (tool) (map car (list-ref tool 7))) tools))
         ;; 読み, 編集, 削除は, 全てのパスが分かればファイルを数える
         (count (if (and (member kind '("read" "edit" "delete"))
                         (null? (filter null? paths)))
                    (length (agent-shell--distinct (apply append paths)))
                    (length tools))))
    (format "%s %s %s"
            (list-ref words (if unfinished 1 0))
            (if (= count 1) "a" count)
            (list-ref words (if (= count 1) 2 3)))))

(define (agent-shell--group-tools members)
  (map agent-shell--data
       (filter (lambda (member) (eq? (agent-shell--kind member) 'tool)) members)))

(define (agent-shell--group-title members)
  "Return the title of a lone tool call of no particular kind in MEMBERS, or #f."
  (let ((tools (agent-shell--group-tools members)))
    (and (= (length members) 1)
         (= (length tools) 1)
         (equal? (agent-shell--tool-call-kind (car tools)) "other")
         (agent-shell--first-line (list-ref (car tools) 1)))))

(define (agent-shell--group-label members)
  "Return a summary of MEMBERS such as \"Thought, ran 2 commands\"."
  (or (agent-shell--group-title members)
      (let* ((all (agent-shell--group-tools members))
             (tools (filter (lambda (tool)
                              (not (equal? (agent-shell--tool-call-kind tool) "think")))
                            all))
             (thought (or (< (length all) (length members)) (< (length tools) (length all))))
             (phrases (map (lambda (kind)
                             (agent-shell--tool-call-kind-phrase
                              kind
                              (filter (lambda (tool)
                                        (equal? (agent-shell--tool-call-kind tool) kind))
                                      tools)))
                           (agent-shell--distinct (map agent-shell--tool-call-kind tools)))))
        (agent-shell--capitalize
         (string-join (if thought (cons "thought" phrases) phrases) ", ")))))

;;; 色

(define (agent-shell--status-face status)
  (cond ((equal? status "pending") "comment")
        ((equal? status "completed") "term-green")
        ((equal? status "failed") "term-red")
        (else "term-yellow")))

(define (agent-shell--header-faces start fragment)
  "Return the colors of the header at START of FRAGMENT, and of its plan."
  (let ((kind (agent-shell--kind fragment))
        (header (agent-shell--header fragment))
        (data (agent-shell--data fragment)))
    (define (span from to face) (list (+ start from) (+ start to) face))
    (cond ((eq? kind 'tool)
           (let ((name (agent-shell--short-kind-label (agent-shell--tool-call-kind data))))
             (append
              (list (span 2 3 (agent-shell--status-face (list-ref data 3)))
                    (span 4 (+ 4 (string-length name)) "constant"))
              (if (and (agent-shell--expanded fragment) (pair? (list-ref data 7)))
                  ;; ツールはまとまりの中にあるので, 行は 2 字下がる
                  (agent-shell--diff-faces (+ start (string-length header) 2) 2
                                           (agent-shell--tool-body data) (list-ref data 7))
                  '()))))
          ((eq? kind 'thought) (list (span 2 (string-length header) "constant")))
          ((eq? kind 'group)
           (if (agent-shell--group-title data)
               '()
               (list (span 2 (string-length header) "comment"))))
          (else
           (cons (span 2 (string-length header) "constant")
                 (if (agent-shell--expanded fragment)
                     (let loop ((entries data)
                                (offset (+ (string-length header) 2))
                                (spans '()))
                       (if (null? entries)
                           (reverse spans)
                           (loop (cdr entries)
                                 (+ offset (string-length (cadr (car entries))) 3)
                                 (cons (span offset (+ offset 1)
                                             (agent-shell--status-face (car (car entries))))
                                       spans))))
                     '()))))))

(define (agent-shell--faces fragment)
  "Return the colors of FRAGMENT, each (START END FACE)."
  (let ((kind (agent-shell--kind fragment))
        (start (agent-shell--start fragment)))
    (cond ((eq? kind 'input)
           (let ((input (+ start (string-length agent-shell--prompt))))
             (list (list start input "builtin")
                   (list input (+ input (string-length (agent-shell--data fragment))) "term-bold"))))
          ((eq? kind 'welcome)
           (let ((end (string-search "WELCOME" (agent-shell--data fragment))))
             (list (list start (+ start end) "term-red"))))
          ((eq? kind 'message)
           (map (lambda (span) (list (+ start (car span)) (+ start (cadr span)) (caddr span)))
                (caddr (agent-shell--data fragment))))
          ((eq? kind 'permission)
           (let* ((title "⚠ Tool Permission ⚠")
                  (at (+ start (string-search title (agent-shell--render fragment)))))
             (cons (list at (+ at (string-length title)) "term-bold")
                   (agent-shell--button-spans fragment))))
          (else
           (apply append
                  (map (lambda (section)
                         (agent-shell--header-faces (+ start (car section)) (cadr section)))
                       (agent-shell--sections fragment)))))))

(define (agent-shell--refresh)
  "Color the transcript and the prompt, and protect the text before the input."
  (let ((prompt (marker-position agent-shell--prompt-marker)))
    (let loop ((fragments agent-shell--fragments)
               (spans (list (list prompt (+ prompt (string-length agent-shell--prompt)) "builtin"))))
      (if (null? fragments)
          (set-link-faces spans)
          (loop (cdr fragments) (append (agent-shell--faces (car fragments)) spans)))))
  (put-read-only-text (point-min) (marker-position agent-shell--input-marker) #f #t))

(define (agent-shell--button-spans fragment)
  (let ((text (agent-shell--render fragment))
        (start (agent-shell--start fragment)))
    (map (lambda (button)
           (let ((at (+ start (string-search button text))))
             (list at (+ at (string-length button)))))
         (agent-shell--permission-buttons (car (agent-shell--data fragment))
                                          (cadr (agent-shell--data fragment))))))

(define (agent-shell--replace start length text)
  "Replace LENGTH characters at START with TEXT, keeping point where it was."
  (let ((position (point))
        (new (string-length text)))
    (set-inhibit-read-only #t)
    (delete-region start (+ start length))
    (goto-char start)
    (insert-before-markers text)
    (set-inhibit-read-only #f)
    (goto-char (cond ((>= position (+ start length)) (+ position (- new length)))
                     ((> position start) (min position (+ start new)))
                     (else position)))))

(define (agent-shell--add id kind expanded data)
  "Add the fragment ID of KIND before the prompt, shown with EXPANDED and DATA."
  (let* ((start (marker-position agent-shell--prompt-marker))
         (marker (let ((position (point)))
                   (goto-char start)
                   (let ((marker (point-marker)))
                     (goto-char position)
                     marker)))
         (fragment (list id kind marker 0 expanded data))
         (text (agent-shell--render fragment)))
    (agent-shell--replace start 0 text)
    (marker-set marker start)
    (set! agent-shell--fragments
          (cons (list id kind marker (string-length text) expanded data) agent-shell--fragments))
    (agent-shell--refresh)))

(define (agent-shell--update id expanded data)
  "Show the fragment ID again with EXPANDED and DATA."
  (let* ((old (agent-shell--fragment id))
         (marker (list-ref old 2))
         (start (marker-position marker))
         (fragment (list id (agent-shell--kind old) marker 0 expanded data))
         (text (agent-shell--render fragment)))
    (agent-shell--replace start (list-ref old 3) text)
    (marker-set marker start)
    (set! agent-shell--fragments
          (map (lambda (other)
                 (if (equal? (car other) id)
                     (list id (agent-shell--kind old) marker (string-length text) expanded data)
                     other))
               agent-shell--fragments))
    (agent-shell--refresh)))

(define (agent-shell--remove id)
  (let ((old (agent-shell--fragment id)))
    (when old
      (agent-shell--replace (agent-shell--start old) (list-ref old 3) "")
      (marker-release (list-ref old 2))
      (set! agent-shell--fragments
            (filter (lambda (other) (not (equal? (car other) id))) agent-shell--fragments))
      (agent-shell--refresh))))

(define (agent-shell--new-id prefix)
  (set! agent-shell--counter (+ agent-shell--counter 1))
  (string-append prefix "-" (number->string agent-shell--counter)))

(define (agent-shell--block text)
  "Add TEXT to the transcript as a fragment of its own."
  (agent-shell--add (agent-shell--new-id "text") 'text #t text))

(define (agent-shell--last-fragment)
  "Return the newest fragment that is not a permission request, or #f."
  (let loop ((fragments agent-shell--fragments))
    (cond ((null? fragments) #f)
          ((eq? (agent-shell--kind (car fragments)) 'permission) (loop (cdr fragments)))
          (else (car fragments)))))

(define (agent-shell--current-group)
  "Return the group that the next tool call or thought joins, or #f."
  (let ((last (agent-shell--last-fragment)))
    (and last (eq? (agent-shell--kind last) 'group) last)))

(define (agent-shell--collapse-open-group)
  "Fold the group that `latest' left expanded."
  (let ((group (and agent-shell--open-group (agent-shell--fragment agent-shell--open-group))))
    (set! agent-shell--open-group #f)
    (when group
      (agent-shell--update (car group) #f (agent-shell--data group)))))

(define (agent-shell--add-member member)
  (let ((group (agent-shell--current-group)))
    (if group
        (agent-shell--update (car group) (agent-shell--expanded group)
                             (append (agent-shell--data group) (list member)))
        (let ((id (agent-shell--new-id "activity")))
          (agent-shell--collapse-open-group)
          (when (eq? agent-shell-activity-group-expand-by-default 'latest)
            (set! agent-shell--open-group id))
          (agent-shell--add id 'group
                            (if agent-shell-activity-group-expand-by-default #t #f)
                            (list member))))))

(define (agent-shell--find-member id)
  "Return (GROUP MEMBER) for the member ID, or #f."
  (let loop ((fragments agent-shell--fragments))
    (if (null? fragments)
        #f
        (let ((member (and (eq? (agent-shell--kind (car fragments)) 'group)
                           (assoc id (agent-shell--data (car fragments))))))
          (if member
              (list (car fragments) member)
              (loop (cdr fragments)))))))

(define (agent-shell--update-member group id expanded data)
  (agent-shell--update
   (car group)
   (agent-shell--expanded group)
   (map (lambda (member)
          (if (equal? (car member) id)
              (list id (agent-shell--kind member) #f 0 expanded data)
              member))
        (agent-shell--data group))))

(define (agent-shell--tool id tool)
  (let ((found (agent-shell--find-member id)))
    (if found
        (agent-shell--update-member (car found) id (agent-shell--expanded (cadr found)) tool)
        (agent-shell--add-member (list id 'tool #f 0 #f tool)))))

(define (agent-shell--thought text)
  (let* ((group (agent-shell--current-group))
         (last (and group (car (reverse (agent-shell--data group))))))
    (if (and last (eq? (agent-shell--kind last) 'thought))
        (agent-shell--update-member group (car last) (agent-shell--expanded last)
                                    (string-append (agent-shell--data last) text))
        (agent-shell--add-member (list (agent-shell--new-id "chunk") 'thought #f 0 #f text)))))

(define (agent-shell--message-data raw)
  "Return (RAW TEXT SPANS): the message RAW and how it is shown."
  (cons raw (agent-shell--markdown (string-trim raw))))

(define (agent-shell--message text)
  (let ((last (agent-shell--last-fragment)))
    (if (and last (eq? (agent-shell--kind last) 'message))
        (agent-shell--update
         (car last) #t
         (agent-shell--message-data (string-append (car (agent-shell--data last)) text)))
        (begin
          (agent-shell--collapse-open-group)
          (agent-shell--add (agent-shell--new-id "chunk") 'message #t
                            (agent-shell--message-data text))))))

;;; 始めの案内

(define agent-shell-anthropic--claude-code-ascii-art
  (string-join
   '("  ██████╗ ██╗       █████╗  ██╗   ██╗ ██████╗  ███████╗"
     " ██╔════╝ ██║      ██╔══██╗ ██║   ██║ ██╔══██╗ ██╔════╝"
     " ██║      ██║      ███████║ ██║   ██║ ██║  ██║ █████╗"
     " ██║      ██║      ██╔══██║ ██║   ██║ ██║  ██║ ██╔══╝"
     " ╚██████╗ ███████╗ ██║  ██║ ╚██████╔╝ ██████╔╝ ███████╗"
     "  ╚═════╝ ╚══════╝ ╚═╝  ╚═╝  ╚═════╝  ╚═════╝  ╚══════╝"
     "  ██████╗  ██████╗  ██████╗  ███████╗"
     " ██╔════╝ ██╔═══██╗ ██╔══██╗ ██╔════╝"
     " ██║      ██║   ██║ ██║  ██║ █████╗"
     " ██║      ██║   ██║ ██║  ██║ ██╔══╝"
     " ╚██████╗ ╚██████╔╝ ██████╔╝ ███████╗"
     "  ╚═════╝  ╚═════╝  ╚═════╝  ╚══════╝")
   "\n"))

(define agent-shell--news
  '(("2026-12-19" "agent-shell 1.0" "https://xenodium.com/agent-shell-1-0")
    ("2026-11-19" "agent-shell 0.98" "https://xenodium.com/agent-shell-0-98")
    ("2026-10-13" "agent-shell 0.87" "https://xenodium.com/agent-shell-0-87")))

(define (agent-shell--welcome-message)
  "Return the welcome message of the loaded shell: the art, how to get help and the news."
  (string-append
   "\n\n"
   (if (equal? agent-shell--config "claude-code")
       (string-append
        (agent-shell--indent (agent-shell--indent agent-shell-anthropic--claude-code-ascii-art))
        "\n\n")
       "")
   "       WELCOME\n\n"
   "       Type help and press RET for details.\n\n"
   "       NEWS\n\n"
   (string-join (map (lambda (news)
                       (string-append "       " (car news) "  " (cadr news)
                                      "\n                   " (caddr news)))
                     agent-shell--news)
                "\n")
   "\n\n       FUNDING\n\n"
   "       Consider ✨sponsoring✨ the author of agent-shell (or ask your employer to).\n"
   "       https://github.com/sponsors/xenodium\n\n"))

;;; セッション

(define (agent-shell--input)
  (buffer-substring (marker-position agent-shell--input-marker) (point-max)))

(define (agent-shell--clear-input)
  (delete-region (marker-position agent-shell--input-marker) (point-max)))

(define (agent-shell--project-name directory)
  (let loop ((current (directory-file-name directory)))
    (cond ((file-exists? (string-append current "/.git")) (file-name-nondirectory current))
          ((equal? (file-name-directory current) #f)
           (file-name-nondirectory (directory-file-name directory)))
          (else
           (let ((parent (directory-file-name (file-name-directory current))))
             (if (equal? parent current)
                 (file-name-nondirectory (directory-file-name directory))
                 (loop parent)))))))

(define (agent-shell--setup directory)
  "Make the current buffer a shell for a session in DIRECTORY."
  (set-major-mode-name 'agent-shell-mode)
  ;; モード行には, エージェントの名前を出す
  (set-derived-mode 'agent-shell-mode (cadr (agent-shell--config-entry agent-shell--config)))
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) agent-shell--keys)
  (set-buffer-directory directory)
  (set! agent-shell--directory directory)
  (set! agent-shell--fragments '())
  (set! agent-shell--counter 0)
  (set! agent-shell--pending-prompts '())
  (set! agent-shell--active-prompt #f)
  (set! agent-shell--open-group #f)
  (set! agent-shell--busy-frame #f)
  (set! agent-shell--ready #f)
  (set! agent-shell--mode-id "")
  (goto-char (point-max))
  (set! agent-shell--prompt-marker (point-marker))
  (insert agent-shell--prompt)
  (set! agent-shell--input-marker (point-marker))
  (marker-set agent-shell--prompt-marker (point-min))
  (if agent-shell-show-welcome-message
      (begin
        (agent-shell--add "welcome" 'welcome #t (agent-shell--welcome-message))
        (goto-char (point-max)))
      (agent-shell--refresh)))

(define (agent-shell--command config)
  (cond ((equal? (car config) "claude-code") agent-shell-anthropic-claude-acp-command)
        ((equal? (car config) "gemini-cli") agent-shell-google-gemini-acp-command)
        (else (list-ref config 3))))

(define (agent-shell--start-agent)
  "Start the agent of the loaded shell, which is the current buffer."
  (set! agent-shell--ready #f)
  (set! agent-shell--mode-id "")
  (let* ((config (agent-shell--config-entry agent-shell--config))
         (auth (if (equal? (car config) "gemini-cli")
                   agent-shell-google-authentication
                   (list-ref config 4))))
    (acp--start-agent (agent-shell--command config)
                      agent-shell--directory
                      (if (equal? (car config) "claude-code")
                          agent-shell-anthropic-default-session-mode-id
                          "")
                      auth
                      agent-shell-file-system-access
                      (list-ref config 5))
    (unless (equal? auth "") (message "Authenticating..."))))

(define (agent-shell--drop-dead)
  "Forget the shells whose buffers were killed, and stop their agents."
  (set! agent-shell--states
        (filter (lambda (state)
                  (or (get-buffer (car state))
                      (begin (acp--stop (car state))
                             (when (equal? (car state) agent-shell--buffer)
                               (set! agent-shell--buffer #f))
                             #f)))
                agent-shell--states)))

(define (agent-shell--directory-of-current)
  (expand-file-name (compile--default-directory)))

(define (agent-shell--create id directory)
  "Create a shell of the agent ID for a session in DIRECTORY and return its buffer name."
  (let* ((config (agent-shell--config-entry id))
         (name (generate-new-buffer-name
                (string-append (cadr config) " @ " (agent-shell--project-name directory)))))
    (agent-shell--save)
    (get-buffer-create name)
    (set! agent-shell--buffer name)
    (set! agent-shell--config id)
    (set! agent-shell--prompt (caddr config))
    (with-current-buffer name (agent-shell--setup directory))
    (set! agent-shell--states (cons (agent-shell--state) agent-shell--states))
    name))

(define (agent-shell--existing)
  "Return the name of the shell to reuse for the current buffer, or #f.
That is the current shell, else the latest one of the project."
  (agent-shell--drop-dead)
  (if (assoc (buffer-name) agent-shell--states)
      (buffer-name)
      (let* ((project (agent-shell--project-name (agent-shell--directory-of-current)))
             (same (filter (lambda (state)
                             (equal? (agent-shell--project-name (caddr state)) project))
                           (begin (agent-shell--save) agent-shell--states))))
        (and (pair? same) (car (car same))))))

(define (agent-shell--read-agent)
  "Ask for an agent and return its ID."
  (let* ((names (map cadr agent-shell-agent-configs))
         (name (completing-read "Start new agent: " names #f #t))
         (found (filter (lambda (config) (equal? (cadr config) name)) agent-shell-agent-configs)))
    (if (null? found) (user-error "Unknown agent: %s" name))
    (car (car found))))

(define (agent-shell--ensure-agent name)
  "Load the shell NAME, start its agent unless it runs, and return NAME."
  (agent-shell--select name)
  (unless (acp--running-p name)
    (with-current-buffer name (agent-shell--start-agent)))
  name)

(define (agent-shell--shell-buffer)
  "Make sure that a shell buffer exists and that its agent runs.  Return its name."
  (agent-shell--ensure-agent
   (or (agent-shell--existing)
       (agent-shell--create (or agent-shell-preferred-agent-config (agent-shell--read-agent))
                            (agent-shell--directory-of-current)))))

(define (agent-shell--show name)
  (switch-to-buffer name)
  (goto-char (point-max)))

(define (agent-shell--new id)
  "Start a new shell of the agent ID and switch to it."
  (agent-shell--drop-dead)
  (agent-shell--show
   (agent-shell--ensure-agent (agent-shell--create id (agent-shell--directory-of-current)))))

(define-command (agent-shell)
  "Start or switch to an agent shell.
The session starts in the directory of the current buffer.  A project keeps its shell; use
`agent-shell-new-shell' for another one."
  (agent-shell--show (agent-shell--shell-buffer)))

(define-command (agent-shell-new-shell)
  "Start a new shell of an agent chosen in the minibuffer."
  (agent-shell--new (agent-shell--read-agent)))

(define-command (agent-shell-anthropic-start-claude-code)
  "Start a new Claude shell."
  (agent-shell--new "claude-code"))

(define-command (agent-shell-google-start-gemini)
  "Start a new Gemini CLI shell."
  (agent-shell--new "gemini-cli"))

(define-command (agent-shell-openai-start-codex)
  "Start a new Codex shell."
  (agent-shell--new "codex"))

(define (agent-shell--check-buffer)
  (unless (assoc (buffer-name) agent-shell--states)
    (user-error "Not in an agent shell"))
  (agent-shell--select (buffer-name)))

(define (agent-shell--send text)
  "Put TEXT into the transcript and send it to the agent."
  (set! agent-shell--active-prompt text)
  (agent-shell--add (agent-shell--new-id "input") 'input #t text)
  (acp--prompt text))

(define (agent-shell--echo-queue)
  (message
   "%s"
   (string-join
    (append (if agent-shell--active-prompt
                (list (string-append "active  " (agent-shell--first-line agent-shell--active-prompt)))
                '())
            (map (lambda (prompt) (string-append "queued  " (agent-shell--first-line prompt)))
                 agent-shell--pending-prompts))
    "\n")))

(define (agent-shell--clear)
  "Remove the transcript, keeping the session."
  (for-each (lambda (fragment) (agent-shell--remove (car fragment))) agent-shell--fragments)
  (set! agent-shell--open-group #f))

(define (agent-shell--help)
  "Return the keys and the commands of agent shells."
  (define (row key command)
    (string-append "  " key (substring "          " (min 9 (string-length key)) 10)
                   (symbol->string command)))
  (string-join
   (append
    (list "Commands: help, clear.  Type / for the commands of the agent and @ for a file,"
          "then press TAB."
          "")
    (map (lambda (binding) (row (car binding) (cadr binding))) agent-shell--keys)
    (list ""
          "  M-x agent-shell-new-shell, agent-shell-prompt-compose, agent-shell-viewport,"
          "  agent-shell-send-dwim, agent-shell-show-usage"))
   "\n"))

(define (agent-shell--local-command text)
  "Run TEXT if it is a command of the shell itself and return #t."
  (cond ((member text '("help" "clear"))
         (agent-shell--clear-input)
         (goto-char (point-max))
         (if (equal? text "clear")
             (agent-shell--clear)
             (begin
               (agent-shell--collapse-open-group)
               (agent-shell--add (agent-shell--new-id "input") 'input #t text)
               (agent-shell--block (agent-shell--help))))
         (goto-char (point-max))
         #t)
        (else #f)))

(define (agent-shell--queue text)
  (set! agent-shell--pending-prompts (append agent-shell--pending-prompts (list text)))
  (agent-shell--echo-queue))

(define (agent-shell--take-input)
  "Return the input and clear it, or signal why it cannot be sent."
  (let ((text (string-trim (agent-shell--input))))
    (cond ((not (acp--running-p))
           (agent-shell--start-agent)
           (user-error "Starting agent, please wait"))
          ((not agent-shell--ready) (user-error "Starting agent, please wait")))
    (agent-shell--clear-input)
    (goto-char (point-max))
    text))

(define (agent-shell--submit-with busy)
  "Send the input, calling BUSY with it while the agent works."
  (let ((text (string-trim (agent-shell--input))))
    (cond ((equal? text "")
           (if (acp--busy-p) (user-error "No prompt given") (goto-char (point-max))))
          ((agent-shell--local-command text) #f)
          (else
           (let ((text (agent-shell--take-input)))
             (if (acp--busy-p) (busy text) (agent-shell--send text)))))))

(define-command (agent-shell-submit)
  "Submit the input to the agent, or queue it while the agent is busy.
On the header of a block, show or hide its body instead."
  (agent-shell--check-buffer)
  (if (agent-shell--header-at-point)
      (agent-shell-ui-toggle-fragment)
      (agent-shell--submit-with agent-shell--queue)))

(define-command (agent-shell-submit-override)
  "Add the input to the running turn, or queue it if the agent cannot take it."
  (agent-shell--check-buffer)
  (agent-shell--submit-with
   (lambda (text)
     (if (acp--steering-p) (acp--steer text) (agent-shell--queue text)))))

(define (agent-shell--steered outcome text)
  "Handle OUTCOME of the prompt TEXT that was added to the running turn."
  (cond ((member outcome '("injected" "startedNewTurn"))
         (agent-shell--collapse-open-group)
         (agent-shell--add (agent-shell--new-id "input") 'input #t text))
        ((equal? outcome "promptRequired")
         (if (acp--busy-p) (agent-shell--queue text) (agent-shell--send text)))
        (else
         (agent-shell--block "Note: Steered prompt declined.")
         (agent-shell--interrupt #t))))

(define (agent-shell--process-queue)
  "Submit all the pending prompts, merged into one, keeping the input."
  (when (pair? agent-shell--pending-prompts)
    (let ((text (string-join agent-shell--pending-prompts "\n\n")))
      (set! agent-shell--pending-prompts '())
      (agent-shell--send text))))

(define (agent-shell--queue-summary)
  (let loop ((prompts agent-shell--pending-prompts) (number 1) (lines '()))
    (if (null? prompts)
        (format "Pending prompts: %s\n\n%s"
                (length agent-shell--pending-prompts)
                (string-join (reverse lines) "\n"))
        (loop (cdr prompts)
              (+ number 1)
              (cons (format "  %s: \"%s\"" number (agent-shell--first-line (car prompts)))
                    lines)))))

(define (agent-shell--stop-reason reason)
  (cond ((equal? reason "max_tokens") "Max token limit reached")
        ((equal? reason "max_turn_requests") "Exceeded request limit")
        ((equal? reason "refusal") "Refused")
        ((equal? reason "cancelled") "Cancelled")
        (else (format "Stop for unknown reason: %s" reason))))

(define (agent-shell--turn-end reason)
  (agent-shell--remove "permission")
  (agent-shell--collapse-open-group)
  (set! agent-shell--active-prompt #f)
  (cond ((equal? reason "end_turn") (agent-shell--process-queue))
        (else
         (agent-shell--block (agent-shell--stop-reason reason))
         (cond ((null? agent-shell--pending-prompts) #f)
               ((not (equal? reason "cancelled")) (agent-shell--echo-queue))
               ((agent-shell--keeping
                 (lambda ()
                   (y-or-n-p (format "%s\n\nContinue?" (agent-shell--queue-summary)))))
                (agent-shell--process-queue))
               (else (agent-shell--echo-queue))))))

(define (agent-shell--interrupt force)
  (when (and (acp--running-p)
             (or force (not agent-shell-confirm-interrupt)
                 (agent-shell--keeping (lambda () (y-or-n-p "Interrupt?")))))
    (agent-shell--remove "permission")
    (acp--cancel)))

(define-command (agent-shell-interrupt)
  "Interrupt the running turn.  On a permission request, reject it at once."
  (agent-shell--check-buffer)
  (if (agent-shell--on-permission-p)
      (begin (agent-shell--answer "reject_once")
             (agent-shell--interrupt #t))
      (agent-shell--interrupt #f)))

;;; 許可の返事

(define (agent-shell--on-permission-p)
  (let ((box (agent-shell--fragment "permission")))
    (and box
         (>= (point) (agent-shell--start box))
         (< (point) (+ (agent-shell--start box) (list-ref box 3))))))

(define (agent-shell--answer kind)
  (let* ((box (agent-shell--fragment "permission"))
         (option (assoc kind (cadr (agent-shell--data box)))))
    (unless option (user-error "The agent does not offer %s" kind))
    (acp--answer kind)
    (agent-shell--remove "permission")
    (goto-char (point-max))
    (message "Selected: %s" (cadr option))))

(define (agent-shell--on-box action)
  "Call ACTION on a permission request; elsewhere insert the typed character."
  (if (agent-shell--on-permission-p)
      (action)
      (insert (format "%s" last-command-event))))

(define-command (agent-shell-permission-allow)
  "Allow what the agent asks, this time."
  (agent-shell--on-box (lambda () (agent-shell--answer "allow_once"))))

(define-command (agent-shell-permission-allow-always)
  "Allow what the agent asks, from now on."
  (agent-shell--on-box (lambda () (agent-shell--answer "allow_always"))))

(define-command (agent-shell-permission-view)
  "Show the changes that the agent asks to make."
  (agent-shell--on-box
   (lambda ()
     (let ((diffs (list-ref (car (agent-shell--data (agent-shell--fragment "permission"))) 7)))
       (when (null? diffs) (user-error "No changes to view"))
       (get-buffer-create "*agent-shell-diff*")
       (set! agent-shell--diff-shell agent-shell--buffer)
       (with-current-buffer "*agent-shell-diff*"
         (set-inhibit-read-only #t)
         (set-buffer-read-only #f)
         (erase-buffer)
         (insert (string-join (map agent-shell--unified-diff diffs) "\n") "\n")
         (set-inhibit-read-only #f)
         (diff-mode)
         (local-set-key "y" 'agent-shell-diff-accept-all)
         (local-set-key "C-c C-c" 'agent-shell-diff-reject-all)
         (local-set-key "q" 'agent-shell-diff-quit)
         (goto-char (point-min)))
       (switch-to-buffer-other-window "*agent-shell-diff*")))))

(define agent-shell--diff-shell #f)

(define (agent-shell--unified-diff diff)
  "Return DIFF, a list (PATH OLD NEW), as a unified diff."
  (let ((old (agent-shell--lines (cadr diff)))
        (new (agent-shell--lines (caddr diff))))
    (string-join
     (append (list (string-append "--- " (car diff))
                   (string-append "+++ " (car diff))
                   "@@ -1 +1 @@")
             (map (lambda (line) (string-append "-" line)) (agent-shell--changed-lines old new))
             (map (lambda (line) (string-append "+" line)) (agent-shell--changed-lines new old)))
     "\n")))

(define (agent-shell--diff-answer kind)
  (switch-to-buffer agent-shell--diff-shell)
  (agent-shell--select agent-shell--diff-shell)
  (kill-buffer "*agent-shell-diff*")
  (unless (agent-shell--fragment "permission") (user-error "No permission is being asked"))
  (agent-shell--answer kind))

(define-command (agent-shell-diff-accept-all)
  "Accept the changes shown."
  (agent-shell--diff-answer "allow_once"))

(define-command (agent-shell-diff-reject-all)
  "Reject the changes shown and interrupt the agent."
  (agent-shell--diff-answer "reject_once")
  (agent-shell--interrupt #t))

(define-command (agent-shell-diff-quit)
  "Close the changes without answering."
  (kill-buffer "*agent-shell-diff*"))

;;; 項目の移動と折りたたみ

(define (agent-shell--header-at-point)
  "Return (FRAGMENT SECTION) for the header point is on, or #f."
  (let loop ((fragments agent-shell--fragments))
    (if (null? fragments)
        #f
        (let* ((fragment (car fragments))
               (start (agent-shell--start fragment))
               (found (filter (lambda (section)
                                (let ((at (+ start (car section))))
                                  (and (>= (point) at)
                                       (<= (point)
                                           (+ at (string-length (agent-shell--header (cadr section))))))))
                              (agent-shell--sections fragment))))
          (if (null? found)
              (loop (cdr fragments))
              (list fragment (cadr (car found))))))))

(define-command (agent-shell-ui-toggle-fragment)
  "Show or hide the body of the block at point."
  (let ((header (agent-shell--header-at-point)))
    (unless header (user-error "No block here"))
    (let ((fragment (car header))
          (section (cadr header))
          (position (point)))
      (if (equal? (car fragment) (car section))
          (agent-shell--update (car fragment)
                               (not (agent-shell--expanded fragment))
                               (agent-shell--data fragment))
          (agent-shell--update-member fragment (car section)
                                      (not (agent-shell--expanded section))
                                      (agent-shell--data section)))
      (goto-char position)
      (beginning-of-line)
      (skip-chars-forward " "))))

(define (agent-shell--items)
  "Return the positions of the prompts, the block headers and the buttons."
  (let loop ((fragments agent-shell--fragments)
             (items (list (marker-position agent-shell--input-marker))))
    (if (null? fragments)
        items
        (let* ((fragment (car fragments))
               (own (cond ((eq? (agent-shell--kind fragment) 'permission)
                           (map car (agent-shell--button-spans fragment)))
                          ((eq? (agent-shell--kind fragment) 'input)
                           (list (+ (agent-shell--start fragment)
                                    (string-length agent-shell--prompt))))
                          (else (map (lambda (section)
                                       (+ (agent-shell--start fragment) (car section)))
                                     (agent-shell--sections fragment))))))
          (loop (cdr fragments) (append own items))))))

(define (agent-shell--move positions)
  (unless (null? positions) (goto-char (car positions))))

(define (agent-shell--typing)
  "Return #t and insert the character if n or p was typed at the prompt."
  (and (member (format "%s" last-command-event) '("n" "p"))
       (>= (point) (marker-position agent-shell--input-marker))
       (begin (insert (format "%s" last-command-event)) #t)))

(define-command (agent-shell-next-item)
  "Move to the next prompt, block or button.
In the input, after `/' or `@', complete a command of the agent or a file."
  (agent-shell--check-buffer)
  (unless (or (agent-shell--typing) (agent-shell--complete))
    (agent-shell--move (filter (lambda (position) (> position (point))) (agent-shell--items)))))

(define-command (agent-shell-previous-item)
  "Move to the previous prompt, block or button."
  (agent-shell--check-buffer)
  (unless (agent-shell--typing)
    (agent-shell--move
     (reverse (filter (lambda (position) (< position (point))) (agent-shell--items))))))

;;; 設定の項目
;; 項目は (ID 名前 説明 分類 種類 今の値 値の一覧 旧形式か), 値は (値 名前 説明 まとまり).

(define (agent-shell--config-option-id option) (list-ref option 0))
(define (agent-shell--config-option-name option) (list-ref option 1))
(define (agent-shell--config-option-category option) (list-ref option 3))
(define (agent-shell--config-option-current option) (list-ref option 5))
(define (agent-shell--config-option-values option) (list-ref option 6))

(define (agent-shell--config-option-by-category category)
  "Return the option of CATEGORY, preferring the one whose id is CATEGORY, or #f."
  (let ((matches (filter (lambda (option)
                           (equal? (agent-shell--config-option-category option) category))
                         (acp--config-options))))
    (cond ((assoc category matches) (assoc category matches))
          ((null? matches) #f)
          (else (car matches)))))

(define (agent-shell--config-option-value-name option value)
  (let ((entry (assoc value (agent-shell--config-option-values option))))
    (if (and entry (not (equal? (cadr entry) ""))) (cadr entry) value)))

(define (agent-shell--current-name category)
  "Return the name of the current value of the option of CATEGORY, or #f."
  (let ((option (agent-shell--config-option-by-category category)))
    (and option
         (not (equal? (agent-shell--config-option-current option) ""))
         (agent-shell--config-option-value-name
          option (agent-shell--config-option-current option)))))

(define (agent-shell--select-config-options)
  "Return the options that can be selected.  The legacy model list is not one."
  (filter (lambda (option)
            (and (equal? (list-ref option 4) "select") (not (list-ref option 7))))
          (acp--config-options)))

(define (agent-shell--more-config-option-count)
  (let ((shown (map agent-shell--config-option-by-category '("model" "thought_level" "mode"))))
    (length (filter (lambda (option) (not (member option shown)))
                    (agent-shell--select-config-options)))))

(define (agent-shell--current-mode-id)
  (let ((option (agent-shell--config-option-by-category "mode")))
    (if option (agent-shell--config-option-current option) agent-shell--mode-id)))

(define (agent-shell--resolve-session-mode-name id)
  (let ((mode (assoc id (acp--modes))))
    (if (and mode (not (equal? (cadr mode) ""))) (cadr mode) id)))

;;; 使用量
;; 使用量は (コンテキストの使用量 大きさ 費用 通貨). 知らされていない数は #f.

(define (agent-shell--round number)
  (quotient (+ number 0.5) 1))

(define (agent-shell--format-number-compact number)
  (cond ((>= number 1000000000) (format "%db" (agent-shell--round (/ number 1000000000.0))))
        ((>= number 1000000) (format "%dm" (agent-shell--round (/ number 1000000.0))))
        ((>= number 1000) (format "%dk" (agent-shell--round (/ number 1000.0))))
        (else (format "%d" number))))

(define (agent-shell--usage-context usage)
  "Return (USED SIZE PERCENT) of the context in USAGE, or #f without a size."
  (let ((used (or (car usage) 0))
        (size (cadr usage)))
    (and size (> size 0) (list used size (/ (* 100.0 used) size)))))

(define (agent-shell--usage-percent percent)
  (let ((tenths (agent-shell--round (* percent 10))))
    (format "%d.%d%%" (quotient tenths 10) (remainder tenths 10))))

(define (agent-shell--usage-bar percent)
  "Return PERCENT as an 8 cell bar, whose last cell fills only at 100."
  (let ((filled (max 0 (min (agent-shell--round (* percent 0.08))
                            (if (>= percent 100) 8 7)))))
    (string-append (substring "████████" 0 filled) (substring "░░░░░░░░" filled 8))))

(define (agent-shell--format-cost usage)
  "Return the cost of USAGE, rounded up to the next cent."
  (let* ((scaled (- (* (or (list-ref usage 2) 0) 100) 0.000000001))
         (whole (quotient scaled 1))
         (cents (if (< whole scaled) (+ whole 1) whole))
         (currency (list-ref usage 3)))
    (format "%s%d.%02d"
            (if (member currency '("" "USD")) "$" (string-append currency " "))
            (quotient cents 100)
            (remainder cents 100))))

(define (agent-shell--usage-cost-p usage)
  (and (list-ref usage 2) (> (list-ref usage 2) 0)))

(define (agent-shell--reset-time resets)
  "Return the RFC 3339 time RESETS in the local time, or \"\"."
  (condition-case nil
      (format-time-string "%m-%d %H:%M" (date-to-time resets))
    (error "")))

(define (agent-shell--meter-row meter)
  "Return the line of METER, a list (NAME PERCENT RESETS-AT STATUS DESCRIPTION)."
  (let ((percent (cadr meter))
        (reset (agent-shell--reset-time (caddr meter))))
    (if percent
        (string-append (car meter) "  " (agent-shell--usage-percent percent) " "
                       (agent-shell--usage-bar percent)
                       (if (equal? reset "") "" (string-append "  resets " reset)))
        (string-append (car meter) "  " (list-ref meter 4)))))

(define (agent-shell-usage-multiline-format usage)
  "Return USAGE as a table of the context, the cost and the limits of the plan."
  (let ((context (agent-shell--usage-context usage)))
    (string-join
     (append
      (if context
          (list (string-append "Context  "
                               (agent-shell--usage-percent (caddr context))
                               " "
                               (agent-shell--usage-bar (caddr context))))
          '())
      (if (agent-shell--usage-cost-p usage)
          (list (string-append (if context "Cost     " "Cost  ") (agent-shell--format-cost usage)))
          '())
      (map agent-shell--meter-row (acp--quota)))
     "\n\n")))

(define (agent-shell--quota-indicator)
  "Return the fullest limit of the plan for the mode line, or #f."
  (let loop ((meters (acp--quota)) (most #f))
    (cond ((pair? meters)
           (let ((percent (cadr (car meters))))
             (loop (cdr meters)
                   (if (and percent (or (not most) (> percent (cadr most)))) (car meters) most))))
          (most (format "%s %d%%" (car most) (agent-shell--round (cadr most))))
          (else #f))))

(define (agent-shell--context-usage-indicator usage)
  (let ((context (agent-shell--usage-context usage)))
    (cond ((not (and agent-shell-show-context-usage-indicator context)) #f)
          ((eq? agent-shell-show-context-usage-indicator 'detailed)
           (format "%s/%s (%d%%)"
                   (agent-shell--format-number-compact (car context))
                   (agent-shell--format-number-compact (cadr context))
                   (agent-shell--round (caddr context))))
          ((<= (caddr context) 0) #f)
          (else (let ((level (min 8 (+ 1 (quotient (caddr context) 12.5)))))
                  (substring "▁▂▃▄▅▆▇█" (- level 1) level))))))

(define (agent-shell--update-mode-line)
  "Show the model, the thought level, the session mode and the usage in the mode line."
  (if (acp--running-p)
      (agent-shell--show-mode-line)
      (set-mode-line-info "")))

(define (agent-shell--show-mode-line)
  (let* ((usage (acp--usage))
         (mode (agent-shell--current-mode-id))
         (more (agent-shell--more-config-option-count))
         (parts (filter (lambda (part) part)
                        (list (agent-shell--current-name "model")
                              (agent-shell--current-name "thought_level")
                              (and (not (equal? mode ""))
                                   (agent-shell--resolve-session-mode-name mode))
                              (agent-shell--context-usage-indicator usage)
                              (and agent-shell-show-cost-indicator
                                   (agent-shell--usage-cost-p usage)
                                   (agent-shell--format-cost usage))
                              (agent-shell--quota-indicator)))))
    (set-mode-line-info
     (string-append (string-join (map (lambda (part) (string-append "➤ " part)) parts) " ")
                    (if (> more 0) (format " (+%s)" more) "")
                    (if agent-shell--busy-frame
                        (string-append " " (agent-shell--busy-string agent-shell--busy-frame))
                        "")))))

;;; 待ちの表示

(define (agent-shell--busy-frames)
  (let ((frames agent-shell-busy-indicator-frames))
    (cond ((pair? frames) frames)
          ((eq? frames 'circle) '("◴" "◷" "◶" "◵"))
          ((eq? frames 'wave) '("▁" "▂" "▃" "▄" "▅" "▆" "▇" "█" "▇" "▆" "▅" "▄" "▃" "▂"))
          ((eq? frames 'dots-block) '("⣷" "⣯" "⣟" "⡿" "⢿" "⣻" "⣽" "⣾"))
          ((eq? frames 'dots-round) '("⠋" "⠙" "⠹" "⠸" "⠼" "⠴" "⠦" "⠧" "⠇" "⠏"))
          (else '("░   " "░░  " "░░░ " "░░░░" "░░░ " "░░  " "░   " "    ")))))

(define (agent-shell--busy-string n)
  (let ((frames (agent-shell--busy-frames)))
    (list-ref frames (remainder n (length frames)))))

(define (agent-shell--animate)
  "Advance the busy indicator of the loaded shell.  Return #t if the mode line changed."
  (let ((frame (and agent-shell-show-busy-indicator
                    (acp--busy-p)
                    (quotient (* (current-time) 10) 1))))
    (cond ((equal? frame agent-shell--busy-frame) #f)
          (else
           (set! agent-shell--busy-frame frame)
           (agent-shell--update-mode-line)
           #t))))

(define-command (agent-shell-show-usage)
  "Show the usage of the session in the echo area."
  (agent-shell--check-buffer)
  (let ((usage (acp--usage)))
    (unless (or (agent-shell--usage-context usage) (pair? (acp--quota)))
      (user-error "Usage not available"))
    (message "\n%s\n" (agent-shell-usage-multiline-format usage))))

;;; 切り替え

(define (agent-shell--check-session)
  (agent-shell--check-buffer)
  (unless (and (acp--running-p) agent-shell--ready) (user-error "No active session")))

(define (agent-shell--set-config-option option value success failure)
  "Ask the agent to set OPTION to VALUE, then show SUCCESS, or FAILURE and the reason."
  (set! agent-shell--change-message success)
  (set! agent-shell--failure-message failure)
  (acp--set-config-option (agent-shell--config-option-id option) value))

(define (agent-shell--read-choice prompt choices current)
  "Ask with PROMPT for one of CHOICES and return it.
CHOICES is a list of (LABEL . VALUE); the default is the label of CURRENT."
  (let loop ((rest choices))
    (cond ((and (pair? rest) (not (equal? (cadr (car rest)) current))) (loop (cdr rest)))
          (else
           (let* ((default (if (pair? rest) (car (car rest)) #f))
                  (label (completing-read prompt (map car choices) #f #t "" #f default))
                  (choice (assoc label choices)))
             (unless choice (user-error "Unknown choice: %s" label))
             choice)))))

(define (agent-shell--set-mode id)
  "Change the session to the mode ID."
  (let ((option (agent-shell--config-option-by-category "mode")))
    (if option
        (agent-shell--set-config-option
         option id
         (format (translate-message "Session mode: %s")
                 (agent-shell--config-option-value-name option id))
         (translate-message "Failed to change session mode"))
        (begin
          (set! agent-shell--failure-message (translate-message "Failed to change session mode"))
          (acp--set-mode id)))))

(define (agent-shell--check-modes)
  (agent-shell--check-session)
  (when (null? (acp--modes)) (user-error "No session modes available")))

(define-command (agent-shell-cycle-session-mode)
  "Change to the next mode of the session."
  (agent-shell--check-modes)
  (let* ((modes (map car (acp--modes)))
         (rest (member (agent-shell--current-mode-id) modes)))
    (agent-shell--set-mode (if (and rest (pair? (cdr rest))) (cadr rest) (car modes)))))

(define-command (agent-shell-set-session-mode . args)
  "Change the mode of the session.
ARGS is optionally the mode."
  (agent-shell--check-modes)
  (if (pair? args)
      (agent-shell--set-mode (car args))
      (let* ((current (agent-shell--current-mode-id))
             (choice (agent-shell--read-choice
                      (translate-message "Set session mode: ")
                      (map (lambda (mode)
                             (list (agent-shell--resolve-session-mode-name (car mode)) (car mode)))
                           (acp--modes))
                      current)))
        (when (equal? (cadr choice) current)
          (user-error "Session mode already %s" (car choice)))
        (agent-shell--set-mode (cadr choice)))))

(define (agent-shell--set-option-of-category category prompt missing already success failure labels)
  "Read a value of the option of CATEGORY with PROMPT and set it.
LABELS returns the text of each value in the completion.  SUCCESS and FAILURE are shown after
the change, ALREADY when the value is the current one, and MISSING without the option."
  (agent-shell--check-session)
  (let ((option (agent-shell--config-option-by-category category)))
    (unless (and option (pair? (agent-shell--config-option-values option))) (user-error "%s" missing))
    (let* ((current (agent-shell--config-option-current option))
           (choice (agent-shell--read-choice
                    prompt
                    (map (lambda (value) (list (labels value) (car value)))
                         (agent-shell--config-option-values option))
                    current))
           (name (agent-shell--config-option-value-name option (cadr choice))))
      (when (equal? (cadr choice) current) (user-error already name))
      (agent-shell--set-config-option
       option (cadr choice)
       (format success name)
       failure))))

(define-command (agent-shell-set-session-model)
  "Change the model of the session."
  (agent-shell--set-option-of-category
   "model" (translate-message "Set model: ")
   (translate-message "No session models available")
   (translate-message "Session model already %s")
   (translate-message "Model: %s") (translate-message "Failed to change model")
   (lambda (value) (format "%s (%s)" (cadr value) (car value)))))

(define-command (agent-shell-set-session-thought-level)
  "Change the thought level, or reasoning effort, of the session."
  (agent-shell--set-option-of-category
   "thought_level" (translate-message "Set thought level: ")
   (translate-message "Agent does not advertise a thought level option for this session")
   (translate-message "Thought level already %s")
   (translate-message "Thought level: %s") (translate-message "Failed to change thought level")
   cadr))

(define (agent-shell--config-option-value-choices option)
  "Return (LABEL VALUE) of OPTION, adding the group to the names that occur twice."
  (let ((values (agent-shell--config-option-values option)))
    (map (lambda (value)
           (list (if (and (not (equal? (list-ref value 3) ""))
                          (< 1 (length (filter (lambda (other) (equal? (cadr other) (cadr value)))
                                               values))))
                     (format "%s (%s)" (cadr value) (list-ref value 3))
                     (cadr value))
                 (car value)))
         values)))

(define-command (agent-shell-set-session-config-option)
  "Change one of the config options of the session."
  (agent-shell--check-session)
  (let ((options (agent-shell--select-config-options)))
    (when (null? options) (user-error "No session config options available"))
    (let* ((label (completing-read "Set session option: "
                                   (map agent-shell--config-option-name options) #f #t))
           (option (let loop ((rest options))
                     (cond ((null? rest) (user-error "Unknown session config option: %s" label))
                           ((equal? (agent-shell--config-option-name (car rest)) label) (car rest))
                           (else (loop (cdr rest))))))
           (current (agent-shell--config-option-current option))
           (choice (agent-shell--read-choice
                    (translate-message "Set value: ")
                    (agent-shell--config-option-value-choices option)
                    current)))
      (when (equal? (cadr choice) current) (user-error "%s already %s" label (car choice)))
      (agent-shell--set-config-option
       option (cadr choice)
       (string-append label ": " (car choice))
       (translate-message "Failed to change config option")))))

(define (agent-shell--region-context)
  "Return the region, or else the current line, with its file and line numbers."
  (let* ((region (region-active-p))
         (start (if region (region-beginning) (line-beginning-position)))
         (end (if region (region-end) (line-end-position)))
         (first (line-number-at-pos start))
         ;; 次の行の先頭で終わるリージョンは, その行を数えない
         (last (line-number-at-pos (if (> end start) (- end 1) end)))
         (text (buffer-substring
                start
                (if (and (> end start) (equal? (buffer-substring (- end 1) end) "\n")) (- end 1) end)))
         (source (or (buffer-file-name) (buffer-name))))
    (string-append source ":" (number->string first)
                   (if (> last first) (string-append "-" (number->string last)) "")
                   "\n\n```\n" text "\n```\n")))

(define-command (agent-shell-send-region)
  "Put the region, or else the current line, with its file and line numbers into the agent input."
  (agent-shell--insert-context (agent-shell--region-context)))

(define (agent-shell--insert-context context)
  "Put CONTEXT into the input of the shell of the current buffer."
  (switch-to-buffer-other-window (agent-shell--shell-buffer))
  (goto-char (point-max))
  (insert context))

;;; ファイルの読み書き

(define (agent-shell--file-text path)
  "Return the text of the file PATH, taken from its buffer if it is visited, or #f."
  (let ((buffer (find-buffer-visiting path)))
    (cond (buffer (with-current-buffer buffer (buffer-substring (point-min) (point-max))))
          ((file-exists? path) (read-file-string path))
          (else #f))))

(define (agent-shell--lines-from text line limit)
  "Return LIMIT lines of TEXT starting at LINE, the whole of it without both."
  (if (not (or line limit))
      text
      (let loop ((lines (split-string text "\n")) (skip (- (or line 1) 1)) (count 0) (taken '()))
        (cond ((or (null? lines) (and limit (= count limit)))
               (string-join (reverse taken) "\n"))
              ((> skip 0) (loop (cdr lines) (- skip 1) count taken))
              (else (loop (cdr lines) 0 (+ count 1) (cons (car lines) taken)))))))

(define (agent-shell--write-file path content)
  "Put CONTENT into the buffer of the file PATH and save it."
  (make-directory (file-name-directory path))
  (with-current-buffer (find-file-noselect path)
    (let ((position (point)))
      (erase-buffer)
      (insert content)
      (goto-char (min position (point-max))))
    (basic-save-buffer)))

(define (agent-shell--answer-file token path thunk)
  "Answer the file request TOKEN of PATH with the text that THUNK returns, or with its error."
  (condition-case err
      (let ((text (thunk)))
        (if text
            (acp--respond-file token #t text)
            (acp--respond-file token #f (string-append "Resource not found (ENOENT): " path) -32002)))
    (error (acp--respond-file token #f (error-message-string err)))))

;;; 出来事

(define (agent-shell--log text)
  (get-buffer-create "*acp-log*")
  (with-current-buffer "*acp-log*"
    (goto-char (point-max))
    (insert text)))

(define (agent-shell--handle event)
  "Show EVENT of the agent in the current buffer."
  (let ((type (car event))
        (args (cdr event)))
    (cond ((equal? type "message") (agent-shell--message (car args)))
          ((equal? type "thought") (agent-shell--thought (car args)))
          ((equal? type "ready")
           (set! agent-shell--ready #t)
           (set! agent-shell--mode-id (car args))
           (agent-shell--update-mode-line))
          ((equal? type "tool") (agent-shell--tool (string-append "tool-" (car args)) args))
          ((equal? type "permission")
           (let ((options (list-ref args 8)))
             (agent-shell--remove "permission")
             (agent-shell--add "permission" 'permission #t (list args options))
             (goto-char (car (car (agent-shell--button-spans
                                   (agent-shell--fragment "permission")))))))
          ((equal? type "plan")
           (let ((old (agent-shell--fragment "plan")))
             (agent-shell--remove "plan")
             (agent-shell--add "plan" 'plan (if old (agent-shell--expanded old) #t) (car args))))
          ((equal? type "mode")
           (set! agent-shell--mode-id (car args))
           (agent-shell--update-mode-line)
           (message "Session mode: %s" (agent-shell--resolve-session-mode-name (car args))))
          ((equal? type "status") (agent-shell--update-mode-line))
          ((equal? type "changed")
           (agent-shell--update-mode-line)
           (message "%s" agent-shell--change-message))
          ((equal? type "failed")
           (message "%s: %s" agent-shell--failure-message (car args)))
          ((equal? type "done")
           ;; 次の回の計画は, 別の断片にする
           (set! agent-shell--fragments
                 (map (lambda (fragment)
                        (if (equal? (car fragment) "plan")
                            (cons (agent-shell--new-id "plan") (cdr fragment))
                            fragment))
                      agent-shell--fragments))
           (agent-shell--turn-end (car args)))
          ((equal? type "error") (agent-shell--block (string-append "Error: " (car args))))
          ((equal? type "log") (agent-shell--log (car args)))
          ((equal? type "steered") (agent-shell--steered (car args) (cadr args)))
          ((equal? type "read-file")
           (agent-shell--answer-file
            (car args) (cadr args)
            (lambda ()
              (let ((text (agent-shell--file-text (cadr args))))
                (cond (text (agent-shell--lines-from text (caddr args) (list-ref args 3)))
                      ;; Gemini CLI (0.66) は, ACP のエラーから「ファイルが無い」と分からず,
                      ;; 新しいファイルを作れなくなる. 空の内容を返すと, 作れる
                      ((equal? agent-shell--config "gemini-cli") "")
                      (else #f))))))
          ((equal? type "write-file")
           (agent-shell--answer-file
            (car args) (cadr args)
            (lambda () (agent-shell--write-file (cadr args) (caddr args)) "")))
          ((equal? type "exit")
           (agent-shell--remove "permission")
           (set! agent-shell--ready #f)
           (set! agent-shell--active-prompt #f)
           (set! agent-shell--pending-prompts '())
           (set! agent-shell--busy-frame #f)
           (set-mode-line-info "")
           (agent-shell--collapse-open-group)
           (agent-shell--block (if (equal? (car args) "")
                                   "Agent exited"
                                   (string-append "Agent exited\n" (car args))))))))

(define (agent-shell--tick-shell name)
  "Show what the agent of the shell NAME sent.  Return the number of changes."
  (agent-shell--select name)
  (with-current-buffer name
    (let ((events (acp--read)))
      (for-each (lambda (event)
                  ;; 問いの間に, ほかのシェルを読み込んでいることがある
                  (agent-shell--select name)
                  (agent-shell--handle event))
                events)
      (+ (length events) (if (agent-shell--animate) 1 0)))))

(define (agent-shell-tick)
  "Show what the agents sent.  Return the number of changes."
  (agent-shell--drop-dead)
  (let loop ((names (map car agent-shell--states)) (count 0))
    (if (null? names)
        count
        (loop (cdr names) (+ count (agent-shell--tick-shell (car names)))))))

(provide 'agent-shell)

;;; agent-shell.scm ends here

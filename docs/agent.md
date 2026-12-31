# エージェントのマニュアル

`M-x agent-shell` は、コーディングエージェントとエディタの中でやり取りするコマンドです。通信には [Agent Client Protocol](https://agentclientprotocol.com/) (ACP) のバージョン 1 を使います。画面とキーは [agent-shell](https://github.com/xenodium/agent-shell) 1.1.12 に合わせています。画面のアプリでもターミナルでも使えます。

## 準備

初めの設定は Claude のアダプタです。次のようにインストールします。

```bash
npm install -g --prefix "$HOME/.local" @agentclientprotocol/claude-agent-acp
```

認証には Claude Code のログインを使います。先に `claude` でログインしてください。送った指示は、そのアカウントの利用量に数えられます。

エージェントのコマンドは `PATH` から探し、無ければ `~/.local/bin` を探します。

## 始め方

1. 作業するプロジェクトのファイルを開きます。
2. `M-x agent-shell` を実行します。バッファ `Claude @ プロジェクト名` が開き、始めの案内が出ます。
3. `Claude>` の後に指示を打ち、`RET` で送ります。

エージェントの作業ディレクトリは、`M-x agent-shell` を実行したバッファのディレクトリです。プロジェクト名は、そこから上にたどって `.git` のあるディレクトリの名前です。`.git` が無ければ、作業ディレクトリの名前になります。

起動が終わる前に送ると、`Starting agent, please wait` と出ます。入力は残るので、少し待ってから `RET` を押します。

改行は `C-j` で入れます。プロンプトより前の記録は書き換えられません。

同じプロジェクトで `M-x agent-shell` をもう一度実行すると、前のシェルに切り替わります。

`help` と打って `RET` を押すと、キーとコマンドの一覧が出ます。`clear` は、セッションを残したまま記録を消します。

始めの案内を出さないようにするには、次のように設定します。

```scheme
(set! agent-shell-show-welcome-message #f)
```

## 画面の見方

送った指示の下に、エージェントの応答が順に出ます。

```text
Claude> README の誤字を直して

▶ Thought, read a file

誤字が 1 か所ありました。

▼ Edited a file

  ▶ ✓ Edit README.md +1 -1

Claude>
```

| 表示 | 内容 |
| :--- | :--- |
| `✶ Thinking` | エージェントの思考 |
| `Plan` | 作業の計画 |
| `◔` | 待っているか、動いているツール |
| `✓` | 成功したツール |
| `✗` | 失敗したツール |
| `+1 -1` | ファイルの変更で増えた行数と減った行数 |

アイコンの色は状態を表します。待っているツールは灰、動いているツールは黄、成功は緑、失敗は赤です。

`▶` の付いた見出しは、中身を閉じています。見出しの上で `RET` を押すと開き、もう一度押すと閉じます。思考とツールは閉じた状態で、計画は開いた状態で出ます。

## まとまり

続けて届いた思考とツールは、1 つの見出しの下にまとまります。見出しは `Ran 2 commands, edited a file` のように、何をしたかを表します。終わっていない操作があるうちは `Run a command` のように現在形です。種類の無いツールが 1 つだけのときは、そのツールの題名が出ます。

まとまりは、応答の文や計画が届くと区切れます。作業中のまとまりは開いていて、次の表示に移るか、作業が終わると閉じます。開き方は、次の変数で変えます。

| 値 | 動き |
| :--- | :--- |
| `'latest` (初期値) | 作業中のまとまりだけを開く |
| `#t` | すべて開く |
| `#f` | すべて閉じる |

```scheme
(set! agent-shell-activity-group-expand-by-default #f)
```

## 移動

| キー | 動き |
| :--- | :--- |
| `TAB` | 次のプロンプト、見出し、ボタンに移る |
| `S-TAB` | 前のプロンプト、見出し、ボタンに移る |
| `n` / `p` | `TAB` / `S-TAB` と同じ (入力の中では文字を打つ) |

## 許可

エージェントが操作の許可を聞くと、次の枠が出て、カーソルが最初のボタンに移ります。

```text
╭─

    ⚠ Tool Permission ⚠


    Edit README.md


    [ View (v) ] [ Allow (y) ] [ Reject (C-c C-c) ] [ Always Allow (!) ]


╰─
```

枠の上で、次のキーを押して答えます。ボタンの名前と数は、エージェントによって違います。

| キー | 動き |
| :--- | :--- |
| `y` | 今回だけ許可する |
| `!` | これからも許可する |
| `C-c C-c` | 断って、作業を中断する |
| `v` | 変更の内容を見る |

`v` を押すと、バッファ `*agent-shell-diff*` に、消える行 (`-`) と増える行 (`+`) が `diff-mode` の色で出ます。このバッファでは、次のキーを使います。

| キー | 動き |
| :--- | :--- |
| `y` | 今回だけ許可する |
| `C-c C-c` | 断って、作業を中断する |
| `q` | 答えずに閉じる |

エージェントの側の設定で許可してある操作は、聞かれません。

## 順番待ち

エージェントの作業中に `RET` で送った指示は、順番を待ちます。エコー領域には、作業中の指示が `active`、待っている指示が `queued` として出ます。

作業が正常に終わると、待っている指示を 1 つにまとめて送ります。中断したときは、続けて送るかどうかを聞きます。それ以外の理由で止まったときは、送らずに残します。残った指示は、次の作業が正常に終わったときに送ります。

## 作業中の指示の追加

作業中に `M-RET` で送ると、順番を待たずに、作業中の回へ指示を足します。エージェントが対応していないときは、`RET` と同じように順番を待ちます。Claude のアダプタは対応しています。

## 作業中の表示

エージェントの作業中は、モード行の右に動く印が出ます。画面のアプリでは、1 秒ごとに変わります。

```scheme
(set! agent-shell-busy-indicator-frames 'circle) ; 'wide (初期値), 'wave, 'dots-block, 'dots-round, 文字列の一覧
(set! agent-shell-show-busy-indicator #f)        ; 出さない
```

## 補完

入力の中で、次の語を打ってから `TAB` を押すと補完します。

| 入力 | 候補 |
| :--- | :--- |
| 行の初めの `/` | エージェントのコマンド |
| `@` | プロジェクトのファイル (git のリポジトリなら、git の知っているファイル) |

## 返事の表示

返事の Markdown は、見出し、太字、インラインコード、コードブロック、リンクの記号を取って、色を付けて出します。記号のまま出すには、次のように設定します。

```scheme
(set! agent-shell-render-markdown #f)
```

## やり取りを読む、指示を書く

| コマンド | 内容 |
| :--- | :--- |
| `M-x agent-shell-viewport` | やり取りを 1 つずつ読む (`n` 次、`p` 前、`r` 返事、`q` 終了) |
| `M-x agent-shell-prompt-compose` | 専用のバッファで指示を書く (`C-c C-c` 送る、`C-c C-k` やめる) |

## 中断

`C-c C-c` を押して `y` と答えると、作業を中断します。確認を省くには、次のように設定します。

```scheme
(set! agent-shell-confirm-interrupt #f)
```

## モード

モードは、エージェントが何を聞かずに実行するかを決めます。使えるモードはエージェントごとに違います。

| キー | 動き |
| :--- | :--- |
| `C-TAB` | 次のモードに変える |
| `C-c C-m` | 名前を選んで変える |

Claude のアダプタのモードは次のとおりです。画面には名前が出ます。設定には ID を書きます。

| 名前 | ID | 内容 |
| :--- | :--- | :--- |
| `Manual` | `default` | 変更の前に聞く |
| `Accept edits` | `acceptEdits` | ファイルの編集は聞かずに実行する |
| `Plan` | `plan` | 調べて計画を立てる (変更しない) |
| `Auto` | `auto` | 実行してよいかをモデルが判断する |
| `Bypass permissions` | `bypassPermissions` | 何も聞かずに実行する |

始めのモードは、エージェントの設定に従います。いつも同じモードで始めるには、次のように指定します。

```scheme
(set! agent-shell-anthropic-default-session-mode-id "default")
```

## モデルと思考の深さ

モード行のモードの名前 (`Claude`) の後に、今のモデル、思考の深さ、モードが出ます。

```text
➤ Opus 5.6 ➤ Default ➤ Auto ➤ 29k/200k (15%)
```

モデル、思考の深さ、モードのほかに選べる設定の項目があると、その数が `(+1)` のように後ろに付きます。何を選べるかは、エージェントとモデルによって違います。

| キー | 動き |
| :--- | :--- |
| `C-c C-v` | モデルを選ぶ |
| `C-c C-t` | 思考の深さを選ぶ |
| `C-c C-s` | 設定の項目を選んでから、値を選ぶ |

## 使用量

`29k/200k (15%)` は、会話の文脈 (コンテキスト) の使用量、大きさ、割合です。エージェントが知らせるまでは出ません。

`M-x agent-shell-show-usage` は、割合の棒と費用をエコー領域に出します。費用は、エージェントが知らせたときだけ出ます。

```text
Context  27.4% ██░░░░░░

Cost     $8.91
```

モード行の表示は、次の変数で変えます。

| 変数 | 値 |
| :--- | :--- |
| `agent-shell-show-context-usage-indicator` | `'detailed` (初期値) は使用量と割合、`#t` は 1 文字の棒、`#f` は出さない |
| `agent-shell-show-cost-indicator` | `#t` は費用を出す (初期値は `#f`) |

契約プランの利用枠 (5 時間と週の上限など) を知らせるエージェントでは、最も埋まった枠がモード行に出ます。`M-x agent-shell-show-usage` は、すべての枠と、元に戻る時刻も出します。

```text
5-hour limit  25.0% ██░░░░░░  resets 12-31 15:10

Weekly limit  70.0% ██████░░  resets 01-02 16:00
```

## ファイル

エージェントによって、ファイルの扱い方が違います。

| 扱い方 | エージェントの例 | 内容 |
| :--- | :--- | :--- |
| エディタを通す | Gemini CLI | 保存していないバッファの内容を読む。書いたファイルは、バッファに入れて保存する |
| 直接読み書きする | Claude のアダプタ | 保存していない変更は見えない |

エディタを通す読み書きは、セッションのディレクトリの中に限ります。外のファイルも読ませるには、次のように設定します (書き込みは、中に限ったままです)。

```scheme
(set! agent-shell-file-system-access 'read-anywhere)
```

エディタを通さないようにするには、次のように設定します。

```scheme
(set! agent-shell-file-system-access #f)
```

Claude を使うときは、次のようにします。

- 指示を送る前に `C-x s` でバッファを保存します。
- 変えられたファイルをバッファに自動で読み直すには、`M-x global-auto-revert-mode` を使います。

次のコマンドは、ファイルの内容を入力に入れます。

| コマンド | 入れるもの |
| :--- | :--- |
| `M-x agent-shell-send-region` | リージョン (無ければ今の行) と、ファイルの名前と行番号 |
| `M-x agent-shell-send-dwim` | リージョン。コンパイルや grep の結果の行では、エラーの文と、指している行。どちらでもなければ今の行 |

## 終了

シェルのバッファを `C-x k` で閉じると、そのエージェントが終了します。エージェントが先に終了したときは `Agent exited` と出ます。次の指示を `RET` で送ると起動し直すので、起動を待ってからもう一度 `RET` を押します。

## 別のエージェントと、複数のシェル

シェルは、いくつでも同時に使えます。

| コマンド | 内容 |
| :--- | :--- |
| `M-x agent-shell-new-shell` | エージェントを選んで、新しいシェルを始める |
| `M-x agent-shell-anthropic-start-claude-code` | 新しい Claude のシェル |
| `M-x agent-shell-google-start-gemini` | 新しい Gemini CLI のシェル |
| `M-x agent-shell-openai-start-codex` | 新しい Codex のシェル |

`M-x agent-shell` が始めるエージェントは、次のように変えます。`#f` にすると、毎回聞きます。

```scheme
(set! agent-shell-preferred-agent-config "gemini-cli")
```

エージェントの一覧は、変数 `agent-shell-agent-configs` にあります (Claude、Gemini CLI、Codex、Cursor、Copilot、Goose、OpenCode、Qwen Code など)。各エージェントのコマンドは、別にインストールしてください。動作を確かめたのは、Claude のアダプタと Gemini CLI です。

Claude と Gemini CLI のコマンドは、次の変数で変えます。

```scheme
(set! agent-shell-anthropic-claude-acp-command "claude-agent-acp")
(set! agent-shell-google-gemini-acp-command "gemini --acp")
```

## 端末で動くエージェントに送る

`claude` などを端末で動かして使うときは、次のコマンドでエディタの内容を送ります。

| コマンド | 送るもの |
| :--- | :--- |
| `M-x agent-terminal-send-dwim` | リージョン。コンパイルや grep の結果の行では、エラーの文と、指している行。どちらでもなければ今の行 |
| `M-x agent-terminal-send-file` | 今のファイルのパス |

送り先は、`M-x term` の端末が動いていればそこです。無ければ、画面の下のターミナルの選んでいるタブです。貼り付けとして送り、Enter は送りません。内容を確かめてから、端末で送信してください。端末版の画面には下のターミナルが無いので、`M-x term` でエージェントを起動します。

## MCP でエディタを操作させる

rs-editor を MCP (Model Context Protocol) のサーバーにすると、端末で動く `claude` などが、エディタにファイルを開かせたり、選んでいる範囲を読んだりできます。Unix のソケットを使うので、Windows では使えません。

1. エディタで `M-x mcp-server-start` を実行します。
2. エージェントに `rseditor --mcp` を登録します。Claude Code では次のとおりです。

   ```bash
   claude mcp add rseditor -- rseditor --mcp
   ```

使える道具は次の 3 つです。式の評価はできません。

| 道具 | 内容 |
| :--- | :--- |
| `open_file` | 絶対パスのファイルを開く。行も指定できる |
| `get_buffers` | バッファの一覧 (名前、ファイル、変更の有無) |
| `get_selection` | 今のバッファの選んでいる範囲 (文、ファイル、行) |

ソケットは、自分だけが開けます。起動のたびにトークンを作り、権限 0600 のファイルに置きます。トークンの合わない頼みは断ります。止めるには `M-x mcp-server-stop` を実行します。

## 認証

認証は、各エージェントのコマンドで済ませておきます。`Authentication methods:` と出たときは、そのエージェントでログインしてください。

Gemini CLI は、CLI のログインを使います。エディタから認証するときは、次のように方法を指定します。ブラウザでのログインを待つ間は、応答がありません。

```scheme
(set! agent-shell-google-authentication "oauth-personal") ; "gemini-api-key", "vertex-ai"
```

## 困ったとき

- エージェントの標準エラー出力は、バッファ `*acp-log*` に出ます。
- `M-x agent-shell` がコマンドを見つけられないときは、`claude-agent-acp` が `PATH` か `~/.local/bin` にあるかを確かめてください。

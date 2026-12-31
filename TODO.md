# TODO: Emacs 相当機能の実装手順

このファイルは、rseditor を Emacs ライクなエディタに近づけるための実装ステップをまとめたもの。
`.claude/CLAUDE.md` に記載の TODO (演算子追加、制御構文など Scheme インタプリタ側) とは別に、
**エディタ UI / キーバインド側**の作業をフェーズ分けして記載する。

## 現状整理

- 完了した項目は、各 Phase に `[x]` で残す。未実装の項目と実装計画は、末尾の「残りの未実装と実装計画」にまとめる。
- Phase 12 は、実装したコマンドの、Emacs 30 と違うところ。
- エディタは CodeMirror 6 (Phase 8)。Phase 1 から Phase 7 の、`<textarea>` と `prefixKeymap.ts`、`emacsKeymap.ts` などの記述は、当時のもの
  (今は `src/components/CodeEditor.tsx` と `src/lib/emacs.ts`)。
- Phase 14 は、Emacs の標準機能を `emacs -Q` のキーの割り当てと比べた一覧。

## Phase 1: 既存キーマップの統合と配線

- [x] `prefixKeymap.ts` と `emacsKeymap.ts` の `C-x` プレフィックス処理が重複しているため統合する。
      方針: `emacsKeymap.ts` を「単一キー・M- キーバインド」専用にし、`C-x` 系プレフィックスは
      `prefixKeymap.ts` に一本化する (`onFindFile` / `onSaveBuffer` に加えて、Phase 4 で追加する
      `C-x b` / `C-x k` / `C-x 2` などもここに集約)。
- [x] `CodeEditor.tsx` に `useEmacsKeymap` を接続し、`onKeyDown` で
      `prefixKeyDown(e) || bracketAutoCloseKeyDown(e) || emacsKeyDown(e)` の優先順位で処理する。
      (プレフィックスキー処理 → 括弧自動補完 → Emacs カーソル/編集コマンド、の順で `preventDefault` の競合を避ける)
- [x] `useBracketAutoClose` を `CodeEditor.tsx` に接続する。
- [x] `App.tsx` の `handleEditorChange` は `(value: string) => void` だが、`useEmacsKeymap` /
      `useBracketAutoClose` はカーソル位置も一緒に返す `(value, cursorPos) => void` を要求しているため、
      `CodeEditor` 側でカーソル位置を `setSelectionRange` してから `onChange` を呼ぶよう調整する
      (React の再レンダー後に `selectionStart` が飛ばないよう `useLayoutEffect` 等で反映)。
- [x] 上記3ファイルの単体テストを追加・拡充する (`bracketMatch.test.ts` / `schemeTokenizer.test.ts` に倣う)。

## Phase 2: シンタックスハイライト

(この Phase の `<textarea>` と `<pre>` の作りは、Phase 8 で CodeMirror 6 に置き換え、色分けは Phase 10 で Emacs と同じにした。)

- [x] `CodeEditor.tsx` を「透明な `<textarea>` を実入力に使い、背後に色付き `<pre>` を重ねる」構成に変更する
      (スクロール位置を `onScroll` で同期)。既存の `bracketAutoClose` / `emacsKeymap` はそのまま `<textarea>` に効かせる。
- [x] `schemeTokenizer.tokenize()` の結果を使い、トークン種別ごとに `<span>` でラップして色付けする
      (`keyword` / `string` / `comment` / `number` / `boolean` / `paren` / `symbol`)。
- [x] `bracketMatch.findMatchingBracket()` を使い、カーソルに隣接する括弧とその対応括弧をハイライトする
      (Emacs の `show-paren-mode` 相当)。
- [x] `bracketMatch.findUnmatchedClose()` を使い、閉じ括弧の対応が取れていない箇所をエラー表示する。
- [x] パフォーマンス確認: 大きめのバッファでも `tokenize()` が入力毎に重くならないか (必要なら debounce)。

## Phase 3: ミニバッファ / コマンド実行の拡張

- [x] `Minibuffer.tsx` の `MinibufferState` に `mode: 'isearch'` を追加し、`C-s` / `C-r` によるインクリメンタル検索を実装する。
      - マッチ箇所へのカーソル移動、`C-s` 連打で次のマッチへ、`C-g` でキャンセルして元の位置に戻る。
- [x] `M-x` (execute-extended-command) を実装する。
      - コマンド名を文字列で受け取り、内部の「コマンドレジストリ」 (`{name, run}` のマップ) から実行する。
      - 最初は `find-file` / `save-buffer` / `save-buffers-kill-terminal` 程度から始め、Phase 4/5 のバッファ/REPL 系コマンドを順次登録する。
- [x] `M-x` と `C-x b` の補完 (前方一致する候補の、共通する先頭の部分まで Tab で補完し、候補が複数なら一覧を出す)。
- [x] `keyboard-quit` (`C-g`) 実行時に `Quit` メッセージをミニバッファに表示する。

## Phase 4: 編集コマンドの強化

- [x] Undo / Redo: `C-/` (undo), `C-x C-/`または `M-_` 相当の redo。
      `<textarea>` のネイティブ undo に頼らず、独自の undo スタックを持たせるか検討する
      (kill-ring や mark と同様、バッファごとの状態として `App.tsx` か新規 hook で管理)。
- [x] Kill-ring の多段化: 現在 `emacsKeymap.ts` の `killRing` は単一の `useRef<string>`。
      Emacs の `M-y` (yank-pop) を実装するには配列化してリングにする必要がある。
- [x] `C-t` (transpose-chars) を追加する。
- [x] `M-<` / `M->` (buffer-start / buffer-end) を追加する。
- [x] `C-x h` (mark-whole-buffer) を追加する。
- [x] Scheme 向けの構造編集コマンド (あると差別化になる):
      - `C-M-f` / `C-M-b` (forward-sexp / backward-sexp) … `bracketMatch` のロジックを流用して S 式単位の移動を実装。
      - `C-M-k` (kill-sexp)

## Phase 5: バッファ / ウィンドウ管理

- [x] 複数バッファをサポートする。`App.tsx` の `code` / `filePath` / `modified` を単一バッファの状態として
      `{ id, name, filePath, content, modified }[]` の配列に置き換える。
- [x] `C-x b` (switch-to-buffer): ミニバッファでバッファ名を入力して切り替え。
- [x] `C-x k` (kill-buffer): 現在のバッファを閉じる (未保存なら確認を挟む)。
- [x] `C-x C-b` (list-buffers): バッファ一覧を表示するビュー。
- [x] ウィンドウ分割: `C-x 2` (上下に分ける) / `C-x 3` (左右に分ける) / `C-x o` (他ウィンドウへ移動) / `C-x 0` / `C-x 1`。同じバッファを出すウィンドウには、書き換えを写す。
      React 側は「ペインのレイアウトツリー」を持たせ、各ペインに独立した `CodeEditor` インスタンス (同一バッファ参照可) を描画する。

## Phase 6: REPL / Scheme 統合

- [x] `REPL.tsx` を `App.tsx` にマウントする (下ペイン、もしくは `C-x C-e` 実行結果をミニバッファ/エコーエリアに出す方式でも可)。
- [x] `C-x C-e` (eval-last-sexp): カーソル直前の S 式を `bracketMatch` で特定し、`eval_scheme` コマンド (`src-tauri/src/main.rs`)
      に渡して評価、結果をミニバッファに表示する。
- [x] `M-:` (eval-expression): ミニバッファに Scheme 式を直接入力して評価するモードを追加 (Phase 3 の `M-x` 基盤を流用)。
- [x] REPL 履歴とエディタの kill-ring / undo 履歴が競合しないよう、フォーカス管理 (テキストエリア vs REPL 入力欄) を整理する。

## Phase 7: モードライン / 仕上げ

- [x] `ModeLine.tsx` に現在の mark 状態 (リージョン選択中かどうか)、isearch 状態などを表示する。
- [x] `C-h k` (describe-key) でキーの説明をミニバッファに出し、`C-h b` (describe-bindings) でキーの割り当ての一覧を `*Help*` バッファに出す。
- [x] キーバインドの一覧をドキュメント化し `README.md` に追記する。
- [x] 各フェーズの hook ごとに Vitest でのテストを追加し、`npm run check` を通すこと。

## Phase 8: CodeMirror 6 への置き換えと、足りない Emacs のキー

- [x] エディタを `<textarea>` から CodeMirror 6 に置き換える (`CodeEditor.tsx`)。バッファごとにエディタの状態 (カーソル、元に戻す履歴) を持つ。
- [x] Emacs のコマンドを `src/lib/emacs.ts` にまとめる (マーク、直前のコマンド、kill-ring)。`C-x` 系のキーは、CodeMirror のキーの並びで割り当て、`prefixKeymap.ts` をなくす。
- [x] `C-v` / `M-v`、`C-l`、`M-g g`、`M-d` / `M-DEL`、`M-u` / `M-l` / `M-c`、`C-o`、`C-x C-x`、`C-x C-c` を足す。
- [x] 続けたキルを 1 つにつなげる。`C-SPC` の後の移動で、範囲を広げる (transient-mark-mode)。
- [x] 置換 (`M-%`、`C-M-%`、`replace-string`、`replace-regexp`) と正規表現の検索 (`C-M-s`、`C-M-r`)。
- [x] 前置引数 (`C-u`、`M-0` から `M-9`) とキーボードマクロ (`C-x (`、`C-x )`、`C-x e`)。

## Phase 9: Lisp でのカスタマイズ

- [x] Scheme の処理系に、言語の核を足す: `define`、`lambda`、`let` (名前付きも), `let*`、`letrec`、`if` / `cond` / `case`、`and` / `or` / `when` / `unless`、比較、文字列とリストの操作。
      定義は、アプリが持ち続ける処理系 (`Evaluator`) の環境に覚える。末尾の呼び出しは深さを使わない。
- [x] Lisp からエディタを操作する関数を用意する: `point`、`point-min`、`point-max`、`goto-char`、`insert`、`delete-region`、`buffer-string`、`buffer-substring`、`buffer-name`、`message`。
      評価は Rust で行い、エディタの操作は、画面に頼んで返事を待つ (`scheme/src/host.rs` と `src/lib/lisp.ts`)。
- [x] Lisp から、既にあるコマンドを名前で呼べるようにする (`call-interactively`、`command-execute`)。
- [x] Lisp で定義した関数を、コマンドとして登録する (`define-command`。`M-x` から呼べる)。
- [x] キーの割り当てを Lisp から変える (`global-set-key`)。
- [x] 起動のときに、初期設定ファイル (`~/.rseditor`。無ければ `~/.config/rseditor/init.scm`) を読んで評価する。誤りがあっても起動は続け、ミニバッファに知らせる。

## Phase 10: ファイルの名前の補完と、シンタックスハイライト

- [x] `C-x C-f` と保存先 (`C-x C-s` のファイルのないバッファ) で、Tab でファイルの名前を補完する。
      最後の `/` の後ろを、そのディレクトリの中の名前 (Rust の `list_directory`) で補完し、ディレクトリには `/` を付ける。
- [x] シンタックスハイライト (Emacs の font-lock)。Emacs 30 の scheme-mode と emacs-lisp-mode と同じ所に、Emacs の既定の色を付ける
      (今は核の `core/src/highlight/lisp.rs`。以前は `src/lib/lispMode.ts`)。コメント、文字列、`(` の直後の特別な形、定義する名前、`:key` など。Emacs Lisp では、      文字列の中の正規表現のグループと要らない `\`、閉じた括弧の後ろに続く引数の警告も。`emacs -Q --batch` で付けた色と、1 文字ずつ比べて確かめた。
- [x] メジャーモード (核の `lisp/files.scm` の `auto-mode-alist` と `core/src/mode.rs`): Emacs の `auto-mode-alist` と同じく、`*scratch*` は Lisp Interaction, `.scm` などは Scheme,
      `.el` と `.emacs` などは ELisp/l か ELisp/d, `.dir-locals.el` などは Lisp-Data (この 4 つは色を付ける)、ほかは Fundamental。
      モードラインに名前を出す。

## Phase 11: 字下げと、括弧の強調

- [x] 字下げ (`src/lib/lispIndent.ts`): Emacs 30 の `calculate-lisp-indent` と `lisp-indent-function` (`scheme-indent-function`) と同じ。
      フォームごとの指定は、Emacs の `lisp-indent-function` と `scheme-indent-function` の値から作る (`src/lib/lispIndentSpecs.ts`)。
      `RET` (electric-indent-mode), `C-j`、`TAB` (Fundamental モードでは indent-relative), `C-M-q`、`C-M-\`。
      `emacs -Q --batch` の `indent-region` と、1 バイトずつ比べて確かめた。
- [x] タブを使うかと、タブの幅 (Emacs の既定は、タブを使い、幅は 8)。ファイルの 1 行目の `-*- ... -*-` の
      `mode`、`lexical-binding`、`indent-tabs-mode`、`tab-width` を読む。
- [x] 括弧の強調 (`src/lib/showParen.ts`. Emacs の show-paren-mode): カーソルの前の閉じる括弧か、後ろの開く括弧と、対に色を付ける。
      対が無いか、種類が違えば合わない色にする。

## Phase 12: Emacs と違うところ

実装したコマンドのうち、Emacs 30 と動きが違うところ。

- [x] `M-q` (fill-paragraph): Lisp の文字列 (docstring) の中を詰める。
- [x] `M-q` (fill-paragraph): リージョンがあれば、リージョンの全ての段落を詰める (Emacs の `fill-region`)。
- [x] 前置引数を、繰り返しでなく、引数として渡す。
  - [x] `M-SPC` (just-one-space): `C-u 3 M-SPC` で空白を 3 つ残す。負の数なら改行も消す。
  - [x] `M-\` (delete-horizontal-space): 前置引数があれば、カーソルの前の空白だけを消す。
  - [x] `M-^` (delete-indentation): 前置引数があれば次の行とつなげる。リージョンがあればリージョンの行をつなげる。
- [x] `C-x C-u` (upcase-region) と `C-x C-l` (downcase-region): Emacs と同じく、既定で使えない (disabled) コマンドで、初めて押すと使うかを確かめる (`n` `y` `SPC` `!`)。確かめる画面は、`*Disabled Command*` のバッファでなく、エコー領域の問い。`y` で永続的に有効にする (初期設定ファイルへの書き込み) はしない。
- [x] `C-q` (quoted-insert): `C-q` の後の、`C-x`、`C-h`、`M-g` などの前置きのキーを、制御文字としてそのまま入れる。
- [x] `C-q RET` と `C-q C-m`: Emacs と同じく `^M` (CR) を入れる。
- [x] `C-q` の後の `M-a` などの、Meta を付けたキー: Emacs と同じく、8 ビット目を立てた文字を入れる。
- [x] `C-u M-=` (count-words-region): 前置引数があればバッファ全体を数える (絞り込み中は "Narrowed part of buffer")。文の数は、Emacs の `count-sentences` と同じ。
- [x] `M-f`、`M-b` などの単語: Emacs と同じく、書記体系で単語を切る (日本語は、漢字と送りがなを 1 つの単語にする、など。`tests/batch/cases/56-word-motion`)。
- [x] kill-ring, 消した矩形 (`C-x r k`)、レジスタ: Emacs と同じく、全てのウィンドウで共通。
- [x] `C-x r y` (yank-rectangle) と `C-x r i` (insert-register): Emacs は、入れた範囲の端にマークを置く (リージョンは選ばない)。
- [x] 矩形とレジスタの前置引数: `C-u C-x r k` (短い行も空白で埋める), `C-u C-x r s` と `C-u C-x r r` (リージョンを消す),
      `C-u C-x r i` (カーソルを入れた文字の後ろに置く) (`tests/batch/cases/111`)。
- [x] `C-x r t` (string-rectangle): Emacs と同じく、入力しているあいだ、置き換えた結果を見せる (`rectangle-preview`)。本文は書き換えない。
- [x] ブックマーク: Emacs と同じく、Lisp の形で `~/.rseditor.d/bookmarks` に保存し、位置は 1 から数える。`bookmark-save-flag` の意味 (`#f` は保存しない、`#t` は終了時、数値 N は N 回変えるたびと終了時) も同じ。
      既定は、Emacs の `t` と違い、`1` (変えるたびに保存) にする (異常終了で失わないため)。
- [x] `C-x r b` (bookmark-jump): ファイルが無いとき、Emacs と同じく、新しい場所を聞く (`n` は `tests/batch/cases/113`。`y` は、Emacs のバッチが入力を待って止まるので、比べていない)。
- [x] `C-M-a` (beginning-of-defun) と `C-M-e` (end-of-defun): Emacs は、動く前の位置にマークを置く (リージョンは選ばない)。
- [x] `C-x C-n` (set-goal-column): Emacs と同じく、既定で使えない (disabled) コマンド。
- [x] `C-n`、`C-p` (`C-x C-n` で桁を決めていないとき): Emacs と同じく、表示の桁 (タブと全角の文字の幅) を保つ (`tests/batch/cases/55-line-column`)。
- [x] Scheme の `#;` でコメントにした式と、`#/.../` (正規表現) を、式の移動 (`C-M-f` など) でもコメントと文字列として読む (`core/src/syntax.rs`。`tests/batch/cases/142-scheme-regexp`)。
- [x] `M-@`、`C-M-SPC`、`C-M-h` の負の前置引数 (前へ選ぶ)。
- [x] `M-SPC`: Linux のデスクトップ (GNOME など) は、Alt+Space をウィンドウのメニューに使うことがある。Emacs と同じく、`ESC` の次のキーは Meta を付けたキーになるので、`ESC SPC` でも動く。
- [x] `C-x i` (insert-file): Emacs は、入れた文字の終わりにマークを置く (リージョンは選ばない)。
- [x] `C-x s` (save-some-buffers): `C-r` (バッファを見る)、`C-f` (見て終える)、`d` (違いを見る)、`C-h`、`C-M-v` を受け、バッファの名前とファイルの名前が違えば両方を出す。
      Emacs と違い、`C-r` と `d` で見せたバッファでは、`view-mode` に入らない (Emacs の `enable-recursive-minibuffers` が `nil` のときと同じ)。`d` の出力は、`diff-mode` で見せる。
- [x] 自動保存: Emacs と同じく、300 回キーを押すごと (`auto-save-interval`) と、入力が 30 秒止まったとき (`auto-save-timeout`) に保存する。
- [x] ターミナルのアプリも、入力が 30 秒止まったときに自動保存する (`Screen::wait_key`)。
      自動保存ファイルは、Emacs の既定と同じく、ファイルを保存したときに消す。バッファを消すときと、エディタを終えるときは残す。
- [x] バックアップ: 前の版のファイルを、そのまま `名前~` にする (Emacs の `backup-by-copying` が `nil` のときと同じ結果)。シンボリックリンクは、指す先のファイルの隣に作る。
      Emacs は名前を変えるが、ハードリンクを作ってから、原子的な書き込みで置き換える (ファイルが無くなる瞬間を作らない)。リンクを作れなければ、写す。
- [x] `recover-this-file`: 2 つのファイルの一覧を `*Directory*` に見せて、`yes`、`no`、`diff` (違いを見る)、`help` を聞く。
- [x] `C-x d` (dired): dired の中のキー (`RET`、`^`、`g`、`m`、`d` など) と、読み込み専用 (`tests/batch/cases/74-dired-marks`、`75-dired-visit`)。
- [x] dired の残りの実装計画 (Emacs と違うところは、Emacs と同じにするか、未実装として残す。上から順に着手する):
  Emacs と違うところは、Emacs と同じにするか、未実装としてここに残す。上から順に着手する。
  1. [x] wdired: ファイル名の外を読み込み専用にする (Emacs は `Text is read-only`)。`tests/batch/cases/89` で Emacs と比べた。
     - core: バッファに、読み込み専用の範囲 (粘り `front-sticky` と `rear-nonsticky`、行の最初の変更の後から効く遅延つき) を持たせた。
     - Lisp: `put-text-property`、`remove-text-properties`、`get-text-property` (`read-only` だけ)、`put-read-only-text`、`set-inhibit-read-only`。
     - `kill-region` は、Emacs と同じく、文字を kill-ring に写してから `Text is read-only: #<buffer 名前>` を知らせる。
  2. [x] view-mode: `s`、`r`、`m`、`'`、`h`、`=`、`.`、`@`、`x`、`%`、数字、`d`、`u`、`o`、`c`、`C`、`E` を足し、`g` と `%` を Emacs と同じにした (`tests/batch/cases/90`)。
     - 未実装: `RET`、`y`、`d`、`u` は、窓ではなく点を動かす (窓だけを動かす `scroll-up-line` が無い)。`z`、`w`、`F`、`Q` も無い。
  3. [x] `I`、`N`: `I` は `info` の出力を `*info*` に出し、`n`、`p`、`u` で節をたどる。`N` は `man` を同期で動かして `*Man 名前*` に出す (Emacs と違う点)。
  4. [x] `A`: `*xref*` を、Emacs と同じ形 (ファイルごとの見出しと `行:本文`) にした (`tests/batch/cases/91`)。
  5. [x] `$`、`M-$`: Emacs は文字を消さず、`invisible` の属性を付ける。rs も同じ (`tests/batch/cases/128`)。
     端末は、見えない範囲 (core の `Buffer` が持つ) を描かず、隠した所に `...` を出す。`next-line` は、隠れた改行でつながった行を 1 行として動く (`tests/batch/cases/127`)。
     未実装: 隠した所のカーソルの置き場所の細かい点 (Emacs は画面で確かめる)。長い見出しの行 (80 桁より長い) からの `n` の終わりの位置は、Emacs と違うことがある。
  6. [x] `C-x 5 d`: 新しいフレームで開く。
  7. [x] 開始行の空き容量 (`available`): Emacs と同じく、本文を書き換えずに 1 行目に出す (`dired-free-space`)。
  8. [x] `B`: バイトコンパイラが無いので、構文を調べるだけ (Emacs と違う点)。
  9. [x] `M-s a C-s`: Emacs を端末で動かして、ファイルの切り替えの順と `wrapped` の出し方を確かめ、同じにした (`tui/tests/test_multi_isearch.rs`)。
     一致が無くなると `[repeat for next buffer]`、次の `C-s` で一致のあるファイルへ移り、最後のファイルの後は `[end of multi]` を出してから先頭に戻る。`DEL` は前のファイルに戻る。
  10. [x] `V` (run-mail)、`C-t` (image-dired): メールと画像の機能が無いので対象外 (Phase 14)。
- [x] dired: 1 行目に空きの量 (`available`) を出す。
- [x] dired の `v` (dired-view-file): `lisp/view.scm` の view-mode で開く (`SPC`、`DEL`、`q`、`e`)。`RET` と `y` は、Emacs は窓を 1 行送るが、ここは点を 1 行動かす。
- [x] dired の `s` (並べ替え)、`M`、`G`、`O`、`T` (属性を変える)、`S`、`H`、`Y` (リンク)、`!`、`X`、`&` (シェルのコマンド)、`=` (diff)、`y` (ファイルの種類)、`* N`、`* c`、`% g` (`lisp/dired-aux.scm`。`tests/batch/cases/77-dired-aux`、`tui/tests/test_dired_aux.rs`)。違い: `&` は終わるまで待つ。`!` の末尾の `;` と `&` は、特別に扱わない。
- [x] dired の残り: サブディレクトリ (`i`、`$`、`M-$`、`C-M-n` など)、詳細を隠す (`(`)、`Z`、`c` (圧縮)、`A`、`Q` (中身の検索と置換)、`B`、`L`、`I`、`N`、`P`、`E`、`W`、`a`、`.`、`% C` など (正規表現で名前を変える)、`C-/` (dired-undo)、wdired (`C-x C-q`)。`tests/batch/cases/78` から `82` で Emacs と比べた。
- [x] dired の `B` (dired-do-byte-compile): バイトコンパイラは無いので、Scheme のファイルを読んで構文のエラーを知らせるだけ (意図した違い)。
- [x] dired の `I`、`N`: `info`、`man` の出力を、読み込み専用のバッファに出す。Info は `n`、`p`、`u` で節をたどる。Man のモードは無い (意図した違い)。
- [x] dired の `: d` / `: e` / `: s` / `: v` (epa。`gpg` を動かす)、`M-s a C-s`、`M-s f C-s`、`C-x 5 d`、`h`。
- [x] dired の `V` (run-mail)、`C-t` (image-dired): メールと画像のサムネイルは無い (対象外)。
- [x] dired の `i` の前置引数 (サブディレクトリごとの `ls` のスイッチ。`tests/batch/cases/86`)。
- [x] wdired の権限の編集 (`wdired-allow-to-change-permissions`。`tests/batch/cases/85`)。
- [x] wdired: ファイル名の外を読み込み専用にすること (Emacs は `Text is read-only`。`tests/batch/cases/89`)。
- [x] dired の `$`、`M-$`: 画面版と端末版で隠れる (バッチでは見た目が変わらない)。
- [x] dired の `l` (dired-do-redisplay): 印を付けた行 (無ければ今の行) だけを読み直す (`tests/batch/cases/88`)。
- [x] `default-directory`: バッファごとの値。dired と、ファイルを訪れたバッファはそのディレクトリ、ほかのバッファは、作ったときのバッファの値を受け継ぐ。`(set! default-directory DIR)` と `M-x cd` で変えられる (`tests/batch/cases/101`、`143`)。Emacs と違い、`let` で一時的に変えることは無い。
- [x] `window-list`、`next-window`: Emacs と同じく、選んだウィンドウ (か引数 WINDOW) から巡る順に並べる (`tests/batch/cases/94`)。画面の順は `window-screen-list`。
- [x] `quit-window`: ウィンドウに前に出していたバッファに戻す (`tests/batch/cases/102`)。`display-buffer` が分けて作ったウィンドウは、消す。Emacs と同じく、隠したバッファは `buffer-list` の最後に回す (`tests/batch/cases/145`)。Emacs と違い、`quit-restore` で元のウィンドウの設定に戻すことは無い。
- [x] isearch の `M-p`、`M-n`: Emacs (`search-ring-update` が `nil`) と同じく、履歴の文字を、ミニバッファで直させる (`tests/batch/cases/59-isearch-edit`)。
- [x] ミニバッファの `M-n`: Emacs は、履歴の先で、既定の値 (`C-x C-f` なら今のファイルの名前など) を出す。
- [x] `M-x grep` (意図した違い): Emacs は、grep のコマンドの行 (`grep --color=auto -nH --null -e`) を聞き、外の grep を動かす。今は、正規表現とディレクトリを聞き、      エディタが、ディレクトリの下を深くまで探す (`rgrep` に近い)。正規表現は Rust の regex の書き方。大文字が無ければ、大文字と小文字を区別しない
      (Emacs の `rgrep` の `case-fold-search` と同じ)。`.` で始まるディレクトリ、`node_modules`、`target` と、文字のファイルでないものは、探さない。
      何も打たずに `RET` を押すと、リージョンかカーソルの所の言葉を、文字どおりに探す (`rgrep`、`lgrep`、`zrgrep`、`find-grep` も)。

### 意図して残した Emacs との違い

- `M-x grep`: 外の `grep` を動かさず、エディタが正規表現 (Rust の regex の書き方) でディレクトリの下を探す。
- dired の `B` (dired-do-byte-compile): バイトコンパイラが無いので、Scheme のファイルの構文を調べるだけ。
- dired の `V` (run-mail)、`C-t` (image-dired): メールと画像のサムネイルの機能が無いので、使えない。
- dired の `N` (dired-do-man): `man` を同期で動かして `*Man 名前*` に出す。Man のモードは無い。
- dired の `I` (dired-do-info): マニュアルの全ての節を 1 つのバッファに出し、`n`、`p`、`u` は節の見出しへ動く。
- `define-syntax`: 衛生的なのはテンプレートが束縛する名前だけで、内側で定義したマクロも全体で使える。
- `ibuffer` の Emacs と違う点:
  - モードの派生関係は `lisp/subr.scm` の `derived-mode-parents` の表で持つ (`define-derived-mode` で作ったモードは、表に加わる)。Emacs と違い、`define-derived-mode` はモードのキーマップ (`名前-map`) と構文表を作らず、親のフックは子の本体より前に動く。
  - `emacs-lock-mode` はロックと解除だけで、`exit` `kill` の片方だけのロックと、`emacs-lock-unlockable-modes` による自動の解除は無い。ロックはバッファの名前で覚える。
  - `W` の終わりのメッセージは、実際の件数を出す (Emacs は 1 件を処理しても `evaluated in 0 buffers`)。
  - `=` の `*Ibuffer Diff*` は、バッファの中身を一時ファイルを使わずに `diff` の標準入力へ渡すので、先頭のコマンドの行の表示も違う。
  - `!` `F` で作った一時ファイルは、コマンドの後に消す (Emacs は残す)。
  - `RET` で、一意に決まる前方一致を補完しない (`j` などのミニバッファの入力)。

## Phase 13: 初期設定ファイルと howm

- [x] 初期設定ファイルを `~/.rseditor` にする (無ければ、前の `~/.config/rseditor/init.scm`)。
- [x] 色とフォントを、初期設定ファイルで変える: `set-background-color`、`set-foreground-color`、`set-frame-font`、`set-face-attribute` (`default` の `:family`、`:height`、`:foreground`、`:background`)。
      背景が暗いと、色分けを Emacs の暗い背景の face の色にする (`src/lib/theme.ts`、`src/index.css`)。
- [x] Lisp の手続きを足す: `load`、ファイル (`read-file-string`、`write-file-string`、`directory-files-recursively` など)、時刻 (`format-time-string`、`date-to-time`),
      正規表現 (`regexp-match`、`grep`)、文字列 (`string-search`、`split-string` など), `sort`、`cadr` など、`random`。
      エディタの操作: `find-file`、`switch-to-buffer`、`buffer-file-name`、`set-buffer-modified-p`、`read-string`、`local-set-key`。
- [x] howm を Scheme で書き直す (`lisp/howm.scm`)。`M-x howm` でメニュー、メモを作る、一覧、検索、今日と昨日、予定と todo, リンク (`>>>`、`<<<`)。
- [x] howm の、まだ移していない機能: 下線 (action-lock の色付け)、一覧の窓 (中身の表示), `[複製]`、`[速記]`、ローマ字検索 (migemo), `[前後]`、`[履歴]`、`[酔歩]`、      キーワードの補完、日付の入力 (`[日↓]`、`[時↓]`)、タイトルとファイル名のコピー、`[全消]`、メニューの `%eval%`、`%call%`、別のメニュー (`%○○%`),
      保存したときのメニューの更新 (`after-save-hook`), `C-x C-f` で開いたメモの howm-mode (`find-file-hook`)。
      フック (`add-hook`、`remove-hook`、`run-hooks`、`run-hook-with-args`) を足し、エディタが、ファイルを開いたバッファを初めて出したときと、保存したときに実行する。
- [x] `read-string` の補完と、既定の値 (Emacs の `completing-read`)。`read-string` と `completing-read` は、Emacs と同じ引数
      (`completing-read` の PREDICATE, REQUIRE-MATCH (候補に無ければ `[No match]` で聞き直す), INITIAL-INPUT, DEF。候補は文字列、記号、alist)。
- [x] Lisp の文字列の位置は文字の数、画面の位置は UTF-16 の数で数える (絵文字など、BMP の外の文字があると、ずれる)。
      `performEditorRequest` (`src/lib/lisp.ts`) で、文字の数と UTF-16 の位置を変える (`charCount`、`utf16Offset`)。

## Phase 14: Emacs の標準機能で、まだ無いもの

`emacs -Q` (Emacs 30.2) の既定のキーの割り当て (`global-map`) と比べて、rs-editor に無いもの (2026-10-25 に洗い出した)。
マウス、メニュー、ファンクションキー、入力メソッド、文字コード、フレーム、タブは除いた。
キーの無いコマンドと、isearch, ミニバッファ、query-replace の中のキーも加えた。

### 移動

- [x] `C-M-n` / `C-M-p` (forward-list / backward-list): リストの単位の移動。
- [x] `C-x [` / `C-x ]` (backward-page / forward-page), `C-x C-p` (mark-page), `C-x l` (count-lines-page): ページ (`^L`) の単位。
- [x] `M-r` (move-to-window-line-top-bottom): カーソルを、画面の中、上、下の行へ。
- [x] `M-g c` (goto-char), `M-g TAB` (move-to-column): 位置、桁へ (`tests/batch/cases/60-key-commands`)。
- [x] `M-g n` / `M-g p` / `` C-x ` `` (next-error / previous-error): `M-x grep` の結果の次・前へ (Phase 15)。
- [x] `next-error` で、`occur` と `multi-occur` の結果も使う (Emacs の `occur-next-error` と同じく、一致の始めと終わりを越えて動く)。
- [x] `*grep*` の中の、今の行の印 (`=>`) と強調。画面のアプリは行の先頭の三角と背景の色、ターミナルは行の先頭の `=>` (`overlay-arrow-position`、`set-overlay-arrow`)。`compile` の結果にも出す。
- [x] `M-g i` (imenu): 定義の一覧から選んで移る (Scheme、Emacs Lisp、C、C++、Rust、TypeScript、Org の行を正規表現で読む。構文木は使わない。メニューバー、`imenu-add-to-menubar`、`C-u` は無い)。
- [x] `C-x <` / `C-x >` (scroll-left / scroll-right): ウィンドウを横にずらす (`window-hscroll`、`set-window-hscroll`。`tests/batch/cases/112`)。
      `scroll-left` は、Emacs と同じく、使えない (disabled) コマンド。長い行を切る設定 (`truncate-lines`) のときだけ、画面が変わる。
      カーソルが端から 5 桁より内に入ると、真ん中に置く (`auto-hscroll-mode`、`hscroll-step` が 0 のとき。バッチでは確かめられない)。GUI (Tauri) は、行を切る設定が無いので、ずらさない。
- [x] `C-M-l` (reposition-window): 定義と、その前のコメントが見える位置にする。画面の折り返しは数えず、本文の行で数える。コメントの前の改ページ文字 (`^L`) は飛ばさない。
- [x] 使えない (disabled) コマンド `narrow-to-region` (`C-x n n`) と `narrow-to-page` (`C-x n p`) も、初めて押すと確かめる。
- [x] `M-x erase-buffer` も、Emacs と同じく、使えない (disabled) コマンドとして確かめる。
- [x] `C-x C-@` (pop-global-mark)。
- [x] `C-u C-SPC` (前のマークへ戻る。 mark-ring): マークの履歴 (`tests/batch/cases/61-repeat`)。

### 削除・編集

- [x] `C-M-w` (append-next-kill): 次のキルを、kill-ring の先頭につなげる。
- [x] `C-S-DEL` (kill-whole-line) にキーを割り当てる。画面のアプリは、名前のあるキーと Ctrl と一緒の英字に、Emacs と同じく Shift (`S-`) を付けて送り、割り当ての無い Shift 付きのキーは、Shift を外して引く (shift-translation)。ターミナルは、Shift を区別できないことが多い。
- [x] `C-M-t` (transpose-sexps)。
- [x] `M-(` (insert-parentheses), `M-)` (move-past-close-and-reindent)。
- [x] `C-M-o` (split-line), `C-M-j` (default-indent-new-line), `M-i` (tab-to-tab-stop)。
- [x] `C-x TAB` (indent-rigidly): リージョンを、桁の数だけ字下げする。
- [x] `C-x C-;` (comment-line), `C-x ;` (comment-set-column)。
- [x] `C-x 8 RET` (insert-char): 文字を番号 (16 進、`#x`、`#o`、`#10r` など) で入れる。
- [x] `C-x 8 RET` は、Unicode の名前 (大文字と小文字は問わない) でも入れられる (`char-from-name`。`tests/batch/cases/97`)。名前は補完できる (漢字とハングルの音節の名前は、候補に出ない)。`C-x 8` の表 (`é`、`ö`、`«` など 240 個) は、`tests/batch/cases/114` で全部を比べた。割り当ての無いキーは、Emacs と同じく警告音 (ベル) も鳴らす (`tests/batch/cases/115`)。
- [x] `read-number`: 既定の値が無いとき、空の入力は聞き直す (Emacs と同じ。`tests/batch/cases/96`)。
- [x] `C-x =` (what-cursor-position): カーソルの文字と位置を出す。
- [x] `C-x z` (repeat), `C-x ESC ESC` (repeat-complex-command): 前のコマンドの繰り返し。続けて `z` を押すと、また繰り返す。
- [x] `C-x z`: ミニバッファで引数を読んだコマンドを、同じ答えで繰り返す (`read-string`、`completing-read`、`read-file-name` の答えを覚える)。Emacs のバッチは `last-repeatable-command` を決めないので、比べられない。`command-history` は、Emacs の式 (`(replace-string "a" "X" nil ...)`) でなく、`M-x` のコマンドの名前だけを残す。
- [x] `C--` / `M--` (negative-argument): 負の前置引数。
- [x] `C-?` (undo-redo)。
- [x] リージョンの中だけの undo (リージョンがあるときの `C-/` と、`C-u C-/`。`tests/batch/cases/137`)。
- [x] `M-~` (not-modified): バッファを、変更なしにする。
- [x] `C-x f` (set-fill-column) にキーを割り当てる (前置引数が無ければ、Emacs 30 と同じく、桁を聞く)。
- [x] `M-SPC` (cycle-spacing): Emacs 30 の既定は、続けて押すと、空白を 1 つ、無し、元に戻す。今は `just-one-space`。
- [x] `M-'` (abbrev-prefix-mark), `C-x a ...` (add-global-abbrev など), `C-x '` (expand-abbrev): 略語 (abbrev)。
- [x] `C-M-i` (complete-symbol), `C-M-/` (dabbrev-completion): 補完の候補の一覧。
- [x] キーの無いコマンド: `untabify`、`tabify` (`tests/batch/cases/62-tabify`。タブの幅は 8)。
- [x] `align-regexp` (規則を引数で渡す形と、対話の形。`tests/batch/cases/107`。タブ位置に揃え、`align-to-tab-stop` と同じ。`align-regexp` の対話の入力は、Emacs のバッチで比べていない)。
- [x] キーの無いコマンド: `align` (C の宣言と代入をそろえる。Emacs の規則の表 `align-rules-list` と、ほかの言語の規則は無い)、`whitespace-mode` (`whitespace-style` は無く、空白、タブ、改行の印と行末の空白の強調は固定)、(`center-line`、`center-region`、`center-paragraph` は完了。`tests/batch/cases/95`) (ほかの `sort-lines` などは完了)。

### リージョン・矩形・レジスタ・ブックマーク

- [x] `M-h` (mark-paragraph)。
- [x] `C-x SPC` (rectangle-mark-mode): 矩形を選ぶ。`C-w` と `M-w` が矩形を切る・写す。
- [x] rectangle-mark-mode: 矩形の強調 (画面 (Tauri) は、行ごとの範囲に背景を付ける。ターミナルは、通常の領域も強調しないので、出さない)。
- [x] rectangle-mark-mode: `C-y` (矩形の左上に、消した矩形を貼る)、`C-o` (open-rectangle)、`C-t` (string-rectangle)、`C-x C-x` (同じ行の反対の角へ動く)。
- [x] `C-x r c` (clear-rectangle), `C-x r d` (delete-rectangle), `C-x r o` (open-rectangle),
      `C-x r M-w` (copy-rectangle-as-kill), `C-x r N` (rectangle-number-lines)。
- [x] `C-x r SPC` / `C-x r j` (point-to-register / jump-to-register): 位置のレジスタ。
- [x] `C-x C-k x` (kmacro-to-register)。`jump-to-register` で動かす。
- [x] `bookmark-delete`、`bookmark-rename`。
- [x] `C-x n g` (goto-line-relative): キーを割り当てる。

### 検索・置換

- [x] isearch の大文字と小文字: 探す文字が小文字だけなら、大文字と小文字を区別しない (`case-fold-search`、`search-upper-case`)。`M-c` で区別を切り替える。
- [x] isearch の中の `M-c` (大文字と小文字), `M-r` (正規表現との切り替え)。
- [x] isearch の中の `M-e` (文字をミニバッファで直す。ミニバッファの `M-p` は検索の履歴)。
- [x] isearch の中の `M-%`、`C-M-%` (置換へ。`tests/batch/cases/99`)。`C-q` は済。
- [x] isearch の中の `M-s o` (occur へ)、`C-y`、`C-M-w`、`C-M-y`、`C-M-d`、`M-s c`、`DEL` で 1 つ前の状態に戻る、本文の端で折り返す (`tests/batch/cases/100`)。
- [x] isearch の中の `M-s w`、`M-s _` (単語と記号の切り替え。`tests/batch/cases/103`)。`M-s i` は受け付けるだけで、何も変えない。
- [x] isearch の、空白が `search-whitespace-regexp` (`[ \t]+`) に合うことと、`M-s SPC` の切り替え (`tests/batch/cases/109`)。`C-q SPC` も、Emacs のバッチでは、空白だけを打つのと同じ動き (`tests/batch/cases/117`)。
- [x] isearch の中の `C-M-z` (文字までを足す)、`M-y` (キルリングの古いものに替える) (`tests/batch/cases/120`)。
- [x] isearch の、合わないときの `C-g`。最後に合った所へ戻る (Emacs のバッチでは比べられないので、`core/tests/test_isearch.rs` で確かめる)。
- [x] isearch の、合った所の全てを強調する (`isearch-lazy-highlight`) と、合った数を出す (`isearch-lazy-count`。既定は出さない)。今の一致は、Emacs と同じく `isearch` の色にする (画面のアプリ)。Emacs と違い、dired のファイル名だけの検索では、ファイル名の外も強調する。
- [x] `M-s w` (isearch-forward-word), `M-s _` (isearch-forward-symbol), `M-s .` (isearch-forward-symbol-at-point), `M-s M-.` (isearch-forward-thing-at-point)。
- [x] `multi-occur`、`multi-occur-in-matching-buffers` (`lisp/replace.scm`)。Emacs と同じく、後のバッファを先に出し、一致が無ければ `*Occur*` を消す。
- [x] `grep` (Phase 15. 外のコマンドを使わず、エディタが探す)。
- [x] `rgrep` と `lgrep` (探すファイルの名前の形 (`*.ts` など) を聞く)。
- [x] `zrgrep` (`.gz` を展開して探す。`.bz2` / `.xz` は未対応)、`find-grep` (`find` は動かさず、下のすべてのファイルから探す)。
- [x] grep: 探しながら出す (50 ファイルごとに `*grep*` に足して描き直す)、`C-g` で止める (`quit-requested-p` と `redisplay`)、`C-c C-k` (kill-compilation)。外のプロセスで探すのではないので、本当の非同期ではない (止めるのは次の描き直しのとき)。
- [x] `M-s h r` / `M-s h l` / `M-s h p` / `M-s h .` / `M-s h u` (highlight-regexp など): 強調。
- [x] query-replace の中の `^` (前へ戻る), `,` (置き換えて止まる), `e` / `E` (置き換える文字を直す), `C-r` / `C-w` (再帰編集),
      `u` / `U` (置き換えを戻す), `?` (説明), `C-l`、`C-v` / `M-v`。ほかのキーは、置き換えを終えて普通のキーとして動かす。
      大文字と小文字を合わせる置換 (`case-replace`)。
- [x] 置き換える文字の `\,(...)` (Lisp の式) と `\#` (置き換えた数) (`query-replace-compile-replacement`)。式は Scheme で書く。
      式の中の `\&`、`\N`、`\#&`、`\#N`、`\#` も使える。
- [x] `C-M-%` などで、リージョンがあれば、リージョンの中だけを置き換える。

### ファイル

- [x] `C-x C-r` (find-file-read-only), `C-x C-q` (read-only-mode)。
- [x] `C-x C-d` (list-directory), `C-x C-j` (dired-jump), `C-x 4 d` (dired-other-window)。
- [x] dired の中のキー (docs/keybindings.md の Dired の表。 `RET`、`^`、`g`、`m`、`u`、`d`、`x`、`C`、`R`、`D`、`+`、`t`、`* /`、`% m`、`k`、`w`、`o`、`C-o`、`j`、`<`、`>`、`M-}` など。前置引数も)。
- [x] `auto-revert-mode`, `global-auto-revert-mode` (`lisp/autorevert.scm`。入力を待つ間に 1 秒ごと `auto-revert-tick` を呼び、`auto-revert-interval` (5 秒) ごとに、書き換えていないバッファを読み直す。`global-auto-revert-non-file-buffers` で dired も)。違い: ファイルの通知 (`auto-revert-use-notify`)、`auto-revert-tail-mode` は無い。
- [x] 保存するときに、ファイルが外で書き換わっていないか確かめる (`verify-visited-file-modtime`、`set-visited-file-modtime`。Emacs の「X has changed since visited or saved.  Save anyway?」)。
- [x] 外で書き換わったファイルのバッファを、初めて書き換えるときに確かめる (`ask-user-about-supersession-threat`。「X changed on disk; really edit the buffer? (y, n, r or C-h)」。書き換えの入口 `ensure_writable` が `file-supersession-threat` のエラーを返し、`EditorHost` が聞いてやり直す)。
- [x] ファイルの錠 (`.#名前`。`create-lockfiles`): 初めて書き換えるときに作り、保存、書き換えの取り消し (`set-buffer-modified-p`)、読み直し、バッファを消すとき、終了で消す。
      ほかのプロセスの錠があれば `(s, q, p, ?)` を聞く (`scheme/src/filelock.rs`、`tests/batch/cases/140`)。錠は Unix だけ。Emacs と違い、`lock-file-name-transforms` と `lock-file`、`unlock-file` は無く、`C-/` で書き換える前に戻しても、錠は保存するまで残る。
- [x] `recover-session` (前のセッションの自動保存から、まとめて読み直す) と `recover-file`。一覧は `~/.rseditor.d/auto-save-list/.saves-PID-HOST~` で、正常に終えると消える。
      Emacs と違い、ファイルを訪れていないバッファは自動保存しないので、一覧に無い。一覧の dired に、説明の行は足さない。
- [x] `recentf-mode`、`recentf-open`、`recentf-open-files` (最近のファイル。`lisp/recentf.scm`。一覧は `~/.rseditor.d/recentf`)。Emacs と違い、一覧は終了時でなく変わるたびに書き、`recentf-exclude` などの設定と、メニューの「Open Recent」は無い。
- [x] `append-to-file`, `rename-visited-file`。
- [x] `find-file` でディレクトリを開いたら dired にする。
- [x] `find-file` のワイルドカード (`*.scm` で全てを開く。対話のときだけ。`file-expand-wildcards`、`wildcard-to-regexp`。`tests/batch/cases/98`)。

### バッファ・ウィンドウ

- [x] `C-x x t` (toggle-truncate-lines): キーを割り当てる。
- [x] 同じ名前のファイルのバッファの名前を分ける (`a.scm<src>` など。 `uniquify`。`lisp/uniquify.scm`)。dired のバッファは分けない (Emacs は分ける)。
- [x] `C-x C-b` の一覧 (Buffer Menu) の中のキー (`d`、`k`、`C-k`、`C-d`、`s`、`x`、`u`、`U`、`DEL`、`~`、`%`。`lisp/buff-menu.scm`)。`m`、`v`、`1`、`2`、`T` などは無い。
- [x] `ibuffer` (`M-x ibuffer`。一覧、`m` `u` `DEL` `d` `t` `U` の印、`x` `k` `g` `q` `RET` `e` `f` `o`、`S` `T` `D`、`s a` `s s` `s m` `s f` `s v` `s i` `,` の並べ替え、`* u` `* r` `% n`。`tests/batch/cases/104`、`105`)。
- [x] `buffer-list` を使った新しい順にし、`other-buffer` を足した (`tests/batch/cases/106`)。`bury-buffer` と `unbury-buffer` も入れた (`tests/batch/cases/116`)。`next-buffer` と `previous-buffer` は、Emacs と同じく、ウィンドウの履歴 (`window-prev-buffers`、`window-next-buffers`) をたどり、使った順は変えない (`tests/batch/cases/118`。履歴が尽きたあとは、Emacs は `*Messages*` に回るが、ここでは作った順に回す)。
- [x] `ibuffer` のフィルター (`/ n` `/ f` `/ b` `/ .` `/ F` `/ m` `/ i` `/ v` `/ *` `/ >` `/ <` `/ !` `/ p` `/ /` `/ o` `/ &` `/ d`。`tests/batch/cases/119`)。`/ M`、`/ c`、`/ e`、保存したフィルター (`/ s`) は、未実装。
- [x] `ibuffer` のグループ (`/ g`、`/ \`、`M-n`、`M-p`、`TAB`、見出しの行での `m` と `RET` (隠す)、行の移動が見出しも回る) (`tests/batch/cases/126`)。
- [x] 見えない文字 (`invisible` のテキストプロパティ、`outline-flag-region`、`invisible-p`) を、端末とバッチモードでも持つ。org の折りたたみと outline の畳みも、端末で隠れる。
- [x] `ibuffer` の `V` (revert)。`D` `S` `T` の確認と終わりのメッセージを、Emacs と同じにした (`tests/batch/cases/125`)。
- [x] `ibuffer` の `O` (印を付けたバッファの occur)、`n` `p` `SPC` の移動 (一覧の先頭と終わりで回る) (`tests/batch/cases/123` `124`)。
- [x] `ibuffer` の `r` `Q` `I` (印を付けたバッファでの置換)、`C-o` (`tests/batch/cases/122`)。
- [x] `ibuffer` の `A` (印を付けたバッファを、それぞれ別のウィンドウで見る) (`tests/batch/cases/121`)。
- [x] `ibuffer` の保存したフィルター (`/ s` `/ r` `/ a` `/ x`) と、保存したフィルターのグループ (`/ S` `/ R` `/ X`) (`tests/batch/cases/130`)。保存はエディタの実行中だけ。初期設定ファイルで `ibuffer-saved-filters` `ibuffer-saved-filter-groups` を設定できる (形式は `(("名前" ("name" "正規表現")))` で、Emacs とは違う)。
- [x] `ibuffer` の `/ t` `/ TAB` (フィルターの入れ替え)、`/ P` (グループを外す)、`/ D` (グループをフィルターに戻す) (`tests/batch/cases/131`)。
- [x] `ibuffer` の印を付けるコマンド (`* m` `* s` `* /` `* e` `* h` `* z` `% f` `% g`)、印の変更と取り消し (`* c` `* *` `M-DEL`) (`tests/batch/cases/132`)。`* M` と `% m` はメジャーモードが必要なため、未対応。
- [x] `ibuffer` の移動 (`j` `M-g` `M-j` `M-}` `M-{`)、コピー (`B` `w`)、`l` `~` `R` `b` `M-o` `C-d`、一時的な表示と非表示 (`+` `-`)、グループの削除と戻し (`C-k` `C-y`) (`tests/batch/cases/133`)
- [x] `ibuffer` の `=` (ファイルとの違い)、`v` `C-x v` (見る)、`E` `W` (評価)、`|` `X` `N` `!` `F` (シェルのコマンド)、`C-x C-f` `C-x 4 RET` `M-s a C-o` `h` (`tests/batch/cases/134`)。
- [x] `ibuffer` の `* M` `% m` (メジャーモードでの印)、`L` `% L` (ロック。`emacs-lock-mode`)、`/ c` `/ e` (中身と式のフィルター) (`tests/batch/cases/135`)。Mode の列は、メジャーモードの名前を出す。
- [x] `ibuffer` の `.` (長く表示していないバッファに印。`ibuffer-old-time`)、`/ M` (派生元のモードでの絞り込み。`derived-mode-p`)、`ibuffer-saved-filters` の Emacs の既定値 (`tests/batch/cases/136`)。
- [x] `ibuffer` の保存した絞り込みと絞り込みグループを、`~/.rseditor.d/ibuffer` に書いて次の起動に残す。`/ M` は、コンマで区切った複数のモードを読む。
- [x] `C-x 4 4` (other-window-prefix) と `C-x 4 1` (same-window-prefix)。次のコマンドが出すバッファ (`switch-to-buffer`、`find-file`、`display-buffer` など) を、新しいウィンドウか選んだウィンドウに出す。
- [x] `C-x ^` / `C-x {` / `C-x }` / `C-x -` / `C-x +` (enlarge-window, shrink-window-horizontally, enlarge-window-horizontally,
      shrink-window-if-larger-than-buffer, balance-windows): ウィンドウの大きさ。
- [x] `C-M-S-v` (scroll-other-window-down、`M-<prior>` も) / `C-M-S-l`: キーを割り当てる。
- [x] `C-x w d` (toggle-window-dedicated)、`winner-mode` (`C-c <left>` / `C-c <right>`。`lisp/winner.scm`)、`windmove` (`windmove-default-keybindings` で `S-<矢印>`。`lisp/windmove.scm`)。
      違い: windmove の基準の位置は、ポイントの位置でなく窓の上端か左端。winner は、窓の変化に、コマンドの後で前のコマンドの後と比べて気付く
      (Emacs は描き直すとき。バッチではどちらも気付かない)。ミニバッファを開いたときには覚えない。消したバッファの窓は、消さずに今のバッファを出す。
      `display-buffer` は、ウィンドウが 2 つ以上あれば分けずに使う (Emacs は、大きい窓なら分けることがある)。
- [x] `C-x 5 ...` (フレーム。`lisp/frames.scm`)。画面のアプリは、フレームごとに OS のウィンドウを開く。ターミナルのアプリは、端末版の Emacs と同じく、1 度に 1 つのフレームを画面全体に出して切り替える。モードラインにフレームの名前は出さない。
- [x] `C-x t ...` (タブ): `tab-new` (2)、`tab-close` (0)、`tab-close-other` (1)、`tab-next` (o)、`tab-previous` (O)、`tab-switch` (RET)、`tab-rename` (r)、`tab-move` (m)。`lisp/tab-bar.scm`。画面 (Tauri) もターミナルもタブの行を出す。
- [x] タブ: `tab-undo` (u)、`tab-duplicate` (n)、`tab-new-to` (N)、`tab-move-to` (M)、`switch-to-buffer-other-tab` (b)、`find-file-other-tab` (f)、`find-file-read-only-other-tab` (C-r)、`dired-other-tab` (d)。
- [x] タブ: `tab-detach` (`C-x t ^ f`)、`tear-off-window` (`C-x w ^ f`)、`tab-window-detach` (`C-x w ^ t`)。`tab-group` (`C-x t G`) は、グループの名前を覚えるだけで、タブの行には出さない。
- [x] タブの行を常に出す (タブが 1 つでも出す)。タブの閉じるボタン (「×」)。初めての起動では、サイドバーのツリーとタブの行を出さない (「≡」のメニューで出す)。
- [x] ターミナルのアプリ (`tui/`) の、タブの行 (2 つ以上のときに一番上の行) とプロジェクトのツリー (`<f8>` `<f9>`。左のウィンドウの `*Project Tree*` に出す。ツリーでは `n` `p` `RET` `f` `b` `g` `q`)。
- [x] タブのドラッグでの並べ替え (`tab-bar-move-tab-to`)。タブの行の右端の「≡」メニュー (新しいタブ、プロジェクトツリー表示、タブ表示、〜について。表示はチェックで切り替えて、覚える)。

### 前置引数とキーボードマクロ

- [x] `C-x C-k ...` (kmacro): マクロの環 (`C-x C-k C-n` / `C-p` / `C-t` / `C-d` / `C-l` / `C-v`)、数え上げ (`C-x C-k C-c` / `C-a` / `C-f`)、キーに割り当てる (`C-x C-k b`)。
- [x] マクロを直す: `C-x C-k e` (`edit-kbd-macro`)、`C-x C-k RET` (`kmacro-edit-macro`) が `*Edit Macro*` に最後のマクロのキーを文で出し、`C-c C-c` で確定する (名前のあるマクロと、キーの番号の指定は無い。`C-x C-k e` は、前は `kmacro-end-and-call-macro` だったが、Emacs に合わせた。同じ動きは `C-x e`)。
- [x] マクロを 1 つずつ動かす: `C-x C-k SPC` (`kmacro-step-edit-macro`) が、コマンドごとに聞く (SPC と `y` で実行、`n` で飛ばす、`!` で残りを全部、`q` と `C-g` で止める。Emacs のように、途中で直すことはできない)。
- [x] `C-x C-k r` (apply-macro-to-region-lines: 行ごとに `C-a`、マクロ、`C-n` を打つ。行が増えたり減ったりするマクロでは、Emacs とずれる)、`C-x q` (kbd-macro-query: マクロの途中で聞く。`y` と SPC で続け、ほかのキーでマクロを止める。Emacs の `n` / DEL (その回だけ飛ばす) は、止める)。`C-u C-x q` は再帰編集に入る (覚える間も動かす間も、キーは画面から読み、マクロに入れない。`C-M-c` で続け、`C-]` でマクロを止める)。

### ヘルプ

- [~] `C-h f` / `C-h v` / `C-h o` / `C-h x` (describe-function / describe-variable / describe-symbol / describe-command) (Phase 18)。`C-h f` は完了。
- [x] `C-h m` (describe-mode)。今のメジャーモードの名前と docstring を出す (モードごとの説明やキーの一覧は、まだ)。
- [x] `C-h a` / `C-h d` (apropos-command / apropos-documentation)。検索語は、正規表現でなく、文字列として探す。
- [x] `C-h l` (view-lossage. 押したキーの履歴), `C-h e` (view-echo-area-messages. `*Messages*` バッファ)。
- [x] `C-h t` (チュートリアル。本文は、Emacs の TUTORIAL でなく、このエディタのキーに合わせて書いた。英語と日本語。バッファはファイルではなく、Emacs の `~/.emacs.d/tutorial/` への保存と、続きの位置の復元は無い)。`C-h q` は、Emacs 30 でも `help-quit` で、`help-quick-toggle` は `C-h C-q` (同じ)。
- [x] `*Help*` バッファの中のキー (`q`、`l`、`r`、`RET`、`TAB` / `S-TAB`、`SPC` / `DEL`)。リンクは、`名前'` の形の名前のうち、ヘルプのあるものだけ。画面 (Tauri) では青い下線で描き、押すとそのヘルプを出す。ターミナルでは下線で描く (クリックは無い)。

### ミニバッファと補完

- [x] `M-r` / `M-s` (previous-matching-history-element など): 入力の履歴を正規表現で探す (ターミナルと画面)。
- [x] `M-n` の既定の値 (future history)。`read-string` と `read-file-name` の既定の値を出す。
- [x] 候補の一覧で選ぶ (`M-<down>`、`M-<up>`、`M-v` で選び、`RET` で入力に入れる。画面のミニバッファだけ。ターミナルは、一覧が 1 行なので選べない)。補完のスタイル `partial-completion` (`f-f` が `find-file` に当たる。前方一致が無いときだけ使い、1 つに決まれば補完する。画面とターミナルの両方)。`*Completions*` のバッファそのもの (別の窓、`completion-styles` の変数) は無い。
- [x] `yes-or-no-p` で、`yes` と `no` のほかの答えには、聞き直す (「Please answer yes or no.」)。今は、`no` とする。
- [x] `M-ESC ESC`、`ESC ESC ESC` (keyboard-escape-quit。`tests/batch/cases/93`)。
- [x] 再帰編集 (`recursive-edit`、`C-M-c`、`C-]`)。違い: コマンドループを入れ子に動かさず、キーを読んで、キーの並びの割り当てのコマンドを呼ぶ。
      前置引数、キーボードマクロの記録、`pre-command-hook` などは、再帰編集の中では使えない。
- [x] `M-x` で、コマンドのキーを知らせる (「You can run the command ... with C-x ...」。`suggest-key-bindings`)。Emacs は、知らせたあと 2 秒待つ (`sit-for`)。待たない。
- [x] `M-X` (execute-extended-command-for-buffer) は、バッファのキーに割り当てたコマンドと、名前がメジャーモードの名前で始まるコマンドだけを出す。
- [x] `C-u M-x` などの、前置引数を付けたコマンドの実行 (`tests/batch/cases/108`)。
- [x] ミニバッファの中での、エディタのキー (`C-a`、`C-e`、`C-b`、`C-f`、`M-b`、`M-f`、`C-d`、`C-k`、`M-d`、`M-DEL`、`C-y`、`M-y`、`C-SPC`、`C-w`、`M-w`、`C-t`、`C-/`、前置引数)。kill-ring はエディタと同じ。Emacs と違い、リージョンは強調せず、`C-/` は打った文字をまとめて戻し、やり直しは無い。画面のアプリは、`select-enable-clipboard` が `nil` でもクリップボードを使う。

### Lisp

- [x] `M-.` / `M-,` / `M-?` / `C-M-.` (xref-find-definitions など): 定義へ移る。
- [x] `C-M-x` (eval-defun), `eval-buffer`、`eval-region`、`load-file`、`C-u C-x C-e` (結果を本文に入れる)。メジャーモードのキー (`keymap::mode_keymap`) で、`lisp-interaction-mode` と `scheme-mode` の `C-M-x`。整数の値は、Emacs と同じく `7 (#o7, #x7, ?\C-g)` の形で出す (`tests/batch/cases/144`)。
- [x] `ielm` (Lisp の対話の画面: `*ielm*` のプロンプト (`ELISP>`) の後で `RET` が評価し、`M-p` / `M-n` が履歴をたどる。補完と複数行の入力は無い)。`*scratch*` での `C-j` (eval-print-last-sexp) は完了。
- [x] `eldoc-mode` (Lisp のモードで、関数の呼び出しの中にカーソルがあると、引数の一覧を出す。Emacs と違い、初めは切れていて、待たずに出す)。`check-parens` は完了。

### モードとそのほか

- [x] HTML の表示 (`src/components/MarkdownViewer.tsx` の `iframe`) の中の右クリックでは、WebView の標準のメニューを出さない (`iframe` は `sandbox="allow-same-origin"`。スクリプトは動かない)。
- [x] `<insert>` (overwrite-mode), `auto-fill-mode`, `display-line-numbers-mode`, `visual-line-mode`, `column-number-mode`, `line-number-mode`, `hl-line-mode` と、`global-*-mode`。バッファごとのモードはバッファが覚え (`set-buffer-minor-mode`)、全体のモードはエディタが覚える (`set-global-minor-mode`)。画面 (Tauri) は、行番号、現在行、折り返し、括弧の強調、モードラインの行と桁を描く。ターミナルは、モードラインの行だけ従う。`visual-line-mode` は、語の切れ目で折り返し、`C-n` `C-p` `C-a` `C-e` `C-k` が画面の行の単位になる。Emacs と違い、`C-n` は画面の行の始めからの文字数を保ち、このモードでなければ、折り返した行も 1 行として動く。
- [x] `C-x C-+` / `C-x C--` / `C-x C-0` (text-scale-adjust), `C-x C-M-+` (global-text-scale-adjust): 文字の大きさ。端末版は見た目が変わらない。モードラインには `(Scheme +2)` の形で段を出す。Emacs と違い、`text-scale-mode-step` は 1.2 に固定する。
- [x] `delete-selection-mode` (文字, `RET`, `DEL`, `C-d`, `C-y` が選んだ範囲を置き換える)。
- [x] `electric-pair-mode` (`(` `[` `{` `"` の対を入れ、閉じる文字は越える。選んだ範囲を囲むことは無い)、`electric-indent-mode` (既定で有効)、`show-paren-mode` (既定で有効) の設定。
- [x] `prog-mode`。
- [x] `compile`、`recompile` (`lisp/compile.scm`)。`*compilation*` (compilation-mode) の中の `RET`、`C-c C-c`、`C-o`、`n`、`p`、`M-n`、`M-p`、
      `TAB`、`S-TAB`、`M-{`、`M-}`、`g`、`q`。`next-error` も、その結果をたどる。キーと M-x で呼んだ `compile` と `grep` は、Emacs と同じく裏で動かし、`C-c C-k` (kill-compilation) で止める。違い: Lisp から呼ぶと終わるまで待ち、同時に動かすのは 1 つずつ (`grep` は、ファイルの一覧を作る間は待つ)。見つけるメッセージは、GNU の形 (`FILE:LINE:COL:`) と Python の形 (`File "FILE", line LINE`) だけ。
- [x] `C-x p ...` (project. `lisp/project.scm`): `f`、`F`、`b`、`d`、`D`、`c`、`k`、`p`、`g`、`G`、`!`、`&`。根は `.git` か `.hg` のある所。
      ファイルの一覧は、Git なら `git ls-files` (.gitignore のファイルは除く)、そうでなければ根の下の全て。
      違い: `s`、`e`、`v`、`r`、`x`、`o`、`C-b` は無い。`C-x p p` のメニューは `f`、`g`、`d`、`D`、`b`、`c`。
      使ったプロジェクトは、ファイルに覚えない (このセッションの間だけ)。`C-x p g` の `*xref*` は `ファイル:行:本文` の行 (Emacs はファイルごとにまとめる)。
- [x] `C-x v ...` (vc. バージョン管理)、`diff`、`ediff`。対応するのは Git だけ (`lisp/vc.scm`、`lisp/diff-mode.scm`、`lisp/ediff.scm`)。
  - Emacs との違い: モードラインの枝の名前 (`Git-main`) は、ファイルを開いたときと保存したときに調べ直す。`vc-update-change-log`、`vc-diff-mergebase`、`vc-log-mergebase`、`vc-edit-next-command` は無い。`annotate` に古さの色は無い。
  - `diff-mode` は、色、`n` `p` `N` `P` の移動、`RET` でのソースへの移動だけ。差分の編集は無い。
  - `ediff` は、2 つと 3 つの比較 (`ediff-files`、`ediff-buffers`、`ediff-files3`、`ediff-buffers3`、`ediff-revision`) と、共通の祖先のある無しのマージ (`ediff-merge-files`、`ediff-merge-files-with-ancestor` など。3 つの比較と祖先のあるマージは `diff3` を使う)。行の中の差分の強調は無い。
- [x] `C-z` (suspend-frame), `C-x C-z`。画面版はウィンドウを最小化し、端末版は `SIGTSTP` で止まる (Windows の端末版は何もしない)。`suspend-hook` は無い。
- [x] `C-x $` (set-selective-display): 端末版と画面版で、深く字下げした行を出さない。画面版は `truncate-lines` も反映し、切らない設定なら長い行を折り返す。コマンドは、Emacs と同じく、そのバッファだけの設定を変える (初期設定ファイルの `(set! truncate-lines #t)` は、全体の既定になる)。Lisp の変数 `truncate-lines`、`selective-display` を読むと、バッファの値があればその値になる。
- [x] `C-x 4 a` (add-change-log-entry-other-window)。項目は ChangeLog の先頭に足す。
- [x] 2 段の表示 (`C-x 6 ...`)。違い: 対応はバッファの名前で覚える。同時のスクロール、`fill-column` の変更、専用のモードラインは無い。
- [x] `desktop-save-mode`、`desktop-save`、`desktop-read`、`desktop-remove`、`desktop-clear` (`lisp/desktop.scm`)。開いていたファイルと Dired、位置、選んでいたバッファ、ウィンドウの分け方を `~/.rseditor.d/.rseditor.desktop` に保存する。Emacs と違い、ほかのフレーム、マイナーモード、履歴などの変数は保存せず、アイドル時の自動保存とデスクトップの錠は無い。ディレクトリは聞かず、`user-emacs-directory` を使う。

## dotfiles/.emacs.el の global-map の関数

`~/dotfiles/.emacs.el` で `define-key global-map` にしているキーと関数 (103 個。同じキーを後で付け直したものも、並べた)。
「状態」は、rs-editor に、同じ働きのコマンドがあるか (キーは、rs-editor では違うことがある)。[x] は有る、[~] は一部、[ ] は無い。行は `.emacs.el` の行の番号。

クリップボード (`select-enable-clipboard`) は、画面のアプリなら kill をクリップボードにも書き、yank でほかのアプリが書いた文字を使う。ターミナルとバッチは、Emacs の端末版と同じく使わない。
`hippie-expand` (`lisp/hippie-exp.scm`) は、Emacs の既定の `hippie-expand-try-functions-list` の関数を全て持つ。ただし `try-expand-dabbrev-visible` と `try-expand-whole-kill` は無い。ファイルの名前の補完は `completion-ignored-extensions` を使わない。`try-expand-dabbrev-from-kill` は、kill-ring を `yank-pop` で回した後は、回した位置から読む。

### 編集と移動

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [x] | (tty の erase) | backward-delete-char-untabify | 473 | タブを空白に崩して消す (キーは無い) |
| [~] | `C-x %` | (括弧の対へ移る lambda) | 1269 | `forward-list` / `backward-list`。rs-editor は `C-M-f` / `C-M-b` (forward-sexp) で代わりになる |
| [x] | `C-;` / `C-x ;` | hippie-expand | 1367, 1368 | Emacs と同じく、既定のキーは無い (初期設定ファイルで `(global-set-key "C-;" 'hippie-expand)`) |
| [x] | `RET` | newline-and-indent | 1382 | rs-editor の `RET` は字下げする (electric-indent-mode) |
| [x] | `<C-insert>` | clipboard-kill-ring-save | 1406 | 既定の `C-<insert>` は kill-ring-save (Emacs と同じ) |
| [x] | `S-DEL` | clipboard-kill-region | 1409 | 既定の `S-<delete>` は kill-region (Emacs と同じ) |
| [x] | `<S-insert>` | clipboard-yank | 1412 | 既定の `S-<insert>` は yank (Emacs と同じ) |
| [x] | `C-S-k` | just-one-space | 1424 | rs-editor は `M-SPC` |
| [x] | `C-S-t` | transpose-chars | 1429 | `C-t` は nil にしている |
| [x] | `C-i` | self-insert-command | 1432 | タブを入れる |
| [x] | `M-g` | goto-line | 1443 | |
| [x] | `C-c ;` | comment-or-uncomment-region | 1446 | コマンドは有る。キーは割り当てていない (`M-;` のリージョンの働きも同じ) |
| [x] | `C-<return>` / `C-x j` | cua-set-rectangle-mark | 2666, 2667 | `C-x SPC` (rectangle-mark-mode) で矩形を選び、`C-w` と `M-w` で切る・写す。強調は有る (画面のみ)。矩形の中の `C-y` / `C-o` / `C-t` / `C-x C-x` も有る。`C-<return>` は無い。`C-x r k` などは有る |
| [x] | `C-c C-m` | mark-symbol | 2978 | |
| [x] | `C-c C-w` | mark-word* | 2979 | `M-@` (mark-word) は有る |
| [x] | `C-c C-s` | mark-string | 2980 | |
| [x] | `C-?` | redo | 3117 | `C-x C-/` |
| [x] | `M-3` | delete-mark-ring | 1221 | |
| [x] | `<f7>` / `<S-f7>` | point-undo / point-redo | 3229, 3230 | |
| [ ] | `<f8>` / `<S-f8>` | goto-last-change / goto-last-change-reverse | 3235, 3236 | rs-editor の `F8` は project-tree |
| [x] | `<up>` `<down>` `<right>` `<left>` | previous-line / next-line / forward-char / backward-char | 6520-6523 | |
| [x] | `<C-up>` `<C-down>` | backward-paragraph / forward-paragraph | 6524, 6525 | |
| [x] | `<C-right>` `<C-left>` | forward-word / backward-word | 6526, 6527 | |

### 表示とモード

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [x] | `M-1` | toggle-which-func-mode | 631 | |
| [ ] | `<f11>` | resize-frame-interactively | 763 | |
| [x] | `<f2>` | toggle-debug-on-error | 1262 | コマンドは有る。`<f2>` は初期設定ファイルで割り当てる |
| [x] | `C-^` | global-whitespace-mode | 1403 | コマンドは有る。`C-^` は初期設定ファイルで割り当てる |
| [x] | `C-\` | skk-mode | 1415, 3784 | 先に nil にして、後で skk-mode |
| [x] | `C-c C-l` | toggle-truncate-lines | 1418 | |
| [x] | `C-c C-g` | (message nil) | 1421 | エコー領域を消す。`C-g` で消える |
| [x] | `<f10>` | other-window-or-split | 1440 | `C-x o` と `C-x 2` は有る |
| [~] | `C-c t` | tabbar-mode | 3520 | タブの行 (`C-x t`) が有る |
| [ ] | `<f4>` | toggle-auto-complete-mode | 5256 | |
| [ ] | `<f5>` | toggle-yas-minor-mode | 5401 | |
| [ ] | `M-2` | se/make-summary-buffer | 5221 | |
| [x] | `C-x t` | (nil) | 3785 | タブの前置き (`lisp/tab-bar.scm`) |

### ファイル、ディレクトリ、バッファ

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [x] | `C-c r` | bookmark-choice | 1063 | `C-x r m` / `C-x r b` は有る |
| [x] | `C-x C-o` | occur-by-moccur | 1123 | howm の `C-c , o` (howm-occur) は有る。occur, moccur は無い |
| [~] | `<f9>` / `<S-f9>` | desktop-recover / desktop-save* | 1346, 1353 | `desktop-read` / `desktop-save` は有る |
| [x] | `C-x M-l` | find-file-at-point-goto-line | 1398 | |
| [x] | `C-x M-f` | find-file-at-point | 1399 | |
| [x] | `C-x M-d` | dired-at-point | 1400 | |
| [x] | `C-x C-j` | dired-jump | 1564 | |
| [x] | `C-x j` | dired-jump-other-window | 1565 | 後で cua-set-rectangle-mark に付け直している |
| [~] | `C-c x` / `<f6>` | speedbar-get-focus / sr-speedbar-toggle | 1842, 1843, 1957, 1958 | `F8` (project-tree) が近い |
| [x] | `C-c C-x` / `<f12>` | recentf-open-files | 2651, 2652 | `lisp/recentf.scm`。キーは初期設定ファイルで割り当てる |
| [x] | `C-c C-f` | file-cache-choice | 2720 | |
| [~] | `C-c C-j` | direx:jump-to-directory-other-window | 2992 | `F8` (project-tree) が近い |
| [ ] | `C-c a` | anything-choice (eshell では anything-eshell) | 3408 | |
| [ ] | `C-x a` | anything-filelist+ | 3415 | |
| [ ] | `C-c s` | helm-choice (eshell では helm-choice-for-eshell) | 3490 | |
| [ ] | `C-c n` | helm-mini | 3508 | |
| [x] | `C-x C-z` | open-junk-file | 3981 | |

### 調べる、外のツール

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [ ] | `C-c C-i` | info-apropos-region-or-word | 779 | |
| [x] | `C-h C-i` | info-lookup-symbol | 780 | |
| [ ] | `<f1>` | (manual-entry (current-word)) | 826 | |
| [x] | `<S-f1>` | (woman (current-word)) | 871 | |
| [ ] | `<M-f1>` | iman | 2954 | |
| [ ] | `C-c m` | w3m-gtk-lookup | 923 | |
| [ ] | `C-c 3` | w3m-choice | 4585 | |
| [ ] | `C-c f` | default-browser-or-vlc-choice | 1339 | |
| [ ] | `C-c w` | sdcv-search-input | 4222 | |
| [ ] | `C-c i` | sdcv-search-pointer+ | 4224 | |
| [x] | `C-c C-h` | hyperspec-lookup | 5458 | |
| [x] | `C-c v` | vc-choice | 4873 | `C-x v` は有る。選ぶメニューは無い |
| [ ] | `C-c 2` | navi2ch | 3614 | |
| [ ] | `C-c e` | evernote-choice | 4659 | |
| [ ] | `C-c p` | pomodoro-choice | 4089 | |
| [x] | `C-c d` | calendar-datetime-choice | 2156 | howm の `C-c , d` (日付を入れる) は有る |
| [x] | `C-c l` | org-store-link | 2521 | `lisp/org.scm` を `(require 'org)` で読む |
| [x] | `C-c o` | org-choice | 2550 | |
| [x] | `C-c h` | howm-menu | 3673 | `lisp/howm.scm` を `(require 'howm)` で読む |
| [x] | `M-\` / `M-[` / `M-]` | bm-toggle / bm-previous / bm-next | 3198-3200 | |

### cscope

| 状態 | キー | 関数 | 行 |
| --- | --- | --- | --- |
| [x] | `C-<f3>` | cscope-set-initial-directory | 5133 |
| [x] | `C-<f4>` | cscope-unset-initial-directory | 5134 |
| [x] | `C-<f5>` | cscope-find-this-symbol | 5135 |
| [x] | `C-<f6>` | cscope-find-global-definition | 5136 |
| [x] | `C-<f7>` | cscope-find-global-definition-no-prompting | 5137 |
| [x] | `C-<f8>` | cscope-pop-mark | 5138 |
| [x] | `C-<f9>` | cscope-history-forward-line | 5139 |
| [x] | `C-<f10>` | cscope-history-forward-file | 5140 |
| [x] | `C-<f11>` | cscope-history-backward-line | 5141 |
| [x] | `C-<f12>` | cscope-history-backward-file | 5142 |
| [x] | `M-<f9>` | cscope-display-buffer | 5143 |
| [x] | `M-<f10>` | cscope-display-buffer-toggle | 5144 |

## Phase 15: M-x grep と、サイドバーのプロジェクトのツリー

- [x] `M-x grep`: 外のコマンドを使わず、エディタ (Lisp の `lisp/compile.scm` が `rust-grep` で) が、ディレクトリの下のファイルから探す。
      正規表現とディレクトリを聞き、結果を `*grep*` バッファ (Emacs の grep-mode の形。 `ファイル:行:行の文字`) に、ほかのウィンドウに出す。
      `RET` (compile-goto-error) で、その行のファイルを、ほかのウィンドウに開く。`M-g n`、`M-g p`、`` C-x ` `` で次・前の合った行へ。
- [x] サイドバーのプロジェクトのツリー (VS Code のエクスプローラー。 `src/components/ProjectTree.tsx`)。`F8` か `M-x project-tree` で、出すか消す。
      根は、バッファのディレクトリから上へたどって `.git` のある所 (無ければバッファのディレクトリ)。ディレクトリを押すと開き (開くたびに読み直す),
      ファイルを押すと、選んでいるウィンドウに開く。今のバッファのファイルを強調する。`.git` は出さない。↻ で読み直す。
- [x] ツリー: 今のファイルまで開く (VS Code の Reveal。ファイルを切り替えるたびに、そこまでのディレクトリを開き、見える所へ動かす)。
- [x] ツリー: キーで動かす (`F9` か `M-x project-tree-focus` でフォーカスを移し、`n`、`p`、`RET`、`f`、`b`、`g`、`q`)。
- [x] ツリー: 幅を変える (右の端を引く、`{` と `}`)、ファイルとディレクトリを作る (`a`、`A`)、名前を変える (`r`)、消す (`d` のあと `y`)。ヘッダーの `+` でも作れる。
- [x] ツリー: 窓にフォーカスが戻ったら読み直す (ファイルの監視はしない)、根を選ぶコマンド (`M-x project-tree-set-root`)、前に出していたツリーを起動のときに同じ根で出す (出しているか、根、幅を localStorage に覚える)。
- [x] `*grep*` の中のキー: `n` / `p`, `g` (探し直す), `TAB` / `S-TAB`, `M-{` / `M-}`, `q`。
- [x] `*grep*` の `C-c C-k` (kill-compilation)。探すのはコマンドの中で動くので、止めるのは `C-g`。
- [x] grep: 探しているあいだに、見つけた行を順に出す。`C-g` で止める。

## Phase 16: 起動の引数 (Emacs の Initial options)

Emacs 30.2 の `emacs --help` の「Initialization options」と同じことを、`rseditor` の起動の引数でできるようにする。
引数が無ければ、`~/.rseditor` か `~/.rseditor.d/init.scm` を読む。

- [x] 起動の引数を読む仕組み (`core/src/startup.rs` の `parse`。画面のアプリは `commands::startup_options`、ターミナルは `tui/src/main.rs`)。知らない引数は、Emacs と同じく、開くファイルとして扱う (Action options は別の項目)。画面のアプリも引数のファイルを開く。
      引数の値は、`--chdir DIR` と `--chdir=DIR` の両方の書き方を受ける。
- [x] `--no-init-file`、`-q`: 初期設定ファイル (`~/.rseditor`、`~/.rseditor.d/init.scm`) を読まない。
- [x] `--quick`、`-Q`: `-q --no-splash` と同じ (`--no-site-file`、`--no-site-lisp` も含む)。
- [x] `--no-site-file`: 全ての利用者の初期設定 (Emacs の `site-start.el`) を読まない。`/usr/local/share/rseditor/site-lisp/site-start.scm` を、初期設定ファイルより先に読む (失敗は `*Warnings*` に出す)。
- [x] `--no-site-lisp`、`-nsl`: 全ての利用者の Lisp のディレクトリ (`/usr/local/share/rseditor/site-lisp`) を `load-path` に入れない (`site-start.scm` も読まない)。
- [x] `--init-directory=DIR`: 初期設定ファイルを、`~/.rseditor.d` の代わりに DIR の `init.scm` から探す (`user-emacs-directory` も DIR にする。`load-path` はまだ変えない)。
- [x] `--user USER`、`-u USER`: ほかの利用者の初期設定ファイル (`~USER/.rseditor` など。ホームは `/etc/passwd` から探す) を読む。名前が空なら、今の利用者。
- [x] `--debug-init`: 初期設定ファイルの失敗で、`*Warnings*` に `Backtrace:` と、失敗した式 (内側から外側へ、最大 30 個、長い式は 200 文字で切る) を出す。変数 `init-file-debug` が `#t` のとき、評価器がエラーに式を足す (`scheme/src/error.rs` の `trace`)。画面 (Tauri) もターミナルも、同じ処理 (`core/src/startup.rs` の `apply_options` と `load_init`) で、初期設定ファイルを読む (ターミナルは、失敗をエコー領域に出す)。変数 `debug-on-error` (コマンド `toggle-debug-on-error`) が真のとき、失敗したコマンドの式を `*Backtrace*` に出す。
- [x] `--chdir DIR`: 始めのディレクトリ (`default-directory`) を DIR にする。
- [x] `--no-splash`: 始めの画面 (Emacs の `*GNU Emacs*`) を出さない (`-Q` と `inhibit-startup-screen` でも出さない)。
- [x] `--no-desktop`: 前のバッファ (Emacs の `desktop-save-mode`) を戻さない。
- [x] `--batch`: 画面を出さずに動かす (`-q` を含む)。Lisp の `message` は標準エラーに出し、終わったら終える。`noninteractive` に当たる変数を足す。
- [x] `--script FILE`: 画面を出さずに、Scheme のファイルを動かして終える (`--batch -l FILE` に当たる)。`-x` は、`#!/usr/bin/rseditor -x` で使う `-Q --script`。

## Phase 17: TypeScript のコマンドを、Lisp に移す

今は、エディタのコマンド (`find-file`、`forward-word` など) を、ほとんど TypeScript (画面) で書いている。
Emacs と同じく、組み込み (C に当たる Rust と、画面の TypeScript) は小さくし、コマンドは Lisp (`lisp/`) で書くようにする。
どのコマンドを、どこで書いているかは、docs/functions.md の「実装」の列 (`tools/emacs-commands/run.sh` で作り直す) で分かる。

- [x] 起動のときに読む、既定の Lisp のファイル (Emacs の `loadup.el` で読む `simple.el`、`files.el` などに当たる) を決める (`lisp/` に置き、アプリに入れる)。
      `core/src/scheme/loadup.rs` に並べたファイル (`lisp/subr.scm`、`lisp/window.scm`、`lisp/files.scm`、`lisp/help-fns.scm`) を、ビルドのときに埋め込み、評価器を作るときに評価する。
      コマンドは、引数を省くと (キーと M-x から呼ぶと)、ミニバッファで聞く (Emacs の `interactive` に当たる)。
- [x] `find-file` (`C-x C-f`) を Lisp に移した (`lisp/files.scm`。`read-file-name`、`find-file-noselect`、`pop-to-buffer-same-window` を使う)。
- [x] よく使うファイルとバッファのコマンドを Lisp に移した: `save-buffer` (`C-x C-s`), `write-file` (`C-x C-w`), `insert-file` (`C-x i`),
      `find-alternate-file` (`C-x C-v`), `save-some-buffers` (`C-x s`) (`lisp/files.scm`), `switch-to-buffer` (`C-x b`. `lisp/window.scm`)。
      問いの `y-or-n-p`、`yes-or-no-p` と `file-name-directory` は `lisp/subr.scm`。組み込みに `read-key` (1 つのキーを読む) と、      ファイルの読み書きの組み込み (Emacs の C と同じ `insert-file-contents`、`write-region`、`do-auto-save`。`core/src/files.rs`) を足した。開くこと、保存すること、バックアップは、Emacs と同じく Lisp (`find-file-noselect`、`basic-save-buffer`、`backup-buffer`)。
      バッファを出す組み込みは、Emacs と同じく `pop-to-buffer-same-window` にした (`switch-to-buffer` はコマンド)。
- [x] `revert-buffer` (dired のときは `files--revert-dired` (`lisp/dired.scm`) で一覧を作り直す), `recover-this-file` (`make-auto-save-file-name`、`file-newer-than-file-p`) を Lisp に移した (`lisp/files.scm`)。
      組み込みに `files--set-buffer-text` (本文を置き換える。カーソルは同じ文字の所に残り、元に戻せる) を足した。
- [x] 続けて移すもの: `save-buffers-kill-terminal` (`lisp/simple.scm`)。画面 (TypeScript) のコマンドは、全て Lisp か核に移した (`docs/core_migration.md`)。
      `kill-buffer` は、Emacs で C の関数なので組み込みのまま残す。
- [x] Lisp から使う組み込みの関数を足す (カーソル、文字、行、マーク、窓、バッファなど。 Emacs の C の関数に当たるもの)。
- [x] Emacs で Lisp で書いたコマンド (docs/functions.md の「エディタの基本のコマンド」) を、Lisp に移した。画面の TypeScript のコマンドは全て消し、画面は核の frame を描いてキーを送るだけにした
      (`docs/core_migration.md`)。表で未実装のままのコマンドは、フレーム、メール、Emacs の配布物の文書など、このエディタに無い機能のもの (計画の列が 12) と、
      サイドウィンドウ (`window-toggle-side-windows`)、マウスのキー (`kmacro-end-call-mouse`)。
- [x] 読み出し専用のバッファ (`buffer-read-only`、`read-only-mode`、`toggle-read-only`) を核に入れる (`Buffer::read_only`。書き換えると `Buffer is read-only` のエラー)。
- [x] Emacs で C で書いたコマンド (docs/functions.md の「組み込みのコマンド」) に当たるものは、Lisp か Rust の組み込みで持つ (表のとおり)。

## Phase 18: ヘルプ (docstring と C-h f) と、ヘルプの多言語化

Emacs の `C-h f` は、関数の前の `;;` のコメントでなく、docstring (引数の後の文字列) を出す。rs-editor も同じにする。
今は、`define` と `define-command` の docstring を覚えておらず、`lisp/*.scm` の説明は、全て `;;` のコメントで書いている。

- [x] `define`、`define-command` の docstring (引数の後の文字列。本体が文字列だけなら、docstring でなく値) を覚える。
      `(documentation 'name)` と、変数の docstring (Emacs の `defvar` の 3 つ目。 `documentation-property`) も。
- [x] `define-syntax` (`syntax-rules`) と、その docstring (`(define-syntax 名前 (syntax-rules ...) "説明")`。`scheme/src/macros.rs`)。
- [x] 組み込みの関数 (Rust) の docstring を、1 か所に書く。Emacs と違って使えない省略できる引数がある手続きは、`builtin_docs.rs` に受け付ける引数を書いた (Emacs の C の `doc: /* ... */` と DOC ファイルに当たる)。
      画面のコマンド (TypeScript) は、核に移した (`docs/core_migration.md`) ので、コマンドは全て Lisp の docstring を持つ。
      残るのは、Rust の組み込みの手続き (`car`、`insert`、`forward-char` など)。`C-h f` で調べると、`Not documented.` と出る。
      次の順で直す。
  1. 組み込みの手続きの docstring (英語) を、1 つの表 `scheme/src/builtin_docs.rs` (名前 → 文) に置く。
     Emacs にある関数は、Emacs の docstring を `emacs -Q --batch` で書き出して作る (`tools/emacs-commands/` に足す)。rs-editor で動きが違うものは、違いを 1 行足す。
  2. Lisp の `documentation` が、Lisp の docstring が無ければ、表の文を返す。`lisp/help-fns.scm` の `Not documented.` は、本当に docstring の無いものだけになる。
  3. `tools/po/update.py` が表も集め (`msgctxt` は `function:名前`)、`po/ja.po` に訳を足す。表の文も、Lisp の docstring と同じく `help-language` の訳で出る。
  4. テスト: 組み込みの名前 (登録表 `registry()` の全ての名前) が全て表にあること (`core/tests/`)。無い名前を足すと失敗する。
- [x] `C-h f` (describe-function. `lisp/help-fns.scm`): `*Help*` を、ほかのウィンドウに出す。定義したファイル (`symbol-file`)、割り当てたキー (`where-is-internal`),
      引数の形 (`help-function-arglist`。`(find-file &rest ARGS)`), docstring (無ければ `Not documented.`)。
      候補は、Lisp と Rust の関数 (`mapatoms`、`fboundp`)。
- [x] `C-h v` / `C-h o` / `C-h x`。`*Help*` のリンクと `q`、docstring の `\\[command]` の置き換え (`substitute-command-keys`。`lisp/help-fns.scm`、`scheme/src/help.rs`)。
      Emacs と違い、`\\<map>` は取るだけで、グローバルのキーを出す。引数の形は `&rest ARGS` のまま (Lisp の手続きに、省ける引数が無い)。
- [x] `lisp/howm.scm` の `;;` の説明を、docstring (英語) に書き直す (元の日本語は、`po/ja.po` の翻訳にした)。
- [x] `lisp/org.scm` の `;;` の説明を、docstring (英語) に書き直す (訳は `po/ja.po`)。
- [x] 多言語化の仕組み (Emacs には無い。 rs-editor で足す)。翻訳のファイルは gettext の PO 形式にし、読むのは Rust で行う
      (gettext の実行時の仕組み (libintl, `setlocale`) は使わない。エディタの中で言語を変えるため、C のライブラリに頼らないため):
  - docstring は、Emacs と同じく英語で書く (元の文。翻訳が無ければ、これを出す)。
  - 翻訳は `po/ja.po` のように、言語ごとの PO のファイルに置く。`msgctxt` は名前 (`org-cycle` など。関数と変数は `function:` と `variable:` を前に付ける),
    `msgid` は英語の docstring, `msgstr` は翻訳。
  - [x] Lisp の docstring を集めて `po/rseditor.pot` を作り、各言語の PO に混ぜる道具 (`tools/po/update.py`。`npm run po:update`)。
    元の docstring が変わった翻訳は、`fuzzy` の印と、前の msgid (`#|`) を付ける。fuzzy の翻訳は出さず英語を出す。
    `npm run po:check` (`npm run check` で動く) で、作り直していない PO を見つける。
  - [x] Rust の組み込みの docstring も集める (上の「1 か所に書く」の後)。
  - [x] Rust で PO のファイルを読み (`scheme/src/po.rs`。ビルドのときに埋め込む)、名前と元の文から翻訳を引く。
    Lisp の `documentation` と `documentation-property` が、翻訳を返す (2 つ目 (3 つ目) の引数 RAW が真なら、元の英語)。
  - [x] 出す言語は、変数 `help-language` (既定は `LANG` から。 `"en"` なら元の文) で選ぶ。
  - [x] `*Help*` で `e` (`help-toggle-original`) を押すと、元の文 (英語) と訳した文を切り替える (`describe-function`、`describe-variable`、`describe-command`、`describe-symbol`。履歴をたどった後は、元を作れないので切り替えられない)。
  - [x] 翻訳の無いものと、fuzzy の翻訳を見つける (`npm run po:check`)。Poedit などの翻訳の道具で直せることは README に書いた。
  - Rust のエラーの文 (`Cannot move column further` など) は、Emacs と同じく訳さない。
    画面の文 (メニュー、`message`) を訳すことになったら、複数形や語順を扱える Fluent (`fluent-rs`) と比べて決める。

## Phase 19: Scheme の整形 (format)

`lisp/*.scm` と `tests/lisp/*.scm` を、決まった形に揃える道具。エディタの `TAB` / `C-M-q` と同じ字下げにする。

- [x] 字下げの決まりは、Rust の 1 か所 (`core/src/indent.rs` と `core/src/indent_specs.rs`) にある (画面の TypeScript に字下げの計算は無い)。Emacs の Scheme の表 (`SCHEME`) に無い、rs-editor の Lisp のフォーム (`with-current-buffer`、`unwind-protect`、`condition-case`、`save-excursion` など) は `SCHEME_EXTRA` に足し、`scmfmt` だけが使う (エディタの字下げは、`emacs -Q --batch` の scheme-mode と同じ結果を保つため、足さない)。
- [x] 整形の道具 `scmfmt` (`cargo run -p rseditor-core --bin scmfmt -- FILE...`、実装は `core/src/scmfmt.rs`): 字下げを直し、行の終わりの空白、閉じ括弧だけの行 (前の行がコメントなら、そのまま)、空行の重なりを消す。文字列と `#| |#` の中は変えない。コメントの桁は、エディタの字下げと同じ (`;` 1 つは 40 桁)。長い行は分けない。
- [x] `--check` (直す所のあるファイルを出して、1 を返す) を付け、`npm run format:scheme` を `npm run format` に、`npm run format:scheme:check` を `npm run format:check` (`npm run check`) に入れた。
- [x] エディタの `M-x indent-region` と結果が同じことを、テストで確かめる (`core/tests/test_scmfmt.rs`)。

## Phase 20: Scheme の lint

`lisp/*.scm` と `tests/lisp/*.scm` の誤りを、動かす前に見つける道具 (Emacs の byte-compile の警告と `checkdoc` に当たる)。`npm run check` に入れる。

- [x] 定義していない名前 (変数と関数。`lisp/*.scm` の定義と、評価器の全域の名前、核が実行のときに定義する変数 (`self-insert-text`、`major-mode`) を知っている名前にする)。引数の数の違いは、まだ見ない。
- [x] 使っていない変数 (`let`、`let*`、`letrec` の束縛。`set!` だけで使った変数は、使ったものとして数える。名前が `_` で始まれば、見ない)。引数と `do` の変数は、見ない (呼び出される側の都合で、使わない引数があるため)。
- [x] 同じ名前の定義の重なり (変数と関数のぶつかりも、名前の場所が 1 つなので同じ指摘になる)。
- [x] rs-editor の Scheme に無いものを使った所: ドット対 (`(a . b)` の式。引用の中は見ない)、`cond` の `=>`、`format` の `%s`、`%S`、`%d`、`%o`、`%x`、`%X`、`%%` (旗の `-` と `0`、幅は可) 以外、ベクタ、文字 (`#\a`)。
- [x] `'()` を偽として使った所 (`(if '() ...)`、`when`、`unless` の条件に `'()` を直接書いた所だけ)。
- [x] docstring: コマンド (`define-command`) と、外から使う関数 (一番外側で定義する、名前に `--` の無い関数) の docstring が無い所、1 行目が文で終わらない所、引数が大文字で書かれていない所を見る (Emacs の `checkdoc` の決まりの一部)。
- [x] 翻訳: `npm run po:check` が、`.pot` と docstring の食い違い、PO の翻訳の無いものと `fuzzy` を見つける (Phase 18)。
- [x] 警告ごとに止める書き方: 行の中に `scmlint:ignore` と書く (コメントで)。
- [x] `npm run lint:scheme` (`scmlint FILE...`、実装は `core/src/scmlint.rs`) を `npm run lint:all` (`npm run check`) に入れた。

## Phase 21: そのほかの機能

上の Phase に無い項目。Scheme の整形 (Phase 19)、Scheme の lint (Phase 20)、ヘルプの多言語化 (Phase 18) は、それぞれの Phase で進める。

### 編集のモード

- [x] paredit: `M-x paredit-mode` (`lisp/paredit.scm`)。`(` `)` `"` `DEL` `C-d` `C-k`、`C-)` `C-}` `C-(` `C-{` (取り込む、出す)、`M-s` (splice)、`M-r` (raise)、`M-(` (wrap)。移動 (`C-M-f` `C-M-b` `C-M-u` `C-M-d` `C-M-p` `C-M-n`)、`C-u` の数引数、split (`M-S`)、join (`M-J`)、convolute (`M-?`)、splice-killing (`M-<up>` `M-<down>`)、`\` `;` `C-j` `M-d` `M-DEL` `M-"` `M-)`。字下げのし直しと `paredit-comment-dwim` は無い。
- [x] skk-mode: 日本語入力 (SKK) (`lisp/skk.scm`)。`C-\` で入れる。ローマ字でひらがな、`q` でカタカナ、`l` で英数、大文字で読みを始めて `SPC` で変換 (`x` で前の候補)、`C-j` で確定、辞書に無ければ聞いて登録する。辞書は `skk-jisyo` (`~/.skk-jisyo`) と `skk-large-jisyo` (SKK-JISYO.L。無ければ、利用者の辞書だけ)。送り仮名、全角英数 (`L`)、略語 (`/`)、読みの補完 (`TAB`)、数値変換、学習、候補の一覧、接頭辞と接尾辞 (`>`)、辞書からの削除 (`X`)、半角カナ (`C-q`)、取り消し (`C-g`) もある。skkserv と注釈の表示は無い。
- [x] markdown-mode (`lisp/markdown.scm`): `.md` `.markdown` `.mdown` を開くと入る。見出し、強調、コード、リンク、リスト、引用に色を付ける (行ごと。コードのブロックの中は見ない)。`C-c C-n` / `C-c C-p` / `C-c C-f` / `C-c C-b` / `C-c C-u` (見出しの移動)、`C-c C--` / `C-c C-=` (見出しのレベル)、`M-g i` (imenu)。表、脚注、折りたたみ、プレビューは無い。

### Org mode

- [x] org-lint: Org の文書の書き方の誤りを一覧にする (`lisp/org-lint.scm`。`M-x org-lint` で `*Org Lint*` に出し、`RET` でその行に移る)。Phase 20 (Scheme のコードの lint) とは別のもの。行を種類に分けて調べ、`tests/org-lint/run.sh` で Emacs の org-lint の結果と比べる。移したチェッカー: misplaced-heading、duplicate-custom-id、duplicate-name、duplicate-target、duplicate-footnote-definition、orphaned-affiliated-keywords、obsolete-affiliated-keywords、deprecated-export-blocks、missing-language-in-src-block、missing-backend-in-export-block、deprecated-category-setup、special-property-in-properties-drawer、obsolete-properties-drawer、invalid-effort-property、invalid-id-property、undefined-footnote-reference、unreferenced-footnote-definition、invalid-keyword-syntax、invalid-block、misplaced-planning-info、incomplete-drawer、indented-diary-sexp、quote-section、spurious-colons、invalid-custom-id-link、invalid-fuzzy-link、trailing-bracket-after-link、unclosed-brackets-in-link-description、link-to-local-file、file-application、percent-encoding-link-escape、deprecated-header-syntax、non-existent-setupfile-parameter、wrong-include-link-parameter (INCLUDE の `::` の後の検索の部分は確かめない)、obsolete-include-markup、planning-inactive、combining-keywords-with-affiliated、invalid-babel-call-block、extraneous-element-in-footnote-section、invalid-image-alignment、mismatched-planning-repeaters、non-existent-bibliography、missing-print-bibliography、incomplete-citation、item-number、LaTeX-$、beamer-frame、wrong-header-argument、empty-header-argument、invalid-coderef-link、wrong-header-value、suspicious-language-in-src-block、named-result、invalid-id-link、unknown-options-item、misspelled-export-option、invalid-macro-argument-and-template、invalid-cite-export-declaration、timestamp-syntax (計 59。Emacs の全てのチェッカー)。言語の名前、引数の値、書き出しのキーワードは `emacs -Q` から取った表を持つ。
- [x] C のシンタックスハイライト (核の Rust で字句に分け、画面 (Tauri) と TUI (ncurses) の両方に色を付ける。設計は `docs/c_highlight_design.md`)。`core/src/highlight/` が本文を字句 (コメント、コメントの区切り、`/** */`、文字列、キーワード、型、定数、プリプロセッサ、数値) に分け、`c-mode` (`.c` と `.h`) のバッファは `Buffer::token_spans` で取れる。Emacs 30 の `c-mode` の font-lock と、`tests/c-highlight/run.sh` (`npm run test:c-highlight`) で比べる。
- [x] C++ のシンタックスハイライト (`c++-mode`。`.cc` `.cpp` `.hpp` など。キーワードと型の表、生の文字列 `R"x(...)x"`、数値の区切り `1'000`。Emacs 30 の `c++-mode` と、`tests/c-highlight/run.sh` で比べる。`docs/c_highlight_design.md` の段階 2)。
- [x] C と C++ のハイライトの、宣言の名前 (関数の名前、変数の名前、型の名前、ラベル、`#define` の名前。Emacs の cc-mode の宣言の推測の、よく使う形。`core/src/highlight/decl.rs`。Emacs と `tests/c-highlight/run.sh` で比べる。`docs/c_highlight_design.md` の段階 3)。
- [x] C++ の宣言の名前の、残りの形 (演算子の関数、`typename T::x`、配列へのポインタと参照、`if` `while` `switch` の条件の中の宣言。ファイルの先頭の型の無い関数の呼び出しは、Emacs も色を付けないので同じ)。`docs/c_highlight_design.md` の 3.3。
- [x] Elisp と Scheme の色付けを、画面の CodeMirror の `StreamLanguage` から、核の `core/src/highlight/lisp.rs` に移した (Tauri と TUI の両方に色が付く。`emacs -Q --batch` との比較は `tests/lisp-highlight/`。`src/lib/lispMode.ts` と `elispKeywords.ts` は消した。`docs/c_highlight_design.md` の 3.4)。
- [x] Rust のシンタックスハイライト (`rust-mode`。`.rs`)。核の `core/src/highlight/rust.rs` が、rust-lang/rust-mode の font-lock (正規表現の並びと、先に付いた色を上書きしない決まり) を移し、Tauri と TUI の両方に色を付ける。コメント、ドキュメントのコメント、入れ子のブロックコメント、文字列、生の文字列、文字とライフタイム、キーワード、組み込みの型、`unsafe`、マクロ、属性、`fn` `struct` `enum` `mod` `use` の次の名前、`?` が、rust-mode と一致する。比較は `tests/rust-highlight/run.sh` (`npm run test:rust-highlight`。`RUST_MODE_DIR` に rust-mode の clone を指定する)。
- [x] TypeScript のシンタックスハイライト (`typescript-mode`。`.ts` `.tsx` `.mts` `.cts`)。核の `core/src/highlight/typescript.rs` が、emacs-typescript/typescript-mode の font-lock (正規表現と、括弧を読む規則。コメント、文字列、テンプレートリテラルの `${}`、正規表現のリテラル、キーワード、型、定数、`class` `interface` `type` `enum` の名前、`const` の名前、引数、関数の呼び出し、デコレータ、JSDoc) を同じ順で移し、Tauri と TUI の両方に色を付ける。比較は `tests/ts-highlight/run.sh` (`npm run test:ts-highlight`。`TS_MODE_DIR` に typescript-mode の clone を指定する。Emacs の結果は `expected/` に入れてある)。`.js` と `.jsx` は、Emacs が組み込みの `js-mode` (規則が違う) で開くので含めない。
- [x] メジャーモードの判定を、核に一本化した (`auto-mode-alist` と、1 行目の `-*- mode: ... -*-` は `lisp/files.scm`。モードラインの名前、括弧の読み方、字下げは `core/src/mode.rs` の `Buffer::mode_info`。画面は `BufferFrame.mode` で受け取り、`src/lib/modes.ts` は消した。TUI のモードラインも同じ名前 (`Lisp Interaction`、`ELisp/d`、`Text` など) を出す)。
- [x] TUI の字句の色を、256 色の端末で、Emacs に近い色にする。

### 作りと画面

- [x] 画面 (Tauri) でも、`*Messages*` バッファでメッセージの記録を見られる (`src-tauri/src/session.rs`)。

### バッチモードの Emacs との違い (レビューから)

- [x] キーボードマクロを `C-g` で止める: `execute-kbd-macro` の回数 0 (と負の数) は、失敗するまで繰り返す。繰り返している間に `C-g` を押すと、止める (画面のアプリは、`session_input` が `C-g` を旗で知らせる。ターミナルのアプリは、`Screen::interrupted` で待たずに確かめる)。
- [x] 引数の数の違いを、`wrong-number-of-arguments` (データは手続きと個数) にする (`Error::wrong_number_of_arguments`。`tests/batch/cases/76-wrong-number`)。手続きごとの手書きのメッセージ (`expects 1 or 2 arguments`) は、種類が `error` のまま。
- [x] `list-ref` と `regexp-match` の範囲外を、`args-out-of-range` にする (データは対象と位置)。
- [x] ロックの `lock().unwrap()` を、panic のあとでも続けられるようにする (`scheme/src/sync.rs` の `LockExt::lock_recover`)。評価の panic で poisoned になったロックで、以後のキーが全て失敗することは無くなった。

### 完了済み

- [x] エラーを、種類とデータを持つ型にする (`scheme/src/error.rs`)。`signal`、`define-error`、`user-error`、`condition-case` が受ける条件 (`error-conditions`)。`(error "End of buffer")` などが、文の書き出しで種類を変えない。
- [x] `string-match` の結果を、バッファごとでなく 1 つにする。`string-match` の負の START を、文字列の終わりから数える。
- [x] ERT (Emacs Lisp のテストの仕組み) と同じことを Scheme でできるようにする (`ert-deftest`, `should`, `should-not`)。
- [x] Org mode (`lisp/org.scm`)。
- [x] ミニバッファを `C-g` で抜ける。
- [x] Rust のテストのファイル名を `test_<対象>.rs` にそろえる (`core/tests/test_evaluator_edge_cases.rs`, `src-tauri/tests/test_integration.rs` に改名)。
- [x] ツリーの右クリック (ディレクトリを、プロジェクトルートに設定)。初期設定ファイルの `project-tree-default-root` (ツリーを出すときの根)。
- [x] 画面のメニューと右クリックの文字の多言語化 (`src/lib/i18n.ts`。日本語と英語)。タブの右クリック (タブを開く、ファイル名をコピー)、ツリーのファイルの右クリック (ファイルを開く)。
- [x] 下のターミナルのタブ (「+」で足し、「×」で閉じる。タブごとにシェルを 1 つ動かす)。
- [x] エディタの下のターミナル (rs-pty の疑似端末と xterm.js。「≡」のメニューで出し入れ、`C-x o` で戻る、高さをドラッグで変える、表示と高さを覚える)

## 残りの未実装と実装計画

上の Phase に無い `[ ]` は、この節にまとめる。完了した項目は `[x]` にして、該当の Phase へ移す。
大きさの目安は、小が 1 コミット、中が数コミット、大が Phase 単位。

### 進め方

1. 段階 1 (小): 編集の小さいコマンドと、受けるだけでよい起動の引数。
2. 段階 2 (中): 設定の保存、ファイルを探すコマンド、ツリーの git の色、綴り。
3. 段階 3 (大): 後ろで動かす仕組み、端末と外のツール、作りの分割。
4. 待ちのものは、段階に入れない。

各項目は、次の順で実装する。

1. `emacs -Q --batch` で、Emacs の動きを確かめる。
2. Lisp (`lisp/*.scm`) で書き、Lisp で書けない所だけを核 (`core/`) に足す。
3. 試験を足す (結果を比べられるものは `tests/batch/cases/`、ほかは `core/tests/`、`tui/tests/`、`tests/frontend/`)。
4. docstring を英語で書き、`po/ja.po` を訳す。画面で確かめる項目は `docs/integration_test.md` に足す。
5. `npm run check` と `npm run coverage` を通す。

### 段階 1: 小さいもの

- [x] `C-x 8 e e` の絵文字 (emoji)、`ibuffer` の `P` と `ibuffer-formats`、印を付けるコマンド、`C-RET`、`C-x %`、`open-junk-file`、`point-undo` / `point-redo` (`F7` / `S-F7`)、`goto-last-change`、`bm-*`、`occur-by-moccur`、選ぶメニュー。

### 段階 2: 中くらいのもの

- [x] ffap (`find-file-at-point`、`find-file-at-point-goto-line`、`dired-at-point`)、`which-function-mode`、`man` / `woman`、`info-lookup-symbol`、`info-apropos`、`hyperspec-lookup`、cscope、始めの画面、SKK の送り仮名、全角英数、略語、補完、数値変換、学習、`M-x customize` と `custom-file`、プロジェクトのツリーの git の色。
- [ ] 自動更新 (Tauri の updater プラグイン): アプリとリリースのワークフローは実装済み。署名の鍵も登録済み。残りは、署名付きの版を 2 つ続けて出して、入れ替わることを確かめること (手順は `docs/release.md`)。
- [x] 「≡」のメニューの「更新を確認」。1 日 1 回の間隔と、閉じた版かどうかを無視して、今すぐ調べ直す。
- [x] シンタックスハイライトの字句は、変わったときだけ画面に送る。
- [x] シンタックスハイライトの、再解析の効率化 (段階 4、`docs/c_highlight_design.md` の 3.11)。本文を書き換えても、変わった所より手前は読み直さない (3.5 MB の C で、末尾への 1 文字の編集が 84 ms から 13 ms に縮んだ)。全ての言語に対応済み。構文 (コメント・文字列など) は、どの言語も、変わった所より手前は読み直さない。宣言の名前 (C と C++) も同じ形にした。正規表現の規則を当てる言語 (設定ファイル、CSS、Rust、JavaScript と JSON、TypeScript、HTML) は、ウィンドウが見せている範囲 (と前後の 20 行) だけに規則を当てる (100 万文字の JavaScript で、1 文字の編集が 50 ms から 12 ms に縮んだ)。画面には、見えている行の字句だけを送る。
- [x] 画面の表示を、CodeMirror から、核が作る見えている行を描くだけのもの (`src/components/ScreenView.tsx`) に替えた。どこから表示するか、折り返し、字句の色、リージョン、括弧の強調 (`core/src/paren.rs`)、矩形の領域、行の印、`diff-hl-mode` の印、隠すこと (`outline-flag-region`) は、全て核が決める (TUI と共通の `core/src/view.rs`)。本文の全体は、文書のビューアが頼んだバッファだけを送る。
- [ ] 自前の表示を、画面のアプリ (`npm run tauri:dev`) で確かめる。
  - 色分け、`highlight-regexp`、括弧の強調 (`show-paren-mode`)、行番号 (`display-line-numbers-mode`)、`hl-line-mode`。
  - 矩形の領域 (`C-x SPC`)、`*grep*` の行の印 `=>`、`diff-hl-mode` の印、目印 (`bm-toggle`)。
  - org の開け閉め、文書のビューア (本文の更新)、`*Completions*` の候補のクリック、`*Help*` のリンク。
  - `C-v`、`M-v`、`C-l`、ホイール、ダブルクリックとトリプルクリック、ドラッグ、`S-<right>` のリージョン。
  - 日本語の入力 (Mozc の確定)、カーソルの点滅、`C-u` のエコー、`C-x u` が続けて打った文字をまとめて戻すこと。
  - `text-scale-adjust`、`truncate-lines`、`whitespace-mode`、複数のウィンドウとフレーム。
- [x] 自前の表示で、制御文字 (`^A` など) に色 (Emacs の `escape-glyph`) を付ける。
- [x] 自前の表示で、`visual-line-mode` は、語の切れ目で折り返す。

### 段階 3: 大きいもの

#### 起動の引数

- [x] `--daemon`、`--bg-daemon[=NAME]`、`--fg-daemon[=NAME]`: ウィンドウを出さずに、後ろで動かす。動いている rs-editor でファイルを開くには、`rseditor --client ファイル` (Emacs の `emacsclient`) を使う (`core/src/server.rs`、`core/src/client.rs`、`lisp/server.scm`)。Emacs と違い、起動には X か Wayland のディスプレイが要る。クライアントの端末にフレームを出す `-t` は無い。TCP のソケット (`server-use-tcp`) と Windows には対応しない。
- [x] `--no-window-system`、`-nw`: ウィンドウを出さずに、端末の中で動かす。ターミナルのアプリ (`tui/`) を `rseditor` に組み込んで使う。WebKit などのライブラリは `-nw` でも要るので、GUI の無い環境では `rseditor-tui` を使う。Windows では使えない (エラーにする)。
- [x] `--display DISPLAY`、`-d DISPLAY`: ウィンドウを出す X のディスプレイを変える (ターミナルのアプリは、受けて何もしない)。
- [x] `--terminal DEVICE`、`-t DEVICE`: 端末の装置を変える (`-nw` も兼ねる)。
- [x] `--version`: 名前、版、著作権を出して終える。`--help`: 使える引数の一覧を出して終える。
- [x] `--no-x-resources`: 受けて何もしない (X のリソースは読まない)。
- [x] Emacs の作り方のための引数。`--no-loadup` / `-nl`、`--no-build-details`、`--module-assertions`、`--dump-file` は、受けて何もしない。`--fingerprint` は版を出して終える。`--seccomp` は受けて、システムコールを制限しないことを `*Warnings*` に出す (バッチモードではエラー)。

#### 外のツールと大きなモード

- [x] `M-x shell`: Emacs と同じく、`*shell*` バッファでシェルを動かす (`lisp/shell.scm`、`core/src/process.rs`)。端末の画面を使うプログラム (`vim`、`top`) は下のターミナルで動かす。色の表示、Tab の補完 (シェル側)、`M-&` などの非同期のシェルコマンドは無い。
- [x] `M-x eshell`: `*eshell*` バッファで動くシェル (`lisp/eshell.scm`)。行を自分で解析し、組み込みのコマンド、Lisp の式と関数、パイプ、リダイレクト (バッファを含む)、`;` `&&` `||`、`for` `if` `unless` `while` `until`、`$VAR` `$?` `$_` `$1` `${...}` `$(...)`、グロブ (`**/` を含む)、別名、環境変数、履歴の展開と検索と保存、Tab の補完を使える。違い: TRAMP の遠隔のパスは無い。画面を使うコマンド (`top` など) は `M-x term` で動かす (eshell の中では動かない)。`&` のバックグラウンド実行、グロブの述語と修飾子、`ls` `cp` などの Lisp 版の組み込みは無い (外部のコマンドを使う)。行の編集を分ける `if` などの条件は `{コマンド}` か `(式)`。外部のコマンドは 1 つのバッファで 1 行ずつ動く。
- [x] `M-x term`: `*terminal*` バッファの端末エミュレータ (`lisp/term.scm`、`core/src/term.rs`)。`vim` や `top` などの全画面のプログラムが動く。char mode と line mode を `C-c C-k` / `C-c C-j` で切り替える。色は前景と背景の 256 色で、太字、下線、反転も出る。違い: 真の色は近い 256 色にし、8 色の端末では 8 色にする。斜体、点滅、薄い字は出ない。マウスはプログラムに送らない。`ansi-term`、`serial-term`、`term` の中のディレクトリの追従は無い。
- [x] 綴り: `M-$` (ispell-word)、`ispell`、`ispell-region`、`ispell-buffer`、`ispell-change-dictionary`、`flyspell-mode`、`flyspell-prog-mode` (`lisp/ispell.scm`。`aspell`、`ispell`、`hunspell` のどれかを使う)。`flyspell-mode` は、入力が 1 秒止まるたびに新しい語を確かめる (Emacs は語を打ち終えるたび)。
- [x] `M-x calc` / `C-x * *` (`lisp/calc.scm`): RPN のスタックと式の入力 (`'`)、`M-x quick-calc` (`C-x * q`)。数の計算は Rust の `calc-eval` (`scheme/src/calc.rs`。整数は桁の制限なし、小数は 12 桁、角度は度)。分数 (`1:3`、`m f`、`c f`、`c F`)、変数のある式の整理、微分 (`a d`)、展開 (`a x`)、単位の変換 (`u c`、`u s`、`u t`)、ベクトル (`v p`、`v u`、`|`、`u +` など)、軌跡 (`t d`) もある。違い: 項の順と式の整理は Emacs と同じでない所がある。積分、方程式を解くこと、行列、複素数は無い。
- [x] `M-x calendar` (`lisp/calendar.scm`): 3 か月の表示、日、週、月、年の移動、日付への移動、年の中の日数、リージョンの日数。祝日、日記、ほかの暦は無い。
- [x] `M-x compose-mail` / `C-x m` (`lisp/message.scm`): 下書きを `sendmail-program` で送る (`C-c C-c`)。受信、添付、SMTP は無い。
- [x] `M-x eww` と `M-s M-w` (eww-search-words。`lisp/eww.scm`): ページを `curl` で取り、テキストにして出す (`scheme/src/html.rs`)。リンク、戻る、進む、検索を使える。画像 (画面のアプリだけ) とフォーム (`RET` で入力と選択と送信、`C-c C-c` で送信) もある。違い: 画像は決まった行の数 (`shr-image-rows`) に収め、取得は `shr-max-images` 枚まで。`textarea` はミニバッファの 1 行で入れる。クッキー、ブックマーク、ダウンロード、パスワードとファイルの欄の入力は無い。取得の間は操作を待つ。
- [x] フレームを OS の別ウィンドウで開く (画面のアプリ。ターミナルは 1 度に 1 つのフレームを出す)。

#### 作りと画面の拡張

- [x] Scheme のインタプリタを独立させる: クレート `scheme/` (`rseditor-scheme`)。エディタの操作は `Host` の trait に頼む。核につなぐ `editor_host.rs` と `loadup.rs` は `core/src/scheme/` に置く。
- [x] エディタの左の余白に、最後のコミットから変わった行の印を出す (`lisp/diff-hl.scm`。GNU ELPA の diff-hl に当たる。画面のアプリだけ)。`C-x v ]` / `C-x v [` で、変わった所へ移る。
- [x] AI エージェントとの連携。(1) `auto-revert-mode` (済み): エージェントが書き換えたファイルを読み直す。(2) (済み) 下のターミナルか `M-x term` で `claude` を動かし、リージョン、ファイルのパス、エラーの行をそこへ送る (`M-x agent-terminal-send-dwim`、`agent-terminal-send-file`)。(3) (済み) rs-editor を MCP サーバにする (`M-x mcp-server-start` と `rseditor --mcp`。`open_file`、`get_buffers`、`get_selection` だけで、`eval` は公開しない。Claude Code の IDE の仕組みには合わせていない)。(4) ACP のクライアントにして、チャットのバッファを持つ (下の「ACP のクライアント」)。
- [x] ドット対 (`(a . b)`)。`cons` の第 2 引数は何でもよい。`car`、`cdr`、`assoc`、`append`、`completing-read`、可変長の引数、`syntax-rules` で使える。エディタが用意する連想リスト (`auto-mode-alist` など) は、`(キー 値)` の形のまま。
- [x] コメント: `#| |#` (入れ子も) と `#;` を読む。`M-x comment-region`、`uncomment-region`。`M-;` と `fill-paragraph` は、`#| |#` に対応していない。
- [x] `load`、初期設定ファイル、`--batch -l` のエラーに、ファイルと行番号を付ける (失敗した一番外側の式が始まる行)。`eval-buffer` と `M-:` のエラーには付けない。
- [ ] w3m のように、Web のページをエディタの中で見る機能を、Tauri の webview で作れるか検討する。

Web のページの表示は、調査の結果で仕様を決める。

#### ACP のクライアント

[Agent Client Protocol](https://agentclientprotocol.com/) (ACP) のバージョン 1 で、エージェントとエディタの中でやり取りする。通信は `core/src/acp.rs`、画面は `lisp/agent-shell.scm`、使い方は `docs/agent.md`。

クライアントの機能として、ファイルの読み書き (`fs/read_text_file`、`fs/write_text_file`) を申告する。Claude のアダプタ (`claude-agent-acp`) は、ファイルを直接読み書きする。

- [x] 通信、応答と思考の表示、計画の表示
- [x] 中断、ツールの呼び出しと差分の表示
- [x] 許可の問いへの回答、モードの切り替え
- [x] リージョンをファイルと行番号付きで入力に入れる
- [x] Gemini CLI (`gemini --acp`) で動作を確かめる (0.66.0)。新しいファイルを作るときの CLI の不具合には、無いファイルを空の内容として返して対応する。
- [x] エラーの行を、プロンプトに添えて送る (`M-x agent-shell-send-dwim`)。
- [x] 認証の要るエージェントへの `authenticate`
- [x] スラッシュコマンドの補完
- [x] 差分を `diff-mode` の色で表示する。
- [x] `fs/read_text_file` と `fs/write_text_file`。書き込みはセッションのディレクトリの中に限る。

##### agent-shell の移植

画面の操作を [agent-shell](https://github.com/xenodium/agent-shell) と同じにするため、agent-shell を Scheme に移す。通信は `acp.el` の代わりに `core/src/acp.rs` が受け持つ。移植元の版は次のとおり。いずれも GPL で、移したファイルには元の著作権表示を残す。

| 移植元 | 版 | commit | 日付 |
| --- | --- | --- | --- |
| agent-shell | 1.1.12 | `db128b23482e2cd686a0ae2f2d10cfeccecfefaa` | 2026-12-29 |
| shell-maker | 0.98.5 | `6745635b4f5e62c3fe07a0f09b8dd4d92b79839d` | 2026-11-24 |
| acp.el | 0.21.1 | `d88257acea098a4777366a42c177a27f0b2ca103` | 2026-12-11 |

- [x] 入力と送信、割り込み、処理中の入力の順番待ち
- [x] 許可を聞く枠
- [x] ツールの呼び出しと思考の折りたたみ
- [x] 続いたツールと思考をまとめる見出し、始めの案内の表示
- [x] `help` の指示、始めの案内のお知らせ
- [x] 複数のエージェントの同時の実行
- [x] 見出しとボタンの色分け (状態ごとの face)
- [x] モデル、思考の深さ、設定の項目の表示と切り替え
- [x] コンテキストの使用量と費用の表示
- [x] 契約プランの利用枠 (5 時間と週の上限) の表示
- [x] 作業中を示す動く表示
- [x] diff の表示、Markdown の表示、viewport、各エージェントの設定

ACP のバージョン 2 には対応しない。

### 待ち

- [ ] `typedoc` が `minimatch` の修正版 (11.0.8 以降) に対応したら更新する (Dependabot のアラート #41、#37 は、許容できるリスクとして閉じた)。`typedoc` 0.28.20 は `minimatch` 10 系の `matchOne` を使うので、`overrides` で 11 系にすると、ドキュメントの生成が失敗する。
- [ ] `ncurses` の Dependabot のアラート #22 (中。初期化していないメモリが読める)。修正版のある版が出たら `tui/Cargo.toml` を更新する。

### 予定を決めていない、外部のパッケージの機能

`.emacs.el` の表の次の関数は、Emacs の外部のパッケージのもの。

- anything、helm、direx、speedbar、yasnippet、auto-complete
- w3m、iman、navi2ch、evernote、sdcv、pomodoro
- `default-browser-or-vlc-choice`、`resize-frame-interactively`、`se/make-summary-buffer`

# TODO: Emacs 相当機能の実装手順

このファイルは、rseditor を Emacs ライクなエディタに近づけるための実装ステップをまとめたもの。
`.claude/CLAUDE.md` に記載の TODO (演算子追加、制御構文など Scheme インタプリタ側) とは別に、
**エディタ UI / キーバインド側**の作業をフェーズ分けして記載する。

## 現状整理

- Phase 1 から Phase 13 までと、Phase 15 の必須の項目は実装した ([x])。Phase 13 は全て完了。Phase 12 は、実装したコマンドの、Emacs 30 と違うところ。
- エディタは CodeMirror 6 (Phase 8)。Phase 1 から Phase 7 の、`<textarea>` と `prefixKeymap.ts`、`emacsKeymap.ts` などの記述は、当時のもの
  (今は `src/components/CodeEditor.tsx` と `src/lib/emacs.ts`)。
- まだ無い Emacs の標準機能は、Phase 14 に並べた。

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
      評価は Rust で行い、エディタの操作は、画面に頼んで返事を待つ (`core/src/scheme/host.rs` と `src/lib/lisp.ts`)。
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
- [ ] `C-x r t` (string-rectangle): Emacs は、入力しているあいだ、置き換えた結果を見せる (`rectangle-preview`)。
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
      Emacs と違い、`C-r` と `d` で見せたバッファでは、`view-mode` に入らない (Emacs の `enable-recursive-minibuffers` が `nil` のときと同じ)。`d` の出力は、`diff -u` のままで、`diff-mode` は無い。
- [x] 自動保存: Emacs は、300 回キーを押すごとにも保存する (`auto-save-interval`)。今は、書き換えが 30 秒止まったときだけ。
- [x] ターミナルのアプリも、入力が 30 秒止まったときに自動保存する (`Screen::wait_key`)。
      バッファを消すときと、Emacs を終えるときの扱い (`delete-auto-save-files`) も、まだ。
- [x] バックアップ: 前の版のファイルを、そのまま `名前~` にする (Emacs の `backup-by-copying` が `nil` のときと同じ結果)。シンボリックリンクは、指す先のファイルの隣に作る。
      Emacs は名前を変えるが、ハードリンクを作ってから、原子的な書き込みで置き換える (ファイルが無くなる瞬間を作らない)。リンクを作れなければ、写す。
- [x] `recover-this-file`: 2 つのファイルの一覧を `*Directory*` に見せて、`yes`、`no`、`diff` (違いを見る)、`help` を聞く。
- [x] `C-x d` (dired): dired の中のキー (`RET`、`^`、`g`、`m`、`d` など) と、読み込み専用 (`tests/batch/cases/74-dired-marks`、`75-dired-visit`)。
- [ ] dired の残りの実装計画 (Emacs と違うところは、Emacs と同じにするか、未実装として残す。上から順に着手する):
  Emacs と違うところは、Emacs と同じにするか、未実装としてここに残す。上から順に着手する。
  1. [x] wdired: ファイル名の外を読み込み専用にする (Emacs は `Text is read-only`)。`tests/batch/cases/89` で Emacs と比べた。
     - core: バッファに、読み込み専用の範囲 (粘り `front-sticky` と `rear-nonsticky`、行の最初の変更の後から効く遅延つき) を持たせた。
     - Lisp: `put-text-property`、`remove-text-properties`、`get-text-property` (`read-only` だけ)、`put-read-only-text`、`set-inhibit-read-only`。
     - `kill-region` は、Emacs と同じく、文字を kill-ring に写してから `Text is read-only: #<buffer 名前>` を知らせる。
  2. [x] view-mode: `s`、`r`、`m`、`'`、`h`、`=`、`.`、`@`、`x`、`%`、数字、`d`、`u`、`o`、`c`、`C`、`E` を足し、`g` と `%` を Emacs と同じにした (`tests/batch/cases/90`)。
     - 未実装: `RET`、`y`、`d`、`u` は、窓ではなく点を動かす (窓だけを動かす `scroll-up-line` が無い)。`z`、`w`、`F`、`Q` も無い。
  3. [ ] `I`、`N`: Emacs は、`I` が Info のモードで 1 つの節を出し (`n`、`p`、`u` でたどる)、`N` が `man` を非同期で動かす (コマンドを問う)。
     rs は、`I` が `info` の出力の全てを `*info*` に出し、`N` が `man` を同期で動かして `*Man 名前*` に出す。Info の節のモードが無いので、未実装として残す。
  4. [x] `A`: `*xref*` を、Emacs と同じ形 (ファイルごとの見出しと `行:本文`) にした (`tests/batch/cases/91`)。
  5. [x] `$`、`M-$`: Emacs は文字を消さず、`invisible` の属性を付ける。rs も同じ (`tests/batch/cases/128`)。
     端末は、見えない範囲 (core の `Buffer` が持つ) を描かず、隠した所に `...` を出す。`next-line` は、隠れた改行でつながった行を 1 行として動く (`tests/batch/cases/127`)。
     未実装: 隠した所のカーソルの置き場所の細かい点 (Emacs は画面で確かめる)。長い見出しの行 (80 桁より長い) からの `n` の終わりの位置は、Emacs と違うことがある。
  6. [ ] `C-x 5 d`: フレームが入るまで、`C-x 4 d` と同じ (Emacs と違う点として残す)。
  7. [ ] 開始行の `available`: Emacs 30 は `dired-free-space` が `first` で、`total used in directory N available M` を出す
     (バッチでは `total` の行が出ないので、比べられない)。`file-system-info` (statvfs) が無いので、未実装として残す。
  8. [ ] `B`: バイトコンパイラは無いので、構文を調べるだけ (Emacs と違う点として残す)。
  9. [x] `M-s a C-s`: Emacs を端末で動かして、ファイルの切り替えの順と `wrapped` の出し方を確かめ、同じにした (`tui/tests/test_multi_isearch.rs`)。
     一致が無くなると `[repeat for next buffer]`、次の `C-s` で一致のあるファイルへ移り、最後のファイルの後は `[end of multi]` を出してから先頭に戻る。`DEL` は前のファイルに戻る。
  10. [ ] `V` (run-mail)、`C-t` (image-dired): このエディタにメールと画像が入るまで、未実装。
- [ ] dired: Emacs 30 は、始めの行に空きの量 (`available`) を出す。今は出さない。
- [x] dired の `v` (dired-view-file): `lisp/view.scm` の view-mode で開く (`SPC`、`DEL`、`q`、`e`)。Emacs の view-mode にある `s`、`r` (検索の別名)、`m`、`'` (しおり)、`h` は無い。`RET` と `y` は、Emacs は窓を 1 行送るが、ここは点を 1 行動かす。
- [x] dired の `s` (並べ替え)、`M`、`G`、`O`、`T` (属性を変える)、`S`、`H`、`Y` (リンク)、`!`、`X`、`&` (シェルのコマンド)、`=` (diff)、`y` (ファイルの種類)、`* N`、`* c`、`% g` (`lisp/dired-aux.scm`。`tests/batch/cases/77-dired-aux`、`tui/tests/test_dired_aux.rs`)。違い: `&` は終わるまで待つ。`!` の末尾の `;` と `&` は、特別に扱わない。
- [x] dired の残り: サブディレクトリ (`i`、`$`、`M-$`、`C-M-n` など)、詳細を隠す (`(`)、`Z`、`c` (圧縮)、`A`、`Q` (中身の検索と置換)、`B`、`L`、`I`、`N`、`P`、`E`、`W`、`a`、`.`、`% C` など (正規表現で名前を変える)、`C-/` (dired-undo)、wdired (`C-x C-q`)。`tests/batch/cases/78` から `82` で Emacs と比べた。
- [ ] dired の `B` (dired-do-byte-compile): バイトコンパイラは無いので、Scheme のファイルを読んで構文のエラーを知らせるだけ。
- [ ] dired の `I`、`N`: `info`、`man` の出力を、読み込み専用のバッファに出す (Emacs は Info、Man のモード)。
- [x] dired の `: d` / `: e` / `: s` / `: v` (epa。`gpg` を動かす)、`M-s a C-s`、`M-s f C-s`、`C-x 5 d` (フレームは無いので `C-x 4 d` と同じ)、`h`。
- [ ] dired の `V` (run-mail)、`C-t` (image-dired): メールと画像のサムネイルは、無い。
- [x] dired の `i` の前置引数 (サブディレクトリごとの `ls` のスイッチ。`tests/batch/cases/86`)。
- [x] wdired の権限の編集 (`wdired-allow-to-change-permissions`。`tests/batch/cases/85`)。
- [x] wdired: ファイル名の外を読み込み専用にすること (Emacs は `Text is read-only`。`tests/batch/cases/89`)。
- [ ] dired の `$`、`M-$` は、GUI だけで隠れる (TUI とバッチでは見た目が変わらない)。
- [x] dired の `l` (dired-do-redisplay): 印を付けた行 (無ければ今の行) だけを読み直す (`tests/batch/cases/88`)。
- [x] `default-directory`: 今のバッファの値 (dired と、ファイルを訪れたバッファはそのディレクトリ。それ以外は起動したディレクトリ) を読め、相対パスはそこから読む (`tests/batch/cases/101`)。Emacs と違い、`setq` や `cd` で変えることと、バッファごとに別の値を持つこと (ディレクトリを訪れない `*scratch*` など) は無い。
- [x] `window-list`、`next-window`: Emacs と同じく、選んだウィンドウ (か引数 WINDOW) から巡る順に並べる (`tests/batch/cases/94`)。画面の順は `window-screen-list`。
- [x] `quit-window`: ウィンドウに前に出していたバッファに戻す (`tests/batch/cases/102`)。`display-buffer` が分けて作ったウィンドウは、消す。Emacs と違い、隠したバッファを `buffer-list` の最後に回すことと、`quit-restore` で元のウィンドウの設定に戻すことは無い。
- [x] isearch の `M-p`、`M-n`: Emacs (`search-ring-update` が `nil`) と同じく、履歴の文字を、ミニバッファで直させる (`tests/batch/cases/59-isearch-edit`)。
- [x] ミニバッファの `M-n`: Emacs は、履歴の先で、既定の値 (`C-x C-f` なら今のファイルの名前など) を出す。今は出さない。
- [ ] `M-x grep`: Emacs は、grep のコマンドの行 (`grep --color=auto -nH --null -e`) を聞き、外の grep を動かす。今は、正規表現とディレクトリを聞き、      エディタが、ディレクトリの下を深くまで探す (`rgrep` に近い)。正規表現は Rust の regex の書き方。大文字が無ければ、大文字と小文字を区別しない
      (Emacs の `rgrep` の `case-fold-search` と同じ)。`.` で始まるディレクトリ、`node_modules`、`target` と、文字のファイルでないものは、探さない。
      何も打たずに `RET` を押すと、リージョンかカーソルの所の言葉を、文字どおりに探す (`rgrep`、`lgrep`、`zrgrep`、`find-grep` も)。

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
- [ ] `C-x 8 RET` は、Unicode の名前 (大文字と小文字は問わない) でも入れられる (`char-from-name`。`tests/batch/cases/97`)。Emacs の、名前の補完は無い。`C-x 8` の表 (`é`、`ö`、`«` など 240 個) は、`tests/batch/cases/114` で全部を比べた。`C-x 8 e` の絵文字は、未実装。割り当ての無いキーは、Emacs と同じく警告音 (ベル) も鳴らす (`tests/batch/cases/115`)。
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
- [ ] キーの無いコマンド: `align` (規則の表 `align-rules-list` が要る)、`whitespace-mode` (`center-line`、`center-region`、`center-paragraph` は完了。`tests/batch/cases/95`) (ほかの `sort-lines` などは完了)。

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
- [x] isearch の、合った所の全てを強調する (`isearch-lazy-highlight`) と、合った数を出す (`isearch-lazy-count`。既定は出さない)。Emacs と違い、今の一致は別の色にせず、dired のファイル名だけの検索では、ファイル名の外も強調する。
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
      ほかのプロセスの錠があれば `(s, q, p, ?)` を聞く (`core/src/filelock.rs`、`tests/batch/cases/140`)。錠は Unix だけ。Emacs と違い、`lock-file-name-transforms` と `lock-file`、`unlock-file` は無く、`C-/` で書き換える前に戻しても、錠は保存するまで残る。
- [x] `recover-session` (前のセッションの自動保存から、まとめて読み直す) と `recover-file`。一覧は `~/.rseditor.d/auto-save-list/.saves-PID-HOST~` で、正常に終えると消える。
      Emacs と違い、ファイルを訪れていないバッファは自動保存しないので、一覧に無い。一覧の dired に、説明の行は足さない。
- [x] `recentf-mode`、`recentf-open`、`recentf-open-files` (最近のファイル。`lisp/recentf.scm`。一覧は `~/.rseditor.d/recentf`)。Emacs と違い、`kill-emacs-hook` が無いので一覧は変わるたびに書き、`recentf-exclude` などの設定と、メニューの「Open Recent」は無い。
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
- [ ] `ibuffer` の残り: 保存の永続化、`H` `C-x 5 RET` (フレームが必要)、`P` (印刷が必要)、`M-s a C-s` `M-s a C-M-s` (複数バッファの isearch)、`C-t`、`ibuffer-formats` の変更 (`` ` `` での切り替えは済み。`tests/batch/cases/129`)。Mode の列は、Emacs のバッチでは空になるため、比べていない。
- [ ] `ibuffer` の Emacs と違う点:
  - モードの派生関係は `lisp/subr.scm` の `derived-mode-parents` の表で持つ (`define-derived-mode` は無いので、利用者が足したモードは表に加える必要がある)。
  - `/ M` は 1 つのモードだけを読む (Emacs はコンマで区切って複数を読む)。
  - `emacs-lock-mode` はロックと解除だけで、`exit` `kill` の片方だけのロックと、`emacs-lock-unlockable-modes` による自動の解除は無い。ロックはバッファの名前で覚える。
  - `W` の終わりのメッセージは、実際の件数を出す (Emacs は 1 件を処理しても `evaluated in 0 buffers`)。
  - `=` の `*Ibuffer Diff*` は `diff-mode` にならない (色が付かず、差分の箇所への移動も無い)。バッファの中身は一時ファイルを使わずに `diff` の標準入力へ渡すので、先頭のコマンドの行の表示も違う。
  - `!` `F` で作った一時ファイルは、コマンドの後に消す (Emacs は残す)。
  - `RET` で、一意に決まる前方一致を補完しない (`j` などのミニバッファの入力)。
- [x] `C-x 4 4` (other-window-prefix) と `C-x 4 1` (same-window-prefix)。次のコマンドが出すバッファ (`switch-to-buffer`、`find-file`、`display-buffer` など) を、新しいウィンドウか選んだウィンドウに出す。
- [x] `C-x ^` / `C-x {` / `C-x }` / `C-x -` / `C-x +` (enlarge-window, shrink-window-horizontally, enlarge-window-horizontally,
      shrink-window-if-larger-than-buffer, balance-windows): ウィンドウの大きさ。
- [x] `C-M-S-v` (scroll-other-window-down、`M-<prior>` も) / `C-M-S-l`: キーを割り当てる。
- [x] `C-x w d` (toggle-window-dedicated)、`winner-mode` (`C-c <left>` / `C-c <right>`。`lisp/winner.scm`)、`windmove` (`windmove-default-keybindings` で `S-<矢印>`。`lisp/windmove.scm`)。
      違い: windmove の基準の位置は、ポイントの位置でなく窓の上端か左端。winner は、窓の変化に、コマンドの後で前のコマンドの後と比べて気付く
      (Emacs は描き直すとき。バッチではどちらも気付かない)。ミニバッファを開いたときには覚えない。消したバッファの窓は、消さずに今のバッファを出す。
      `display-buffer` は、ウィンドウが 2 つ以上あれば分けずに使う (Emacs は、大きい窓なら分けることがある)。
- [ ] `C-x 5 ...` (フレーム)。
- [x] `C-x t ...` (タブ): `tab-new` (2)、`tab-close` (0)、`tab-close-other` (1)、`tab-next` (o)、`tab-previous` (O)、`tab-switch` (RET)、`tab-rename` (r)、`tab-move` (m)。`lisp/tab-bar.scm`。画面 (Tauri) はタブの行を出す。ターミナルは出さない。
- [x] タブ: `tab-undo` (u)、`tab-duplicate` (n)、`tab-new-to` (N)、`tab-move-to` (M)、`switch-to-buffer-other-tab` (b)、`find-file-other-tab` (f)、`find-file-read-only-other-tab` (C-r)、`dired-other-tab` (d)。
- [ ] タブ: `tab-detach`、`tab-group`、`other-tab-prefix` (t)、`project-other-tab-command` (p)。`tab-close` のあとに選ぶタブは、Emacs では直前に使っていたタブ、ここでは次のタブ。
- [x] タブの行を常に出す (タブが 1 つでも出す)。タブの閉じるボタン (「×」)。初めての起動では、サイドバーのツリーとタブの行を出さない (「≡」のメニューで出す)。
- [ ] ターミナルのアプリ (`tui/`) の、タブの行とプロジェクトのツリー。
- [x] タブのドラッグでの並べ替え (`tab-bar-move-tab-to`)。タブの行の右端の「≡」メニュー (新しいタブ、プロジェクトツリー表示、タブ表示、〜について。表示はチェックで切り替えて、覚える)。

### 前置引数とキーボードマクロ

- [x] `C-x C-k ...` (kmacro): マクロの環 (`C-x C-k C-n` / `C-p` / `C-t` / `C-d` / `C-l` / `C-v`)、数え上げ (`C-x C-k C-c` / `C-a` / `C-f`)、キーに割り当てる (`C-x C-k b`)。
- [x] マクロを直す: `C-x C-k e` (`edit-kbd-macro`)、`C-x C-k RET` (`kmacro-edit-macro`) が `*Edit Macro*` に最後のマクロのキーを文で出し、`C-c C-c` で確定する (名前のあるマクロと、キーの番号の指定は無い。`C-x C-k e` は、前は `kmacro-end-and-call-macro` だったが、Emacs に合わせた。同じ動きは `C-x e`)。
- [x] マクロを 1 つずつ動かす: `C-x C-k SPC` (`kmacro-step-edit-macro`) が、コマンドごとに聞く (SPC と `y` で実行、`n` で飛ばす、`!` で残りを全部、`q` と `C-g` で止める。Emacs のように、途中で直すことはできない)。
- [ ] kmacro の残り: `C-u C-x q` の再帰編集 (入れ子のコマンドループが無いので、できない)。
- [x] `C-x C-k r` (apply-macro-to-region-lines: 行ごとに `C-a`、マクロ、`C-n` を打つ。行が増えたり減ったりするマクロでは、Emacs とずれる)、`C-x q` (kbd-macro-query: マクロの途中で聞く。`y` と SPC で続け、ほかのキーでマクロを止める。Emacs の `n` / DEL (その回だけ飛ばす) は、止める)。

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
- [ ] `M-X` (execute-extended-command-for-buffer) は、モードに合うコマンドだけを出す。
- [x] `C-u M-x` などの、前置引数を付けたコマンドの実行 (`tests/batch/cases/108`)。
- [x] ミニバッファの中での、エディタのキー (`C-a`、`C-e`、`C-b`、`C-f`、`M-b`、`M-f`、`C-d`、`C-k`、`M-d`、`M-DEL`、`C-y`、`M-y`)。kill-ring はエディタと同じ。Emacs と違い、`C-w`、`M-w`、`C-t`、`C-/`、前置引数は無く、`C-y` していないときの `M-y` は何もしない。画面のアプリは、`select-enable-clipboard` が `nil` でもクリップボードを使う。

### Lisp

- [x] `M-.` / `M-,` / `M-?` / `C-M-.` (xref-find-definitions など): 定義へ移る。
- [x] `C-M-x` (eval-defun), `eval-buffer`、`eval-region`、`load-file`、`C-u C-x C-e` (結果を本文に入れる)。メジャーモードのキー (`keymap::mode_keymap`) で、`lisp-interaction-mode` と `scheme-mode` の `C-M-x`。値の整数の書き方 (`7 (#o7, #x7, ?\C-g)`) は無い。
- [x] `ielm` (Lisp の対話の画面: `*ielm*` のプロンプト (`ELISP>`) の後で `RET` が評価し、`M-p` / `M-n` が履歴をたどる。補完と複数行の入力は無い)。`*scratch*` での `C-j` (eval-print-last-sexp) は完了。
- [x] `eldoc-mode` (Lisp のモードで、関数の呼び出しの中にカーソルがあると、引数の一覧を出す。Emacs と違い、初めは切れていて、待たずに出す)。`check-parens` は完了。

### モードとそのほか

- [ ] 自動更新: 新しいリリースをアプリがダウンロードして入れ替える (Tauri の updater プラグイン)。署名の鍵 (`tauri signer generate`) の管理と、リリースのワークフローの変更が必要。Linux の `deb` の入れ替えには管理者の権限が要る。今は通知だけを行う。
- [ ] HTML と Markdown の表示 (`src/components/MarkdownViewer.tsx` の `iframe`) の中の右クリックでは、WebView の標準のメニューが出る。`iframe` は `sandbox=""` で隔離しているので、`src/main.tsx` の抑止が届かない。
- [x] `<insert>` (overwrite-mode), `auto-fill-mode`, `display-line-numbers-mode`, `visual-line-mode`, `column-number-mode`, `line-number-mode`, `hl-line-mode` と、`global-*-mode`。バッファごとのモードはバッファが覚え (`set-buffer-minor-mode`)、全体のモードはエディタが覚える (`set-global-minor-mode`)。画面 (Tauri) は、行番号、現在行、折り返し、括弧の強調、モードラインの行と桁を描く。ターミナルは、モードラインの行だけ従う。`visual-line-mode` の、見た目の行での移動 (`C-n` `C-a` など) は無い。
- [x] `C-x C-+` / `C-x C--` / `C-x C-0` (text-scale-adjust), `C-x C-M-+` (global-text-scale-adjust): 文字の大きさ。端末版は見た目が変わらない。Emacs と違い、モードラインに段は出さず、`text-scale-mode-step` は 1.2 に固定する。
- [x] `delete-selection-mode` (文字, `RET`, `DEL`, `C-d`, `C-y` が選んだ範囲を置き換える)。
- [x] `electric-pair-mode` (`(` `[` `{` `"` の対を入れ、閉じる文字は越える。選んだ範囲を囲むことは無い)、`electric-indent-mode` (既定で有効)、`show-paren-mode` (既定で有効) の設定。
- [x] `prog-mode`。
- [ ] `shell`, `eshell`, `term`。
- [x] `compile`、`recompile` (`lisp/compile.scm`)。`*compilation*` (compilation-mode) の中の `RET`、`C-c C-c`、`C-o`、`n`、`p`、`M-n`、`M-p`、
      `TAB`、`S-TAB`、`M-{`、`M-}`、`g`、`q`。`next-error` も、その結果をたどる。違い: コマンドは、終わるまで待つ (Emacs は裏で動かす。
      `kill-compilation` は無い)。見つけるメッセージは、GNU の形 (`FILE:LINE:COL:`) と Python の形 (`File "FILE", line LINE`) だけ。
- [x] `C-x p ...` (project. `lisp/project.scm`): `f`、`F`、`b`、`d`、`D`、`c`、`k`、`p`、`g`、`G`、`!`、`&`。根は `.git` か `.hg` のある所。
      ファイルの一覧は、Git なら `git ls-files` (.gitignore のファイルは除く)、そうでなければ根の下の全て。
      違い: `s`、`e`、`v`、`r`、`x`、`o`、`C-b` は無い。`C-x p p` のメニューは `f`、`g`、`d`、`D`、`b`、`c`。
      使ったプロジェクトは、ファイルに覚えない (このセッションの間だけ)。`C-x p g` の `*xref*` は `ファイル:行:本文` の行 (Emacs はファイルごとにまとめる)。
- [ ] `C-x v ...` (vc. バージョン管理。 `C-x v v`、`C-x v =`、`C-x v l` など), `diff`、`ediff`。
- [ ] `M-$` (ispell-word), `flyspell-mode`: 綴り。
- [ ] `C-x *` (calc), `calendar`, `C-x m` (compose-mail), `eww`, `M-s M-w` (eww-search-words)。
- [x] `C-z` (suspend-frame), `C-x C-z`。画面版はウィンドウを最小化し、端末版は `SIGTSTP` で止まる (Windows の端末版は何もしない)。`suspend-hook` は無い。
- [x] `C-x $` (set-selective-display): 端末版と画面版で、深く字下げした行を出さない。画面版は `truncate-lines` も反映し、切らない設定なら長い行を折り返す。どちらの設定も、Emacs と違ってバッファごとではなく全体に効く。
- [ ] 2 段の表示 (`C-x 6 ...`), `C-x 4 a` (add-change-log-entry-other-window)。
- [ ] `M-x customize` と、設定の保存 (`custom-file`)。
- [x] `desktop-save-mode`、`desktop-save`、`desktop-read`、`desktop-remove`、`desktop-clear` (`lisp/desktop.scm`)。開いていたファイルと Dired、位置、選んでいたバッファを `~/.rseditor.d/.rseditor.desktop` に保存する。Emacs と違い、ウィンドウの分け方、マイナーモード、履歴などの変数は保存せず、アイドル時の自動保存とデスクトップの錠は無い。ディレクトリは聞かず、`user-emacs-directory` を使う。

## dotfiles/.emacs.el の global-map の関数

`~/dotfiles/.emacs.el` で `define-key global-map` にしているキーと関数 (103 個。同じキーを後で付け直したものも、並べた)。
「状態」は、rs-editor に、同じ働きのコマンドがあるか (キーは、rs-editor では違うことがある)。[x] は有る、[~] は一部、[ ] は無い。行は `.emacs.el` の行の番号。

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
| [~] | `C-c ;` | comment-or-uncomment-region | 1446 | `M-;` (comment-dwim) のリージョンの働きとして有る。コマンドとしては無い |
| [~] | `C-<return>` / `C-x j` | cua-set-rectangle-mark | 2666, 2667 | `C-x SPC` (rectangle-mark-mode) で矩形を選び、`C-w` と `M-w` で切る・写す。強調は有る (画面のみ)。矩形の中の `C-y` / `C-o` / `C-t` / `C-x C-x` も有る。`C-<return>` は無い。`C-x r k` などは有る |
| [ ] | `C-c C-m` | mark-symbol | 2978 | |
| [~] | `C-c C-w` | mark-word* | 2979 | `M-@` (mark-word) は有る |
| [ ] | `C-c C-s` | mark-string | 2980 | |
| [x] | `C-?` | redo | 3117 | `C-x C-/` |
| [ ] | `M-3` | delete-mark-ring | 1221 | |
| [ ] | `<f7>` / `<S-f7>` | point-undo / point-redo | 3229, 3230 | |
| [ ] | `<f8>` / `<S-f8>` | goto-last-change / goto-last-change-reverse | 3235, 3236 | rs-editor の `F8` は project-tree |
| [x] | `<up>` `<down>` `<right>` `<left>` | previous-line / next-line / forward-char / backward-char | 6520-6523 | |
| [x] | `<C-up>` `<C-down>` | backward-paragraph / forward-paragraph | 6524, 6525 | |
| [x] | `<C-right>` `<C-left>` | forward-word / backward-word | 6526, 6527 | |

### 表示とモード

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [ ] | `M-1` | toggle-which-func-mode | 631 | |
| [ ] | `<f11>` | resize-frame-interactively | 763 | |
| [ ] | `<f2>` | toggle-debug-on-error | 1262 | |
| [ ] | `C-^` | global-whitespace-mode | 1403 | |
| [x] | `C-\` | skk-mode | 1415, 3784 | 先に nil にして、後で skk-mode |
| [x] | `C-c C-l` | toggle-truncate-lines | 1418 | |
| [x] | `C-c C-g` | (message nil) | 1421 | エコー領域を消す。`C-g` で消える |
| [ ] | `<f10>` | other-window-or-split | 1440 | `C-x o` と `C-x 2` は有る |
| [ ] | `C-c t` | tabbar-mode | 3520 | |
| [ ] | `<f4>` | toggle-auto-complete-mode | 5256 | |
| [ ] | `<f5>` | toggle-yas-minor-mode | 5401 | |
| [ ] | `M-2` | se/make-summary-buffer | 5221 | |
| [x] | `C-x t` | (nil) | 3785 | タブの前置き (`lisp/tab-bar.scm`) |

### ファイル、ディレクトリ、バッファ

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [~] | `C-c r` | bookmark-choice | 1063 | `C-x r m` / `C-x r b` は有る |
| [~] | `C-x C-o` | occur-by-moccur | 1123 | howm の `C-c , o` (howm-occur) は有る。occur, moccur は無い |
| [ ] | `<f9>` / `<S-f9>` | desktop-recover / desktop-save* | 1346, 1353 | |
| [ ] | `C-x M-l` | find-file-at-point-goto-line | 1398 | |
| [ ] | `C-x M-f` | find-file-at-point | 1399 | |
| [ ] | `C-x M-d` | dired-at-point | 1400 | |
| [x] | `C-x C-j` | dired-jump | 1564 | |
| [x] | `C-x j` | dired-jump-other-window | 1565 | 後で cua-set-rectangle-mark に付け直している |
| [~] | `C-c x` / `<f6>` | speedbar-get-focus / sr-speedbar-toggle | 1842, 1843, 1957, 1958 | `F8` (project-tree) が近い |
| [x] | `C-c C-x` / `<f12>` | recentf-open-files | 2651, 2652 | `lisp/recentf.scm`。キーは初期設定ファイルで割り当てる |
| [ ] | `C-c C-f` | file-cache-choice | 2720 | |
| [~] | `C-c C-j` | direx:jump-to-directory-other-window | 2992 | `F8` (project-tree) が近い |
| [ ] | `C-c a` | anything-choice (eshell では anything-eshell) | 3408 | |
| [ ] | `C-x a` | anything-filelist+ | 3415 | |
| [ ] | `C-c s` | helm-choice (eshell では helm-choice-for-eshell) | 3490 | |
| [ ] | `C-c n` | helm-mini | 3508 | |
| [ ] | `C-x C-z` | open-junk-file | 3981 | |

### 調べる、外のツール

| 状態 | キー | 関数 | 行 | 備考 |
| --- | --- | --- | --- | --- |
| [ ] | `C-c C-i` | info-apropos-region-or-word | 779 | |
| [ ] | `C-h C-i` | info-lookup-symbol | 780 | |
| [ ] | `<f1>` | (manual-entry (current-word)) | 826 | |
| [ ] | `<S-f1>` | (woman (current-word)) | 871 | |
| [ ] | `<M-f1>` | iman | 2954 | |
| [ ] | `C-c m` | w3m-gtk-lookup | 923 | |
| [ ] | `C-c 3` | w3m-choice | 4585 | |
| [ ] | `C-c f` | default-browser-or-vlc-choice | 1339 | |
| [ ] | `C-c w` | sdcv-search-input | 4222 | |
| [ ] | `C-c i` | sdcv-search-pointer+ | 4224 | |
| [ ] | `C-c C-h` | hyperspec-lookup | 5458 | |
| [ ] | `C-c v` | vc-choice | 4873 | |
| [ ] | `C-c 2` | navi2ch | 3614 | |
| [ ] | `C-c e` | evernote-choice | 4659 | |
| [ ] | `C-c p` | pomodoro-choice | 4089 | |
| [ ] | `C-c d` | calendar-datetime-choice | 2156 | howm の `C-c , d` (日付を入れる) は有る |
| [x] | `C-c l` | org-store-link | 2521 | `lisp/org.scm` を `(require 'org)` で読む |
| [ ] | `C-c o` | org-choice | 2550 | |
| [x] | `C-c h` | howm-menu | 3673 | `lisp/howm.scm` を `(require 'howm)` で読む |
| [ ] | `M-\` / `M-[` / `M-]` | bm-toggle / bm-previous / bm-next | 3198-3200 | |

### cscope

| 状態 | キー | 関数 | 行 |
| --- | --- | --- | --- |
| [ ] | `C-<f3>` | cscope-set-initial-directory | 5133 |
| [ ] | `C-<f4>` | cscope-unset-initial-directory | 5134 |
| [ ] | `C-<f5>` | cscope-find-this-symbol | 5135 |
| [ ] | `C-<f6>` | cscope-find-global-definition | 5136 |
| [ ] | `C-<f7>` | cscope-find-global-definition-no-prompting | 5137 |
| [ ] | `C-<f8>` | cscope-pop-mark | 5138 |
| [ ] | `C-<f9>` | cscope-history-forward-line | 5139 |
| [ ] | `C-<f10>` | cscope-history-forward-file | 5140 |
| [ ] | `C-<f11>` | cscope-history-backward-line | 5141 |
| [ ] | `C-<f12>` | cscope-history-backward-file | 5142 |
| [ ] | `M-<f9>` | cscope-display-buffer | 5143 |
| [ ] | `M-<f10>` | cscope-display-buffer-toggle | 5144 |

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
今は、起動の引数を読んでいない (初期設定ファイルは、必ず `~/.rseditor` か `~/.rseditor.d/init.scm` を読む)。

- [x] 起動の引数を読む仕組み (`core/src/startup.rs` の `parse`。画面のアプリは `commands::startup_options`、ターミナルは `tui/src/main.rs`)。知らない引数は、Emacs と同じく、開くファイルとして扱う (Action options は別の項目)。画面のアプリも引数のファイルを開く。
      引数の値は、`--chdir DIR` と `--chdir=DIR` の両方の書き方を受ける。
- [x] `--no-init-file`、`-q`: 初期設定ファイル (`~/.rseditor`、`~/.rseditor.d/init.scm`) を読まない。
- [x] `--quick`、`-Q`: `-q --no-splash` と同じ (`--no-site-file`、`--no-site-lisp` も含む。`--no-x-resources` は、まだ無い機能なので受けない)。
- [x] `--no-site-file`: 全ての利用者の初期設定 (Emacs の `site-start.el`) を読まない。`/usr/local/share/rseditor/site-lisp/site-start.scm` を、初期設定ファイルより先に読む (失敗は `*Warnings*` に出す)。
- [x] `--no-site-lisp`、`-nsl`: 全ての利用者の Lisp のディレクトリ (`/usr/local/share/rseditor/site-lisp`) を `load-path` に入れない (`site-start.scm` も読まない)。
- [x] `--init-directory=DIR`: 初期設定ファイルを、`~/.rseditor.d` の代わりに DIR の `init.scm` から探す (`user-emacs-directory` も DIR にする。`load-path` はまだ変えない)。
- [x] `--user USER`、`-u USER`: ほかの利用者の初期設定ファイル (`~USER/.rseditor` など。ホームは `/etc/passwd` から探す) を読む。名前が空なら、今の利用者。
- [x] `--debug-init`: 初期設定ファイルの失敗で、`*Warnings*` に `Backtrace:` と、失敗した式 (内側から外側へ、最大 30 個、長い式は 200 文字で切る) を出す。変数 `init-file-debug` が `#t` のとき、評価器がエラーに式を足す (`core/src/error.rs` の `trace`)。画面 (Tauri) もターミナルも、同じ処理 (`core/src/startup.rs` の `apply_options` と `load_init`) で、初期設定ファイルを読む (ターミナルは、失敗をエコー領域に出す)。変数 `debug-on-error` (コマンド `toggle-debug-on-error`) が真のとき、失敗したコマンドの式を `*Backtrace*` に出す。
- [x] `--chdir DIR`: 始めのディレクトリ (`default-directory`) を DIR にする。
- [x] `--no-splash`: 受ける (始めの画面がまだ無いので何も変わらない)。始めの画面 (Emacs の `*GNU Emacs*`) を出さない。先に、始めの画面 (`inhibit-startup-screen` で消せる) を作る。
- [x] `--no-desktop`: 前のバッファ (Emacs の `desktop-save-mode`) を戻さない。
- [x] `--batch`: 画面を出さずに動かす (`-q` を含む)。Lisp の `message` は標準エラーに出し、終わったら終える。`noninteractive` に当たる変数を足す。
- [x] `--script FILE`: 画面を出さずに、Scheme のファイルを動かして終える (`--batch -l FILE` に当たる)。`-x` は、`#!/usr/bin/rseditor -x` で使う `-Q --script`。
- [ ] `--daemon`、`--bg-daemon[=NAME]`、`--fg-daemon[=NAME]`: 窓を出さずに、後ろで動かす (Emacs の server)。先に、`emacsclient` に当たるもの (動いている rs-editor でファイルを開く) を作る。
- [ ] `--no-window-system`、`-nw`: 端末の中で動かす。画面が Tauri (WebView) なので、作れるかを調べてから決める。
- [ ] `--display DISPLAY`、`-d DISPLAY`: 窓を出す X のディスプレイを変える (Tauri に環境変数 `DISPLAY` を渡す)。
- [ ] `--terminal DEVICE`、`-t DEVICE`: 端末の装置を変える (`-nw` を作ってから)。
- [ ] `--no-x-resources`: X のリソース (`~/.Xresources` の `Emacs.font` など) を読まない。先に、X のリソースを読むかを決める (読まないなら受けて何もしない)。
- [ ] Emacs の作り方のための引数 (`--dump-file`、`--no-loadup` / `-nl`、`--fingerprint`、`--seccomp`、`--no-build-details`、`--module-assertions`):
      rs-editor には、当たるもの (Lisp の状態を書き出したファイル、loadup.el, 動的なモジュール) が無い。受けて何もしないか、`--fingerprint` などは版を出すかを決める。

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
- [ ] Lisp から使う組み込みの関数を足す (カーソル、文字、行、マーク、窓、バッファなど。 Emacs の C の関数に当たるもの)。
- [ ] Emacs で Lisp で書いたコマンド (docs/functions.md の「エディタの基本のコマンド」) を、Lisp に移す。移したら、TypeScript の方は消す。
      進め方は、docs/functions.md の「実装の計画」(段階 1 から 12。表の「計画」の列の番号。計画は `tools/emacs-commands/plan.py`)。
      目標は今の画面 (Tauri) と、ターミナル (ncurses) の両方で動かすこと。そのため、段階 1 で、エディタの核 (バッファ、マーク、undo, kill-ring, 窓) を Rust に作る
      (1.1 から 1.11. 進み方は、docs/functions.md の「実装の計画」)。
      1.1 (クレートの分割: `core/`) と、1.2 から 1.8 の Rust の部品 (`Buffer`、`KillRing`、`search`、`syntax`、`window`、`Editor`), 1.9 の `EditorHost` (評価器が核を直接動かす), 1.10 のターミナルのアプリ (`tui/`) は完了。1.11 (今の画面 (Tauri) を核につなぐ) は完了 (`docs/core_migration.md`。画面の TypeScript のコマンドは全て消し、画面は核の frame を描いてキーを送るだけにした)。段階 2 (動き) と段階 3 (消す、切る、貼る、元に戻す) の Lisp 版 (`lisp/simple.scm`) は完了で、Emacs の結果と全位置で一致する (`core/tests/test_motion.rs`、`test_edit.rs`、`test_undo.rs`)。段階 4 (マーク、前置引数、実行) は、マークと前置引数と情報のコマンドの Lisp 版 (`push-mark-command`、`set-mark-command`、`exchange-point-and-mark`、`mark-word`、`universal-argument`、`digit-argument`、`what-cursor-position`、`count-words-region` など) と、バッファをまたぐマークの履歴 (`global-mark-pop`) が完了 (Emacs の結果と一致する)。ターミナルのアプリは Lisp の前置引数 (`prefix-arg`、`universal-argument-map`) とコマンドの終わりのマークの解除につないだ。`truncate-lines` と `selective-display` の描画、`repeat-complex-command`、`execute-extended-command-for-buffer` も完了 (段階 4 の画面 (Tauri) 側は、画面をつないだ後)。`next-error` と `previous-error` は TypeScript のまま。段階 5 (S 式、段落、ページ) は、式、defun, 段落、文の Lisp 版 (計算は `core/src/sexp.rs` と `core/src/paragraph.rs`) が完了で、Emacs の結果と全位置で一致する (`core/tests/test_lisp.rs`)。ページ (`forward-page`、`mark-page`) と `transpose-sexps`、`transpose-sentences`、`transpose-paragraphs` も完了 (`transpose-sexps` は、バックスラッシュで quote した文字と `##` `,@` の前後だけ Emacs と違う)。`narrow-to-page` と `count-lines-page` は残り (ナローイングを核に入れてから)。`condition-case` を評価器に足した。段階 6 (字下げ、整形、コメント) は、字下げ (`TAB`、`indent-region`、`indent-sexp`、`RET` の字下げ)、`indent-rigidly`、`tab-to-tab-stop`、整形 (`M-q`、`set-fill-prefix`)、コメント (`M-;`、`C-x C-;`、`C-x ;`) の Lisp 版が完了 (計算は `core/src/indent.rs`、`core/src/fill.rs`、`core/src/comment.rs`。字下げ、整形、`comment-dwim`、`comment-line` は Emacs の結果と全位置で一致する (`core/tests/test_lisp.rs`)。違いは docs/functions.md の「実装の計画」)。ターミナルのアプリのキーにつないだ。段階 7 (検索、置換、強調) は、isearch (`lisp/isearch.scm`)、`replace-string`、`replace-regexp`、`query-replace`、`query-replace-regexp`、`occur` (`lisp/replace.scm`)、強調 (hi-lock のコマンド。核の `Buffer::highlights`) の Lisp 版が完了で、Emacs の結果と一致する (`core/tests/test_isearch.rs`、`test_replace.rs`、`test_occur.rs`)。ターミナルのアプリは、`C-s`、`M-%`、`M-s o` などにつないだ。
      速さが要るもの (`self-insert-command`、カーソルを動かすもの) は、動かして比べてから決める。
- [x] 読み出し専用のバッファ (`buffer-read-only`、`read-only-mode`、`toggle-read-only`) を核に入れる (`Buffer::read_only`。書き換えると `Buffer is read-only` のエラー)。
- [ ] Emacs で C で書いたコマンド (docs/functions.md の「組み込みのコマンド」) は、組み込みのまま残す (Emacs と同じ)。

## Phase 18: ヘルプ (docstring と C-h f) と、ヘルプの多言語化

Emacs の `C-h f` は、関数の前の `;;` のコメントでなく、docstring (引数の後の文字列) を出す。rs-editor も同じにする。
今は、`define` と `define-command` の docstring を覚えておらず、`lisp/*.scm` の説明は、全て `;;` のコメントで書いている。

- [x] `define`、`define-command` の docstring (引数の後の文字列。本体が文字列だけなら、docstring でなく値) を覚える。
      `(documentation 'name)` と、変数の docstring (Emacs の `defvar` の 3 つ目。 `documentation-property`) も。
- [ ] `define-syntax` の docstring (`define-syntax` 自体が、まだ無い)。
- [ ] 組み込みの関数 (Rust) の docstring を、1 か所に書く (1 から 4 まで完了。残りは、Emacs の docstring のうち、rs-editor で動きが違うものの見直し) (Emacs の C の `doc: /* ... */` と DOC ファイルに当たる)。
      画面のコマンド (TypeScript) は、核に移した (`docs/core_migration.md`) ので、コマンドは全て Lisp の docstring を持つ。
      残るのは、Rust の組み込みの手続き (`car`、`insert`、`forward-char` など)。`C-h f` で調べると、`Not documented.` と出る。
      次の順で直す。
  1. 組み込みの手続きの docstring (英語) を、1 つの表 `core/src/scheme/builtin_docs.rs` (名前 → 文) に置く。
     Emacs にある関数は、Emacs の docstring を `emacs -Q --batch` で書き出して作る (`tools/emacs-commands/` に足す)。rs-editor で動きが違うものは、違いを 1 行足す。
  2. Lisp の `documentation` が、Lisp の docstring が無ければ、表の文を返す。`lisp/help-fns.scm` の `Not documented.` は、本当に docstring の無いものだけになる。
  3. `tools/po/update.py` が表も集め (`msgctxt` は `function:名前`)、`po/ja.po` に訳を足す。表の文も、Lisp の docstring と同じく `help-language` の訳で出る。
  4. テスト: 組み込みの名前 (登録表 `registry()` の全ての名前) が全て表にあること (`core/tests/`)。無い名前を足すと失敗する。
- [x] `C-h f` (describe-function. `lisp/help-fns.scm`): `*Help*` を、ほかのウィンドウに出す。定義したファイル (`symbol-file`)、割り当てたキー (`where-is-internal`),
      引数の形 (`help-function-arglist`。`(find-file &rest ARGS)`), docstring (無ければ `Not documented.`)。
      候補は、Lisp と Rust の関数 (`mapatoms`、`fboundp`)。
- [x] `C-h v` / `C-h o` / `C-h x`。`*Help*` のリンクと `q`、docstring の `\\[command]` の置き換え (`substitute-command-keys`。`lisp/help-fns.scm`、`core/src/scheme/help.rs`)。
      Emacs と違い、`\\<map>` は取るだけで、グローバルのキーを出す。引数の形は `&rest ARGS` のまま (Lisp の手続きに、省ける引数が無い)。
- [x] `lisp/howm.scm` の `;;` の説明を、docstring (英語) に書き直す (元の日本語は、`po/ja.po` の翻訳にした)。
- [x] `lisp/org.scm` の `;;` の説明を、docstring (英語) に書き直す (訳は `po/ja.po`)。
- [ ] 多言語化の仕組み (Emacs には無い。 rs-editor で足す)。翻訳のファイルは gettext の PO 形式にし、読むのは Rust で行う
      (gettext の実行時の仕組み (libintl, `setlocale`) は使わない。エディタの中で言語を変えるため、C のライブラリに頼らないため):
  - docstring は、Emacs と同じく英語で書く (元の文。翻訳が無ければ、これを出す)。
  - 翻訳は `po/ja.po` のように、言語ごとの PO のファイルに置く。`msgctxt` は名前 (`org-cycle` など。関数と変数は `function:` と `variable:` を前に付ける),
    `msgid` は英語の docstring, `msgstr` は翻訳。
  - [x] Lisp の docstring を集めて `po/rseditor.pot` を作り、各言語の PO に混ぜる道具 (`tools/po/update.py`。`npm run po:update`)。
    元の docstring が変わった翻訳は、`fuzzy` の印と、前の msgid (`#|`) を付ける。fuzzy の翻訳は出さず英語を出す。
    `npm run po:check` (`npm run check` で動く) で、作り直していない PO を見つける。
  - [x] Rust の組み込みの docstring も集める (上の「1 か所に書く」の後)。
  - [x] Rust で PO のファイルを読み (`core/src/scheme/po.rs`。ビルドのときに埋め込む)、名前と元の文から翻訳を引く。
    Lisp の `documentation` と `documentation-property` が、翻訳を返す (2 つ目 (3 つ目) の引数 RAW が真なら、元の英語)。
  - [x] 出す言語は、変数 `help-language` (既定は `LANG` から。 `"en"` なら元の文) で選ぶ。
  - [x] `*Help*` で `e` (`help-toggle-original`) を押すと、元の文 (英語) と訳した文を切り替える (`describe-function`、`describe-variable`、`describe-command`、`describe-symbol`。履歴をたどった後は、元を作れないので切り替えられない)。
  - 翻訳の無いものと、fuzzy の翻訳を、一覧にする (Phase 20 の lint の 1 つ)。Poedit などの翻訳の道具で直せることを、README に書く。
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

- [x] paredit: `M-x paredit-mode` (`lisp/paredit.scm`)。`(` `)` `"` `DEL` `C-d` `C-k`、`C-)` `C-}` `C-(` `C-{` (取り込む、出す)、`M-s` (splice)、`M-r` (raise)、`M-(` (wrap)。`C-u` の数引数、`paredit-forward-up` などの移動、`M-?`、コメントと文字列の細かい扱いは無い。
- [x] skk-mode: 日本語入力 (SKK) (`lisp/skk.scm`)。`C-\` で入れる。ローマ字でひらがな、`q` でカタカナ、`l` で英数、大文字で読みを始めて `SPC` で変換 (`x` で前の候補)、`C-j` で確定、辞書に無ければ聞いて登録する。辞書は `skk-jisyo` (`~/.skk-jisyo`) と `skk-large-jisyo` (SKK-JISYO.L。無ければ、利用者の辞書だけ)。送り仮名、全角英数、略語、補完、数値変換、学習は無い。
- [x] markdown-mode (`lisp/markdown.scm`): `.md` `.markdown` `.mdown` を開くと入る。見出し、強調、コード、リンク、リスト、引用に色を付ける (行ごと。コードのブロックの中は見ない)。`C-c C-n` / `C-c C-p` / `C-c C-f` / `C-c C-b` / `C-c C-u` (見出しの移動)、`C-c C--` / `C-c C-=` (見出しのレベル)、`M-g i` (imenu)。表、脚注、折りたたみ、プレビューは無い。

### Org mode

- [x] org-lint: Org の文書の書き方の誤りを一覧にする (`lisp/org-lint.scm`。`M-x org-lint` で `*Org Lint*` に出し、`RET` でその行に移る)。Phase 20 (Scheme のコードの lint) とは別のもの。行を種類に分けて調べ、`tests/org-lint/run.sh` で Emacs の org-lint の結果と比べる。移したチェッカー: misplaced-heading、duplicate-custom-id、duplicate-name、duplicate-target、duplicate-footnote-definition、orphaned-affiliated-keywords、obsolete-affiliated-keywords、deprecated-export-blocks、missing-language-in-src-block、missing-backend-in-export-block、deprecated-category-setup、special-property-in-properties-drawer、obsolete-properties-drawer、invalid-effort-property、invalid-id-property、undefined-footnote-reference、unreferenced-footnote-definition、invalid-keyword-syntax、invalid-block、misplaced-planning-info、incomplete-drawer、indented-diary-sexp、quote-section、spurious-colons、invalid-custom-id-link、invalid-fuzzy-link、trailing-bracket-after-link、unclosed-brackets-in-link-description、link-to-local-file、file-application、percent-encoding-link-escape、deprecated-header-syntax、non-existent-setupfile-parameter、wrong-include-link-parameter (INCLUDE の `::` の後の検索の部分は確かめない)、obsolete-include-markup、planning-inactive (計 36)。
- [ ] org-lint の残りのチェッカー 23 個 (`org-lint-unsupported-checkers`): 日時 (`timestamp-syntax` (曜日が言語で変わる)、`mismatched-planning-repeaters`)、項目 (`item-number`)、`invalid-id-link` (org-id)、Babel (`wrong-header-argument`、`wrong-header-value`、`empty-header-argument`、`named-result`、`invalid-babel-call-block`、`suspicious-language-in-src-block`)、引用 (`org-cite`)、書き出しの設定 (`unknown-options-item`、`misspelled-export-option`、`invalid-macro-argument-and-template`)、ほか。構文木 (日時、項目) や、Babel と ox の情報を作ってから。
- [x] C のシンタックスハイライト (核の Rust で字句に分け、画面 (Tauri) と TUI (ncurses) の両方に色を付ける。設計は `docs/c_highlight_design.md`)。`core/src/highlight/` が本文を字句 (コメント、コメントの区切り、`/** */`、文字列、キーワード、型、定数、プリプロセッサ、数値) に分け、`c-mode` (`.c` と `.h`) のバッファは `Buffer::token_spans` で取れる。Emacs 30 の `c-mode` の font-lock と、`tests/c-highlight/run.sh` (`npm run test:c-highlight`) で比べる。
- [x] C++ のシンタックスハイライト (`c++-mode`。`.cc` `.cpp` `.hpp` など。キーワードと型の表、生の文字列 `R"x(...)x"`、数値の区切り `1'000`。Emacs 30 の `c++-mode` と、`tests/c-highlight/run.sh` で比べる。`docs/c_highlight_design.md` の段階 2)。
- [x] C と C++ のハイライトの、宣言の名前 (関数の名前、変数の名前、型の名前、ラベル、`#define` の名前。Emacs の cc-mode の宣言の推測の、よく使う形。`core/src/highlight/decl.rs`。Emacs と `tests/c-highlight/run.sh` で比べる。`docs/c_highlight_design.md` の段階 3)。
- [x] C++ の宣言の名前の、残りの形 (演算子の関数、`typename T::x`、配列へのポインタと参照、`if` `while` `switch` の条件の中の宣言。ファイルの先頭の型の無い関数の呼び出しは、Emacs も色を付けないので同じ)。`docs/c_highlight_design.md` の 3.3。
- [ ] シンタックスハイライトの、再解析の効率化 (1.2 MB、3.5 万行の C のファイルの全体の解析が、デバッグビルドで 0.4 秒弱なので、遅くなってから) (今は、本文を書き換えるたびに、全体を読み直す。行ごとの状態を覚えて、変わった行から先だけを読み直す) (同じ文書の段階 4)。
- [x] Elisp と Scheme の色付けを、画面の CodeMirror の `StreamLanguage` から、核の `core/src/highlight/lisp.rs` に移した (Tauri と TUI の両方に色が付く。`emacs -Q --batch` との比較は `tests/lisp-highlight/`。`src/lib/lispMode.ts` と `elispKeywords.ts` は消した。`docs/c_highlight_design.md` の 3.4)。
- [x] Rust のシンタックスハイライト (`rust-mode`。`.rs`)。核の `core/src/highlight/rust.rs` が、rust-lang/rust-mode の font-lock (正規表現の並びと、先に付いた色を上書きしない決まり) を移し、Tauri と TUI の両方に色を付ける。コメント、ドキュメントのコメント、入れ子のブロックコメント、文字列、生の文字列、文字とライフタイム、キーワード、組み込みの型、`unsafe`、マクロ、属性、`fn` `struct` `enum` `mod` `use` の次の名前、`?` が、rust-mode と一致する。比較は `tests/rust-highlight/run.sh` (`npm run test:rust-highlight`。`RUST_MODE_DIR` に rust-mode の clone を指定する)。
- [x] TypeScript のシンタックスハイライト (`typescript-mode`。`.ts` `.tsx` `.mts` `.cts`)。核の `core/src/highlight/typescript.rs` が、emacs-typescript/typescript-mode の font-lock (正規表現と、括弧を読む規則。コメント、文字列、テンプレートリテラルの `${}`、正規表現のリテラル、キーワード、型、定数、`class` `interface` `type` `enum` の名前、`const` の名前、引数、関数の呼び出し、デコレータ、JSDoc) を同じ順で移し、Tauri と TUI の両方に色を付ける。比較は `tests/ts-highlight/run.sh` (`npm run test:ts-highlight`。`TS_MODE_DIR` に typescript-mode の clone を指定する。Emacs の結果は `expected/` に入れてある)。`.js` と `.jsx` は、Emacs が組み込みの `js-mode` (規則が違う) で開くので含めない。
- [x] メジャーモードの判定を、核に一本化した (`auto-mode-alist` と、1 行目の `-*- mode: ... -*-` は `lisp/files.scm`。モードラインの名前、括弧の読み方、字下げは `core/src/mode.rs` の `Buffer::mode_info`。画面は `BufferFrame.mode` で受け取り、`src/lib/modes.ts` は消した。TUI のモードラインも同じ名前 (`Lisp Interaction`、`ELisp/d`、`Text` など) を出す)。
- [x] TUI の字句の色を、256 色の端末で、Emacs に近い色にする。

### 作りと画面

- [ ] Scheme のインタプリタを独立させる: `core/src/scheme/` を、エディタの核 (`Editor`, `Buffer`) に頼らない別のクレートに分け、エディタ無しでも使えるようにする。
- [ ] プロジェクトのツリーで、git の差分があるファイルに色を付ける (年内か年明けのリリースのあと)。案: Tauri のコマンド `git_status(root)` が `git status --porcelain=v1 -z` を読み (他に `git2` / `gix`)、パスごとの状態 (変更、追加、未追跡、削除、衝突) を返す。フロントエンドは `project-tree-<kind>` の色のクラスに状態のクラスを足す。ディレクトリは、中に変更があれば印を付ける。更新は、ツリーを開いたとき、更新ボタン、保存、ウィンドウに戻ったとき。あとで、エディタの左の余白に差分の印 (hunk) も出せる。
- [ ] AI エージェントとの連携 (案。調べてから決める)。(1) `auto-revert-mode` (済み): エージェントが書き換えたファイルを読み直す。(2) 下のターミナルで `claude` を動かし、リージョン、ファイルのパス、エラーの行をそこへ送るコマンドを足す。(3) rs-editor を MCP サーバにする (`open_file`、`get_buffers`、`get_selection`、`eval`。自分の端末だけに開き、トークンで守る。Claude Code の IDE の仕組みに合わせられるかは未確認)。(4) ACP のクライアントにして、チャットのバッファを持つ。
- [ ] 画面 (Tauri) でも `*Messages*` バッファでメッセージの記録を見られるようにするか検討する。ターミナルのアプリは `view-echo-area-messages` (`C-h e`) で見られる。
- [ ] w3m のように、Web のページをエディタの中で見る機能を、Tauri の webview で作れるか検討する。

### バッチモードの Emacs との違い (レビューから)

- [x] キーボードマクロを `C-g` で止める: `execute-kbd-macro` の回数 0 (と負の数) は、失敗するまで繰り返す。繰り返している間に `C-g` を押すと、止める (画面のアプリは、`session_input` が `C-g` を旗で知らせる。ターミナルのアプリは、`Screen::interrupted` で待たずに確かめる)。
- [x] 引数の数の違いを、`wrong-number-of-arguments` (データは手続きと個数) にする (`Error::wrong_number_of_arguments`。`tests/batch/cases/76-wrong-number`)。手続きごとの手書きのメッセージ (`expects 1 or 2 arguments`) は、種類が `error` のまま。
- [x] `list-ref` と `regexp-match` の範囲外を、`args-out-of-range` にする (データは対象と位置)。
- [x] ロックの `lock().unwrap()` を、panic のあとでも続けられるようにする (`core/src/sync.rs` の `LockExt::lock_recover`)。評価の panic で poisoned になったロックで、以後のキーが全て失敗することは無くなった。
- [ ] `typedoc` が `minimatch` の修正版 (11.0.8 以降) に対応したら更新する (Dependabot のアラート #41、#37 は、許容できるリスクとして閉じた)。`typedoc` 0.28.20 は `minimatch` 10 系の `matchOne` を使うので、`overrides` で 11 系にすると、ドキュメントの生成が失敗する。

### 完了済み

- [x] エラーを、種類とデータを持つ型にする (`core/src/error.rs`)。`signal`、`define-error`、`user-error`、`condition-case` が受ける条件 (`error-conditions`)。`(error "End of buffer")` などが、文の書き出しで種類を変えない。
- [x] `string-match` の結果を、バッファごとでなく 1 つにする。`string-match` の負の START を、文字列の終わりから数える。
- [x] ERT (Emacs Lisp のテストの仕組み) と同じことを Scheme でできるようにする (`ert-deftest`, `should`, `should-not`)。
- [x] Org mode (`lisp/org.scm`)。
- [x] ミニバッファを `C-g` で抜ける。
- [x] Rust のテストのファイル名を `test_<対象>.rs` にそろえる (`core/tests/test_evaluator_edge_cases.rs`, `src-tauri/tests/test_integration.rs` に改名)。
- [x] ツリーの右クリック (ディレクトリを、プロジェクトルートに設定)。初期設定ファイルの `project-tree-default-root` (ツリーを出すときの根)。
- [x] 画面のメニューと右クリックの文字の多言語化 (`src/lib/i18n.ts`。日本語と英語)。タブの右クリック (タブを開く、ファイル名をコピー)、ツリーのファイルの右クリック (ファイルを開く)。
- [x] 下のターミナルのタブ (「+」で足し、「×」で閉じる。タブごとにシェルを 1 つ動かす)。
- [x] エディタの下のターミナル (rs-pty の疑似端末と xterm.js。「≡」のメニューで出し入れ、`C-x o` で戻る、高さをドラッグで変える、表示と高さを覚える)

## Phase 22: 優先度つきの進め方

各 Phase の未完了 (`- [ ]`) は 100 件ある。下に、優先度ごとにまとめた (この節の項目の数は含まない)。詳しい内容は、各 Phase の項目を見る (ここでは名前だけ)。
決め方は、(1) 固まる・データを失う・落ちるものを先に、(2) 毎日の編集で Emacs と違って困るもの (`dotfiles/.emacs.el` で使っているキーを含む) を次に、(3) 使う場面が限られるものや、大きな機能を後に、とした。
各項目の大きさは小 (1 コミット)、中 (数コミット)、大 (Phase 単位) の目安。

### P0: 固まる、データを失う、落ちる

- [x] キーボードマクロを `C-g` で止める。
- [x] 保存前に、外の書き換えを確かめる。
- [x] 300 回のキーごとの自動保存。
- [x] `lock().unwrap()` の panic 対策。
- [x] `yes-or-no-p` の聞き直し。
- [x] 編集のときの確かめ (`ask-user-about-supersession-threat`)。

### P1: 毎日の編集で、Emacs と違って困るもの (次にやる)

編集の動き (小が多い。まとめて 1 つのまとまりで進める):

- [x] 負の前置引数 `C--` / `M--` (Phase 14)。
- [x] 前置引数を、繰り返しでなく、引数として渡す (Phase 12)。多くのコマンドの動きに関わるので、先にやる。中。
- [x] `M-@`、`C-M-SPC`、`C-M-h` の負の前置引数 (前へ選ぶ) (Phase 12)。小。
- [x] kill-ring、消した矩形、レジスタを、全てのウィンドウで共通にする (Phase 12)。中。
- [x] isearch の大文字と小文字 (`case-fold-search`)、`M-c` / `M-r` / `M-e` (Phase 14「検索・置換」)。小〜中。
- [x] `M-n` の既定の値 (ミニバッファと isearch) と、`M-r` / `M-s` の履歴の検索 (Phase 12, 14)。小。
- [x] `C-q` の細かい違い (前置きのキー、`C-q RET`、Meta 付き) (Phase 12)。小。
- [x] 使えない (disabled) コマンドの確かめ: `C-x C-u`、`C-x C-l`、`C-x C-n` (Phase 12)。小。
- [x] `C-n` / `C-p` が、表示の桁 (タブと全角の幅) を保つ (Phase 12)。中。
- [x] 単語の文字を Emacs の構文表に合わせる (`M-f`、`M-b`) (Phase 12)。小〜中。
- [x] `M-q` を、docstring の中と、リージョンの全ての段落でも使えるようにする (Phase 12)。小〜中。
- [x] マークを置く違い: `C-M-a` / `C-M-e`、`C-x i`、`C-x r y`、`C-x r i` (Phase 12)。小。

足りないコマンド (Phase 14 と dotfiles の表から。よく使うものを先に):

- [x] キー割り当てだけが残るもの (コマンドは有る): `C-S-DEL` (kill-whole-line)、`C-x f` (set-fill-column)、`C-x =` (what-cursor-position)、`C-x 8 RET` (insert-char)、`C-?` (undo-redo)、`M-g c` / `M-g TAB`、`C-x n g`、`C-x x t`、`C-M-S-v` / `C-M-S-l`、`C-x C-@` (pop-global-mark)。小。
- [x] コマンドごと足すもの: `C-x z` (repeat)、`C-x ESC ESC`、`C-u C-SPC` (mark-ring)。小。
- [x] キーの無いコマンドのうち `untabify`、`tabify` (Phase 14「削除・編集」)。小。
- [x] クリップボードのキー: `<C-insert>`、`S-DEL`、`<S-insert>` と、`hippie-expand` (`C-;`)、`backward-delete-char-untabify` (dotfiles の表)。小。クリップボード (`select-enable-clipboard`) は、画面のアプリは、kill をクリップボードにも書き、yank はほかのアプリが書いた文字を使う。ターミナルとバッチは、Emacs の端末と同じく、使わない。`hippie-expand` (`lisp/hippie-exp.scm`) は、Emacs の既定の `hippie-expand-try-functions-list` の関数を全て持つ。違い: `try-expand-dabbrev-visible` と `try-expand-whole-kill` は無い。ファイルの名前の補完は `completion-ignored-extensions` を使わない。`try-expand-dabbrev-from-kill` は、kill-ring を `yank-pop` で回した後は、回した位置から読む。
- [x] ファイル・バッファ: ターミナルのアプリの 30 秒の自動保存、同名のファイルのバッファの名前を分ける (`uniquify`。dired のバッファは分けない)、`rename-visited-file`、`append-to-file`。小〜中。
- [x] dired の中のキー (`RET`、`^`、`g`、`m`、`u`、`d`、`x`、`C`、`R`、`D`、`+`) と、ディレクトリを開いたら dired にする (Phase 12, 14)。
      一覧は読み込み専用で、前置引数、`t`、`* /`、`% m`、`~`、`#`、`k`、`w`、`o`、`C-o`、`v`、`j`、`<`、`>`、`M-}` も使える。
      `key-binding` は、バッファのキー (`local-set-key`) を先に引く。
- [x] Buffer Menu の中のキー (`d`、`s`、`x`、`u`、`~`) (Phase 14)。小。
- [x] Lisp の作業: `C-M-x` (eval-defun)、`eval-buffer`、`eval-region`、`load-file`、`*scratch*` の `C-j`、`check-parens` (Phase 14「Lisp」)。小〜中。
- [x] 外のツール: `compile`、`recompile`、`C-x p ...` (project) (Phase 14「モードとそのほか」)。中。
- [x] ウィンドウ: `C-x 4 4`、`C-x w ...` の残り (`toggle-window-dedicated`、`winner-mode`、`windmove`) (Phase 14)。小〜中。
- [x] `next-error` で `compile` と `occur` の結果も使う、`multi-occur` (Phase 14)。中。
- [x] 置換: query-replace の `^`、`,`、`E`、`C-r` / `C-w`、`\,(...)`、`\#`、リージョンの中だけ (Phase 14)。中。

### P2: 便利だが、なくても困らない (P1 のあとに、よく使うものから)

- [x] ヘルプ: `C-h m` / `a` / `d` と、`*Help*` の中のキーは完了。`C-h t` も完了。`*Help*` のリンクの色付けとクリックも完了 (Phase 14, 18)。
- [x] 起動の引数: `--no-init-file` / `-q`、`--quick` / `-Q`、`--chdir`、`--init-directory`、`--no-splash` は完了。`--debug-init` の、止まった所の表示も完了。ターミナルも、初期設定ファイルを読む。`debug-on-error` も完了。`--no-site-file`、`--no-site-lisp`、`--user` も完了。`--no-desktop` も完了。
- [x] エラーの違い: `wrong-number-of-arguments`、`args-out-of-range` (Phase 21)。小。
- [x] grep: `rgrep` / `lgrep` / `zrgrep` / `find-grep`、`*grep*` の中のキー、探しながら出すこと、`C-g` で止めることは完了 (Phase 12, 14, 15)。
- [x] ツリー (サイドバー): 今のファイルまで開くこと、キーで動かすこと、幅を変えること、ファイルの作成・名前の変更・削除、読み直し、根を選ぶコマンド、起動のときの復元、幅を覚えること (Phase 15)。
- [x] `C-x SPC` (rectangle-mark-mode)、`bookmark-delete` / `bookmark-rename`、`C-x C-k x` (kmacro-to-register) は完了。rectangle-mark-mode の矩形の強調、`C-y` / `C-o` / `C-t` / `C-x C-x` も完了 (Phase 14)。
- [x] 候補の一覧で選ぶ、補完のスタイル (Phase 14)。
- [x] キーボードマクロ: `C-x C-k ...` (環、数え上げ、キーへの割り当て)、`C-x C-k r`、`C-x q` は完了。直すこと (edit-kbd-macro) と、1 つずつ動かすことも完了。`C-u C-x q` は、残り (Phase 14)。
- [x] `imenu` (`M-g i`)、`eldoc-mode`、`ielm`、`eval-defun` などの評価 (Phase 14)。
- [x] モード: `auto-fill-mode`、`visual-line-mode`、`display-line-numbers-mode`、`hl-line-mode`、`electric-pair-mode`、`delete-selection-mode`、`overwrite-mode` は完了。`prog-mode` を足して、メジャーモードの切り替え (`M-x` の `*-mode`) も完了 (Phase 14)。
- [x] Scheme の整形 (`scmfmt`) と lint (Phase 19, 20)。
- [x] 日本語入力 (skk-mode)、Markdown (markdown-mode)、paredit (Phase 21)。skk-mode は、送り仮名などの残りがある。
- [x] ヘルプの多言語化の続き (Rust の組み込みの docstring を 1 か所に、`*Help*` の元の文を見るボタン) (Phase 18)。
- [x] Phase 17 の続き (`save-buffers-kill-terminal` など、Emacs で Lisp のコマンドを Lisp に移す)。画面のコマンドは全て移した。

### P3: 使う場面が限られる、または大きい (後回し)

- [ ] バージョン管理 (`C-x v ...`)、`diff`、`ediff`、綴り (`ispell`、`flyspell`)、`calc`、`calendar`、メール、`eww` / w3m、`shell`、`eshell`、`term` (Phase 14, 21)。大。外のツールで足りる。
- [ ] フレーム (`C-x 5 ...`)。タブ (`C-x t ...`) は画面 (Tauri) で完了。残り: 2 段の表示 (`C-x 6 ...`)、`customize` (Phase 14。ファイルの錠、`recover-session`、`desktop-save-mode` は完了)。中〜大。
- [ ] 起動の引数のうち、画面や作り方に関わるもの: `--daemon`、`-nw`、`--display`、`--terminal`、`--no-x-resources`、`--dump-file` など (Phase 16)。先の機能 (server、`-nw`) を決めてから。
- [ ] Scheme のインタプリタを、独立したクレートにする (Phase 21)。大。
- [ ] 画面 (Tauri) の `*Messages*`、Web のページを見る機能 (Phase 21)。調べてから決める。
- [ ] `typedoc` が `minimatch` の修正版に対応したら更新する (Phase 21)。待つ。

### 整理 (進める前に直す)

- Phase 16 の `--batch` と `--script FILE` は、実装済み (`tui/src/batch.rs`、`tests/batch/` の `cli-script`)。Phase 14 の完了項目は、`fboundp` とキーの割り当てで確かめて、チェックを付けてある。Phase 12 の「Emacs と違うところ」は、動きを一つずつ確かめていない。
- 同じ内容が、Phase 12 と Phase 14 の両方にある項目 (`M-n` の既定の値、`C-x C-n` など) は、片方に寄せる。
- この節の項目は、チェックボックスで進み具合を示す。項目を完了したら、各 Phase の項目と、この節の項目を、同じ変更で `[x]` にする (消さない)。この節の項目は、全て完了してから最後にまとめて削除する。この節の項目は未完了の数 (上の件数) には数えない。

## 実装順序の目安

Phase 1 から Phase 12 は完了。これからは、上の「Phase 22: 優先度つきの進め方」の順 (P0 から P3) で進める。

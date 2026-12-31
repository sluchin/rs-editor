# Scheme エディタプロジェクトガイド

## 概要
Tauri + React + Rust で構築された, Emacs のように使えるエディタで、Scheme の組み込みインタプリタを備えています (評価は `C-x C-e` と `M-:`)。

## 技術スタック
- **フロントエンド**: React 18 + TypeScript + Vite
- **バックエンド**: Rust + Tauri 2
- **ビルド**: Cargo + npm
- **開発**: フロントエンドと Rust バックエンド両方のホットリロード対応

## アーキテクチャ
フロントエンド（`src/` 内の React コンポーネント）は、Rust の核が描く内容 (frame) を出し、キーと文字を核に送ります (ミニバッファの入力と補完、サイドバーも持つ)。バックエンドは Cargo のワークスペース（ルートの `Cargo.toml`）で、エディタに頼らない Scheme の処理系のクレート `scheme/`（パーサ、評価器、組み込みの手続き、エラー、原子的な書き込み。エディタの操作は `Host` の trait に頼む）と、画面に頼まない核のクレート `core/`（`scheme/` を `rseditor_core::scheme` として再公開する。ターミナルの ncurses でも使う）と、Tauri のアプリ `src-tauri/`（画面のエディタのセッション、検索、ログ。`core/` を再公開する）に分けています。計画は docs/functions.md の「実装の計画」。ターミナルのアプリは `tui/`（ncurses。`cargo run -p rseditor-tui -- ファイル` で動く。画面のアプリも組み込んでいて、`rseditor -nw` が `tui/src/run.rs` の `run` を呼ぶ (Windows を除く)。キーと画面と問い（ミニバッファ）は `tui/src/`、基本のコマンドは `lisp/simple.scm`）。エディタの核（`Buffer`, `Editor`, 探す, 構文, 窓）は `core/src/`、評価器が核を直接動かす窓口は `core/src/scheme/editor_host.rs`。

- エディタの本体は Rust の核 (`core/`) にある。バッファ, ウィンドウ, キーの割り当て (`core/src/keymap.rs`), コマンドループ (`core/src/command_loop.rs`。画面とターミナルで共通), 編集のコマンド (Lisp の `lisp/*.scm` と, `core/src/` の組み込み) は全て核が持つ。画面 (TypeScript) は, 核の描く内容を出し, キーと文字を核に送るだけ (設計は `docs/core_migration.md`)。
- 画面のエディタは `src-tauri/src/session.rs` の `Session` (エディタ, 評価器, コマンドループ)。最初の入力 (Tauri のコマンド `session_input`, `src-tauri/src/front.rs`) で `session` のスレッドを起こし, 入力 (`Input`: キー, 確定した文字, クリックの位置, 高さ, コマンド) を順に処理する。処理のたびに, 描く内容 (`core/src/frame.rs` の `Frame`: ウィンドウの位置 (%) と見えている行 (`RowFrame`: 折り返し, 字句, リージョン, 強調, 括弧の強調, 行の印を済ませたもの), エコー領域, モードライン) を `frame` のイベントで送る。どこから表示するか (一番上の行) も核が決める (`FrameBuilder`。TUI と共通の行の作り方は `core/src/view.rs`)。本文の全体は, 文書のビューアが頼んだバッファ (`Input::Viewer`) だけを送る。入力が 30 秒 (`AUTO_SAVE_TIMEOUT`) 無ければ, 自動保存する。
- フレーム (`C-x 5`。`lisp/frames.scm`) は, ウィンドウの配置とタブの組。Lisp が `frame--publish` で一覧を核 (`Editor::set_frames`) に知らせ, `FrameBuilder::build_all` がフレームごとの描く内容を作る (一番上の行は, フレームとウィンドウごとに覚える)。画面のアプリは, `front.rs` の `Screens` が一覧に合わせて OS のウィンドウを開け閉めし (`F1` は `main`, ほかは `frame-F2`), 入力に送り元のフレームの名前を付ける (`Input::InFrame`)。`main` は閉じても隠すだけ (ターミナルと更新を持つため)。ターミナルのアプリは, 選んでいるフレームだけを描く。
- 最後のコミットから変わった行の印 (`diff-hl-mode`。初めから入) は `lisp/diff-hl.scm`。画面のアプリが, 入力を待つ間に 1 秒ごとに `diff-hl-tick` を呼び, 本文の版, ファイルの更新時刻, git の `index` と `logs/HEAD` の更新時刻のどれかが変わったバッファだけ `git diff` を動かす。印はバッファが位置で覚え (`Buffer::line_changes`), 画面は, 見えている行の `line_change` で描く。
- 綴りの確認 (`M-$`, `flyspell-mode`) は `lisp/ispell.scm`。外のプログラム (`aspell` など) の答えを `Editor::spelling` (`core/src/spell.rs` の `SpellTable`) が語ごとに覚え, 誤りの範囲は本文と表から計算する (`Buffer::misspellings`)。画面には, 見えている行の `underline` で送る。`flyspell-tick` は, 入力を待つ間に 1 秒ごとに, まだ分からない語だけを聞く。
- サーバー (`M-x server-start`, `rseditor --daemon`) と, 頼む側 (`rseditor --client`) は, Emacs の `server.el` と `emacsclient` に当たる。ソケットは `core/src/server.rs` (やり取りは Emacs と同じ書き方なので, `emacsclient -s` も使える), 頼む側は `core/src/client.rs`, 頼みに答えるのは `lisp/server.scm` の `server-tick`。頼みが届くと, 画面のアプリは `Input::Server` で起き, ターミナルのアプリは 1 秒ごとに見る。`--daemon` は, `main` のウィンドウを隠したまま始め, 最後のフレームを閉じても隠すだけにする (`frame--set-visible`)。
- 画面にしかできないこと (ミニバッファで聞く, `read-key`, 色とフォント, サイドバー) は, 核が `Bridge` (`scheme/src/host.rs`) で頼み (`editor-request` のイベント), 画面 (`src/App.tsx` の `perform`) が `editor_reply` で返事をする。キーの名前は Emacs の書き方 (`C-x`, `M-f`, `RET`。`src/lib/keys.ts` の `emacsKey`)。
- 画面の部品: `src/App.tsx` (frame を受けて, ウィンドウ, モードライン, ミニバッファを並べる), `src/components/ScreenView.tsx` (ウィンドウ 1 つ。核が送る見えている行を DOM の行に描くだけ。キーと IME の確定した文字は, カーソルの所に置いた入力欄で受け, クリックは見えている行と文字の位置 (`Input::Click`) で核に送る), `src/lib/session.ts` (frame の型, 入力を送る, 頼みを受ける), `src/components/Minibuffer.tsx` (ミニバッファの入力, 補完 (`src/lib/complete.ts`), 履歴 (`src/lib/history.ts`)), `src/components/ModeLine.tsx`, `src/components/MarkdownViewer.tsx` (文書のビューア。`.md` `.markdown` (Markdown)、`.adoc` `.asciidoc` `.asc` (AsciiDoc)、`.html` `.htm` `.xhtml` (HTML) のファイルのタブを右クリックして「ビューアを開く」。エディタの右に出す。Markdown は `src/lib/markdown.ts` の `markdown-it` で HTML にし、本文の HTML はエスケープする。AsciiDoc は `src/lib/asciidoc.ts` の `@asciidoctor/core` (初めて開くときに読む) で HTML にし、`sanitizeHtml` でスクリプトと、読み直すと意味の変わる要素を取る。HTML は、スクリプトを動かさず外にも接続しない `sandbox` の `iframe` に、そのまま出す。コードブロックの色と相対パスの画像は、バックエンドのコマンド `highlight_code` と `read_image` で付ける (結果は、ビューアが開いている間、覚える)。本文は、打つのが止まってから、出し直す)。
- シンタックスハイライト (Scheme, Emacs Lisp, C, C++, Rust, TypeScript, JavaScript, JSON, CSS, HTML, 設定ファイル) は, 核の `core/src/highlight/` が本文を字句に分けて返し (`tokenize`), 画面と TUI は種類を色にするだけ (下の C と C++ の項, と同じ仕組み)。Scheme と Emacs Lisp は `lisp.rs` (Emacs 30 の scheme-mode と emacs-lisp-mode の font-lock と同じ色分け。決まりは Emacs の `scheme-font-lock-keywords-2`, `lisp-el-font-lock-keywords-2` から取る) と, マクロの名前の表 `elisp_keywords.rs` (`emacs -Q` から作る)。言語は構文の方言で決まる。`emacs -Q --batch` で付けた色との比較は `tests/lisp-highlight/run.sh` (`npm run test:lisp-highlight`)。Rust は `rust.rs` (rust-lang/rust-mode の font-lock の正規表現を、同じ順で当てる)。比較は `RUST_MODE_DIR=<rust-mode の clone> npm run test:rust-highlight`。TypeScript は `typescript.rs` (emacs-typescript/typescript-mode の font-lock を同じ順で当てる。`paint.rs` は Rust と共通)。比較は `TS_MODE_DIR=<typescript-mode の clone> npm run test:ts-highlight` (Emacs の結果は `tests/ts-highlight/expected/` に入れてあり、`core/tests/test_highlight_typescript.rs` が Emacs 無しで比べる)。CSS (`css-mode`) は `css.rs` (Emacs 30 の `css-mode.el`。比較は `npm run test:css-highlight`)。HTML (`mhtml-mode`) は `html.rs` (`sgml-mode.el` と `mhtml-mode.el`。`<script>` は `js.rs`、`<style>` は `css.rs` を、Emacs と同じく行の単位で塗る。比較は `npm run test:html-highlight`)。JavaScript (`js-mode`) と JSON (`js-json-mode`) は `js.rs` (Emacs 30 の `js.el` の font-lock を同じ順で当てる)。比較は `npm run test:js-highlight` (Emacs の結果は `tests/js-highlight/expected/`、`core/tests/test_highlight_js.rs` が Emacs 無しで比べる)。設定ファイル (`.toml` と `Cargo.lock` の `conf-toml-mode`、`.gitmodules` と `.gitconfig` の `conf-unix-mode`) は `conf.rs` (Emacs の `conf-mode.el` の font-lock を、同じ順で当てる)。比較は `npm run test:conf-highlight` (Emacs の結果は `tests/conf-highlight/expected/`、`core/tests/test_highlight_conf.rs` が Emacs 無しで比べる)。メジャーモードの判定は核だけ (`lisp/files.scm` の `auto-mode-alist`、`core/src/mode.rs` の `Buffer::mode_info`。画面は `BufferFrame.mode` を使う)。括弧の強調 (show-paren-mode) は `core/src/paren.rs` (Emacs の `show-paren--default`)。`highlight-regexp` の色付けと字句の色付けは, 核が見えている行に入れ (`RowFrame` の `faces` と `tokens`), 画面 (`src/components/ScreenView.tsx`) が CSS のクラスにする。
- 画面 (TypeScript) の文字列 (メニュー、右クリック、ダイアログ) は、英語で書いて `t()` (`src/lib/i18n.ts`) に通す。翻訳は同じファイルの表 (日本語は `JA`) に足す。言語は、バックエンドのコマンド `ui_language` (環境変数 `LC_ALL`、`LC_MESSAGES`、`LANG` の順。`startup::locale_language`) で決め (取れなければ `navigator.language`)、翻訳が無ければ英語のまま出す (Lisp の docstring の翻訳は `po/*.po`)。ログ (`log::*`、`log.*`) の文は、翻訳せず、英語で書く (言語を切り替えない)。
- 字下げ (`core/src/indent.rs`), S 式と構文 (`core/src/sexp.rs`, `core/src/syntax.rs`), 段落 (`core/src/paragraph.rs`), 段落を詰める (`core/src/fill.rs`), kill-ring (`core/src/kill_ring.rs`), キーボードマクロ (`core/src/kbd_macro.rs`) は核にある。`emacs -Q --batch` の結果 (`core/tests/*.json`) と比べて確かめる。
- ファイルのコマンド (`C-x C-f`, `C-x C-s`, `C-x C-v`, `C-x i`, `C-x s`, `revert-buffer`, `recover-this-file`) は Lisp (`lisp/files.scm`)。分け方は Emacs と同じ: 組み込み (Rust の `core/src/files.rs`。Emacs の C に当たる) は, 本文とファイルの間で読み書きする `insert-file-contents`, `write-region` (原子的に書く。`scheme/src/atomic.rs` の `write_atomic`) と, 自動保存 (`#名前#`) の `do-auto-save` だけ。ファイルを開くこと (`find-file-noselect`。方言は `set-auto-mode` と `auto-mode-alist`), 保存すること (`basic-save-buffer`), バックアップ (`backup-buffer`。訪れてから初めて保存する前のファイルを, ハードリンクで `名前~` にする。作れなければ写す), 自動保存のファイルを消すこと, フック (`find-file-hook`, `after-save-hook`) は Lisp。dired (`C-x d`) は Lisp (`lisp/dired.scm`。一覧は `ls -al` の出力から作る)。ブックマークは `lisp/bookmark.scm` (保存は `~/.rseditor.d/bookmarks`)。
- Lisp の評価: 評価器は, エディタの操作を `Host` (`scheme/src/host.rs`) に頼む。核の操作は `EditorHost` (`core/src/scheme/editor_host.rs`) が核を直接動かし, 画面の要る操作だけを画面 (アプリは `Bridge`, ターミナルは `tui/src/ui.rs`, テストは偽の `Host`) に渡す。位置は Emacs と同じく 1 から数え, 文字 (Unicode のコードポイント) で数える (画面に送る見えている行の中の位置は, 行の文字の位置)。フック (`add-hook`, `run-hooks`) は `scheme/src/hooks.rs`。
- バッチモード (`rseditor-tui --batch`, `rseditor --batch`。`emacs --batch` と同じ: `-l`, `--eval`, `-f`, `--script`, ファイル。実装は `tui/src/batch.rs`) は、画面を使わずに引数の順に動かす。`princ` などは標準出力 (出力先は `EditorHost::set_output`)、`message` は標準エラー出力、`(kill-emacs N)` で終了コード、エラーは 255。Emacs との比較試験は `tests/batch/run.sh` (`npm run test:batch`。仕様は `docs/batch_test.md`)。
- `Mutex` は `.lock_recover()` (`scheme/src/sync.rs` の `LockExt`) で取る (`lock().unwrap()` は使わない)。評価は別のスレッドで動かし、panic は評価器が捕まえるので、ロックが poisoned のままだと、以後のキーが全て失敗するため。
- 自動保存は、入力が 30 秒止まったとき (`files::AUTO_SAVE_TIMEOUT`。画面のアプリと、ターミナルの `Screen::wait_key`) と、画面から読んだキーが 300 個になったとき (`files::note_key`。画面とターミナルの両方) に行う。キーボードマクロの繰り返しは、`C-g` で止まる (画面のアプリは `Front::interrupted`、ターミナルは `Screen::interrupted`)。保存の前に、ファイルの更新時刻 (`verify-visited-file-modtime`) を確かめる。
- ファイルの錠 (`.#名前`) は `scheme/src/filelock.rs`。`Buffer::ensure_writable` が取り, ほかのプロセスが持っていれば `file-locked` のエラーを返して, `EditorHost` が聞く。`create-lockfiles` は, 評価器がエディタの操作の前に知らせる (`EditorRef`)。
- 初期設定ファイルは `~/.rseditor` (無ければ `~/.rseditor.d/init.scm`, それも無ければ `~/.config/rseditor/init.scm`。読んだファイルは `user-init-file`。画面のエディタは `Session::load_init` で読み, 失敗は `*Warnings*` とエコー領域に出す)。ファイル, 時刻, 正規表現の組み込みの手続き (`load`, `require`, `read-file-string`, `regexp-match-positions`, `make-temp-file`, `grep` など) は `scheme/src/system.rs`。`load` と `require` は `load-path` (始めは `~/.rseditor.d/lisp`, `~/.rseditor.d`) から探す。色とフォント (`set-background-color`, `set-frame-font`) は `src/lib/theme.ts` で, CSS の変数 (`src/index.css`) に置く (背景が暗いと, Emacs の暗い背景の face の色にする)。
- `M-x grep` は外のコマンドを使わず, Lisp (`lisp/compile.scm`) が `rust-grep` (core の `system.rs`) で探す。結果のバッファ (`*grep*`) もここで作り, `RET` は `local-set-key`, `M-g n`, `M-g p` は `next-error` など。Tauri も TUI も `loadup` で読む。
- サイドバーのプロジェクトのツリー (`F8`。Lisp のコマンド `project-tree` が画面に `toggle-project-tree` を頼む) は `src/components/ProjectTree.tsx`。根は `search.rs` の `project_root` (`.git` のある所)。押してもフォーカスを取らない (`F9` の `project-tree-focus` で、キーで動かすために移す)。
- howm の Scheme 版は `lisp/howm.scm` (`(require 'howm)` で読む)。テストは `core/tests/test_howm.rs` と `tests/lisp/test_howm.scm` (どちらも偽のエディタ (`core/tests/common/mod.rs`) の上で動かす)。
- org-lint の Scheme 版は `lisp/org-lint.scm` (`(require 'org-lint)`)。構文木を作らず、行を種類に分けて (`org-lint--scan`)、その上でチェッカーを動かす。移していないチェッカーは `org-lint-unsupported-checkers`。Emacs の結果との比較は `tests/org-lint/run.sh` (`npm run test:org-lint`)、テストは `core/tests/test_org_lint.rs` と `tests/lisp/test_org_lint.scm`。
- シンタックスハイライト (C と C++) は、核の `core/src/highlight/` (字句解析器 `mod.rs`、宣言の名前 `decl.rs`、言語の表 `lang.rs`)。`c-mode` と `c++-mode` は、方言を増やさず、`Buffer::mode_name` で決める。結果は `Buffer::token_spans` (本文の版で覚える)、Lisp の `(token-spans)`、画面 (Tauri) は見えている行の `RowFrame.tokens` (`core/src/frame.rs`) と `src/components/ScreenView.tsx`、TUI は `Cell.token` と `tui/src/screen.rs` の `token_style`。Emacs の `c-mode` との比較は `tests/c-highlight/run.sh` (`npm run test:c-highlight`)、設計は `docs/c_highlight_design.md`。
- Org mode の Scheme 版は `lisp/org.scm` (`(require 'org)` で読む。Emacs の org 9.7.11 の動きに合わせる)。テストは `core/tests/test_org.rs` と `tests/lisp/test_org.scm`。色は `highlight-regexp` の face (`src/styles/CodeEditor.css` の `cm-face-*`)、開け閉めは `outline-flag-region` (核が隠す。`Buffer::set_invisible`)。
- ERT (`ert-deftest`, `should` など) は `scheme/src/ert.rs`。特別な形は `ert::special_form`, `M-x ert` のコマンドは Scheme の `PRELUDE` で定義する。`tests/*.scm` は `core/tests/test_lisp_ert.rs` が走らせる (`npm run test:scheme`)。
- 起動のときに読む Lisp (Emacs の loadup.el に当たる) は `core/src/scheme/loadup.rs` に並べる (`lisp/subr.scm` (`y-or-n-p` など), `lisp/window.scm` (`switch-to-buffer`), `lisp/files.scm` (`find-file`, `save-buffer` など), `lisp/help-fns.scm` (`C-h f`))。ビルドのときに埋め込み, `loadup::evaluator` で評価する (`Evaluator::new` は, エディタの Lisp を読まない)。コマンドは, 引数を省くと (キーと M-x から呼ぶと), ミニバッファで聞く (`read-file-name` など)。
- docstring は英語で書く (関数は引数の後の文字列, 変数は `(define name value "doc")` の 3 つ目)。翻訳は `po/ja.po` (gettext の PO 形式. `msgctxt` は `function:名前` か `variable:名前`)。docstring を変えたら `npm run po:update` (`tools/po/update.py`) で `po/rseditor.pot` と各言語の PO を作り直し, 訳す (変わった翻訳は `fuzzy` になる)。`npm run check` の `po:check` が, 作り直し忘れを見つける。手順は `docs/po.md`。Rust は, ビルドのとき (`scheme/build.rs`) に PO を `.mo` に変えて埋め込み, `scheme/src/po.rs` が `gettext` の crate で読んで, `documentation` が変数 `help-language` の言語の翻訳を返す。ヘルプの組み込みの手続き (`documentation`, `help-function-arglist`, `mapatoms`, `symbol-file` など) は `scheme/src/help.rs`。
- `docs/functions.md` の「Emacs の組み込みのコマンドと, エディタの基本のコマンド」は, `tools/emacs-commands/run.sh` で作る (`emacs -Q --batch` で, C で書いたコマンドと, エディタの基本の Lisp のコマンドと, 既定のキーを書き出し, rs-editor で実装済みかを書く)。印 (`<!-- emacs-commands:begin -->`) の間は, 手で直さない。
- `src/` 全体のカバレッジを 100% に保つ (`vite.config.ts` の `thresholds`)。Rust (`core/` と `src-tauri/`) も 100% に保つ (`npm run coverage` の `cargo tarpaulin --workspace --fail-under 100`。CI の `coverage` のジョブも同じ)。フロントエンドのテストは `tests/frontend/` に, `src/` と同じ構成で置く (Lisp の ERT のテストは `tests/lisp/`) (`src/lib/keys.ts` のテストは `tests/frontend/lib/keys.test.ts`。`src/` は `@/` で参照する)。Rust のテストは各クレートの `tests/` (`core/tests/`, `src-tauri/tests/`) に置き, `lib.rs` から公開した関数を呼ぶ。画面の部品のテストは, jsdom の上で行う (位置を測る `getBoundingClientRect` と `caretRangeFromPoint` は, 偽物にする)。

## 開発ワークフロー
- **開発サーバーを起動**: `npm run tauri:dev` — フロントエンドと Rust は両方とも変更時に自動リロード
- **テスト**: `npm run test`（`tests/frontend/` の Vitest）と `npm run test:scheme`（`tests/lisp/*.scm` の ERT）と `cargo test --workspace`
- **環境の準備**: Docker を使わないときに必要な道具とパッケージは `docs/setup.md`。
- **Markdown のチェック**: `npm run format:markdown:check` (`markdownlint-cli2`。直すときは `npm run format:markdown`)。`npx markdownlint` は別のパッケージ名なので動かない。`npm install` をしていない環境では, `sudo npm install -g markdownlint-cli2` で入れて, `markdownlint-cli2 docs/functions.md` のようにファイルを指定して動かす。
- **フォーマット + リント**: `npm run check`（format:check、lint、test を実行 — CI ゲート）
- CI は `main` へのすべてのプッシュ/PR で同じ内容を実行

## 機能の追加

### Scheme 組み込み関数の追加
手続きは, 名前と関数の組を, モジュールごとの `register` に書く (`register!`。登録表は `scheme/src/registry.rs`)。数, リスト, 文字列, エディタの基本は `scheme/src/builtins.rs`, ファイルと時刻と正規表現は `system.rs`, フックは `hooks.rs`, ERT は `ert.rs`, ヘルプは `help.rs`, エディタの操作は `editor_ops.rs`:
1. 関数 `fn name(machine: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error>` を書く (引数は `fixed`, `number`, `string` などで取り出す)。`Value` の結果か, エラーを返す。1 つの関数を複数の名前に使うときは, `name` で分ける
2. そのモジュールの `register` に `"手続きの名前" => 関数,` を足す (評価器は, 起動のときに, 登録表の全ての名前を一番外側の環境に定義する。同じ名前を 2 回登録すると, 起動のときに失敗する)
3. docstring (英語) を `scheme/src/builtin_docs.rs` の表に足す (名前の順。無いと `core/tests/test_builtin_docs.rs` が失敗する)。Emacs に同じ名前があって動きが同じなら, 表は要らない (`python3 tools/emacs-commands/builtin_docs.py` が `emacs_docs.rs` に書く。動きが違うときは, `builtin_docs.rs` に書く)
4. 特別な形 (引数を評価しないもの) は, `scheme/src/evaluator.rs` の `special_form()` に追加

### UI の更新
`src/` 内のコンポーネントを編集:
1. コンポーネントは `src/components/` に配置
2. スタイルは `src/styles/` に配置
3. エディタのコマンドは画面に置かない (Lisp か核に置く)。画面にしかできない操作は, `App.tsx` の `perform` に足す

### Tauri コマンド
React から呼び出し可能な新しいバックエンド関数を追加:
1. `src-tauri/src/commands.rs` に `#[tauri::command]` 関数を追加 (本体は普通の関数にして, `src-tauri/tests/` から呼べるようにする)
2. `src-tauri/src/lib.rs` の `.invoke_handler(tauri::generate_handler![...])` リストに追加
3. React から呼び出し: `await invoke('function_name', { arg: value })` (`src/lib/fileOps.ts` や `src/lib/session.ts` のように, 関数で包む)

## 現在の実装状況

### 実装済み
- ✅ パーサ: リスト、シンボル、数値、文字列、ブール値、`'`
- ✅ 算術演算と比較: +, -, *, /, =, <, >, <=, >=, abs, min, max, quotient, remainder, modulo
- ✅ 制御フロー: if, cond, case, and, or, when, unless
- ✅ 変数バインディング: define, set!, let (名前付きも), let*, letrec
- ✅ lambda (残りの引数も)、末尾の呼び出し
- ✅ マクロ: define-syntax (syntax-rules)
- ✅ リスト操作: quote, list, car, cdr, cons, append, length, map など
- ✅ 型チェック: number?, string?, symbol? など
- ✅ エディタの操作と, Lisp でのカスタマイズ (define-command, global-set-key, local-set-key, 初期設定ファイル `~/.rseditor`, load)
- ✅ ファイル, 時刻, 正規表現, 文字列の組み込みの手続きと, 色とフォントの設定
- ✅ howm の Scheme 版 (`lisp/howm.scm`) と, ERT (Scheme のテスト)
- ✅ Org mode の Scheme 版 (`lisp/org.scm`)
- ✅ `M-x grep` (エディタが探す) と, サイドバーのプロジェクトのツリー
- ✅ 評価: カーソルの前の S 式 (`C-x C-e`) と, ミニバッファに入力した式 (`M-:`)。結果はミニバッファに出す
- ✅ 画面のエディタを Rust の核で動かす (画面は frame を描き, キーを送るだけ)
- ✅ エラーハンドリングと表示
- ✅ ダークテーマ UI
- ✅ シンタックスハイライト (Emacs の scheme-mode と emacs-lisp-mode と同じ色分け) と, ファイルの名前の補完
- ✅ 字下げ (Emacs の scheme-mode と emacs-lisp-mode と同じ) と, 括弧の強調

### TODO
- [x] ドット対 (リストは, 今は要素の配列を共有する `List` (`value.rs`) で持つ。写すこと, `cdr`, `cons` (前の空きを使う) は, 配列を写さない)
- [x] エディタ内のコメント（既にパースされているが）
- [x] 行番号付きのより良いエラーメッセージ

## ビルドと配布

```bash
# 開発
npm run tauri:dev

# 現在のプラットフォーム用にビルド
npm run tauri:build

# ビルドされたアプリの場所
target/release/rseditor  # または Windows では .exe, macOS では .app
```

## ヒント

- フロントエンドのホットリロードは Vite 開発サーバーを経由して機能
- Rust コードの変更はアプリのリロードが必要（自動的に発生）
- エラーをチェック: Tauri アプリで Ctrl+Shift+I
- Rust のコンパイルは最初のビルドでは遅くなる可能性がある

## コミットガイドライン

- コミットメッセージは英語で記述
- **件名は、Conventional Commits の形式で書く**: `type(scope): description`。scope (括弧を含む) は、省略できる。description は、英語で、命令形 (例: `feat(scheme): Add the string functions to the evaluator`)。
  - type は、次のどれか。
    - `feat`: 機能の追加
    - `fix`: バグの修正
    - `docs`: 文書とコメントだけの変更 (`*.md`、`docs/`、TSDoc、Rust の `///` コメント)
    - `style`: 整形、規約の適用 (動作を変えない)
    - `refactor`: 動作を変えない、書き換え
    - `test`: テストだけの変更
    - `build`: ビルドと、開発環境 (`package.json`、`vite.config.ts`、`tsconfig*.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`) の変更
    - `ci`: CI (`.github/`) の変更
    - `chore`: そのほかの雑務 (最初のコミット、`.gitignore`、依存パッケージの更新 (`package-lock.json`) など)
  - scope は、変更の場所: `editor` (`src/` のエディタの画面)、`scheme` (`scheme/` の Scheme の処理系と、核につなぐ `core/src/scheme/`)、`backend` (`src-tauri/` のそれ以外)、`deps` (依存パッケージの更新)。複数にまたがるときは、省略する。
  - 互換性を壊す変更は、type (または scope) の直後に、感嘆符を付ける (Conventional Commits の仕様のとおり)。
  - 複数の type にまたがるときは、変更の中心になる type にする。
- 件名のあとに空行を 1 行入れて、本文を書く。本文はダッシュ/ハイフンで始まる箇条書き (例: `- Fix bug in parser`)。箇条書きの各行の間には、空行を入れない
- コミットメッセージに `Co-Authored-By` または Claude 帰属行を含めない
- **rebase したあとの push は、`git push --force-with-lease --force-if-includes origin <ブランチ名>` で行う** (`--force` は使わない。リモートに、手元に取り込んでいないコミットがあれば、push は失敗する)。ユーザーに依頼されたときだけ、push する。

### Git 設定

```bash
git config user.name "Tetsuya Higashi"
git config user.email "996846+sluchin@users.noreply.github.com"
```

## テストの規約

- **Rust のテストは, 各クレートの `tests/` (`core/tests/`, `tui/tests/`, `src-tauri/tests/`) にファイルを分けて置く** (本番のソースの中に `#[cfg(test)] mod tests` を書かない). ファイルの名前は `test_<対象のモジュール>.rs`. テストが呼ぶ関数は `pub` にする.

## 開発ルール

- Markdown (`*.md`) の日本語の文章は、句読点に「、」「。」を使う (「,」「.」は使わない)。インラインコード・コードブロック・URL・ファイル名・数値 (`1.2.0`、`1,000`) は対象外。
- Markdown のコードブロック (3 つのバッククォートで囲んだ部分) の中の日本語は、ソースのコメントと同じく、句読点に「, 」「.」を使う。記号は、なるべく半角にする (`()` `""` `->` `<-` `~` `x` `>=` など)。罫線の図 (`─` `│` `▶` など) の中の矢印は、図がずれるので、そのままにする。見出しや番号付きリストの「1.」の形は変えない。`docs/` の生成物と、この `CLAUDE.md` は対象外。
- Markdown (`*.md`。この `CLAUDE.md` を除く) には、AI の目線の記述を書かない。読み手 (人) に向けて、事実、仕様、手順だけを書く。「承認されたら実装します」「教えてください」「提案します」のような、AI からの依頼や約束、作業の報告、「Claude が」のような書き手の記述は、会話で伝えて、ファイルには残さない。
- Markdown (`*.md`) と、ソースのコメントを書く・直すときは、本多勝一著『日本語の作文技術』の原則 (修飾語の順序、ねじれのない係り受け、簡潔な一文一義など) を、厳密に守って、文章をブラッシュアップする。
  - 修飾語は、長いものを前に、短いものを後ろに置く。句点・読点は、係り受けを区切る所だけに打つ (余分な読点を入れない)。
  - 主語と述語を対応させて、ねじれをなくす。1 つの文には、1 つのことだけを書く (長い文は、分ける)。
  - 冗長な説明、くり返し、読み手の役に立たない補足は、削る。

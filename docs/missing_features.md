# 未実装の Emacs デフォルト機能

rs-editor が、Emacs の初期状態 (`emacs -Q`) の機能のうち、実装しているものと、まだ実装していないものの一覧です。
キーの一覧は [keybindings.md](keybindings.md)、dired との比較は [dired_vs_rs_filer.md](dired_vs_rs_filer.md) にあります。

## ✅ 実装済み

### カーソル移動

- C-f, C-b - 前後に移動
- C-n, C-p - 上下に移動 (続けて押すあいだ、桁を保つ)
- C-a, C-e - 行の開始・末尾
- M-f, M-b - 単語単位の移動
- M-<, M-> - バッファの先頭・末尾
- C-v, M-v - ページ単位のスクロール
- C-l - 画面を中央にスクロール (続けて押すと、上、下)
- M-g g - 指定行へジャンプ
- M-m - 行の字下げの後ろへ (back-to-indentation)
- M-{, M-} - 段落の移動 (backward-paragraph, forward-paragraph)
- M-a, M-e - 文の移動 (backward-sentence, forward-sentence)
- C-x C-n - 上下に移るときの桁を決める (set-goal-column)
- C-M-f, C-M-b - S 式単位の移動
- C-M-u, C-M-d - リストの外と中へ (backward-up-list, down-list。M-x up-list)
- C-M-a, C-M-e - defun の始めと終わり (beginning-of-defun, end-of-defun)

### 削除・編集

- C-d - 1 文字削除
- C-k - 行削除 (kill-line。続けたキルは 1 つにつなげる)
- M-d, M-DEL - 単語削除 (kill-word, backward-kill-word)
- C-M-k - S 式削除 (kill-sexp)
- M-k - 文の削除 (kill-sentence)
- C-w, M-w - 選択範囲の削除とコピー (kill-region, kill-ring-save)
- C-y - 貼り付け (yank)
- M-y - 別の削除内容を貼り付け (yank-pop)
- C-t, M-t, C-x C-t - 文字、単語、行の入れ替え
- M-u, M-l, M-c - 単語の大文字・小文字
- C-x C-u, C-x C-l - リージョンの大文字・小文字 (upcase-region, downcase-region)
- C-q - キーをそのまま入れる (quoted-insert)
- M-= - 行、文、単語、文字の数 (count-words-region. M-x count-words)
- C-x r k, C-x r y, C-x r t - 矩形 (kill-rectangle, yank-rectangle, string-rectangle)
- C-x r s, C-x r i - レジスタ (copy-to-register, insert-register. 文字だけ)
- C-x r m, C-x r b - ブックマーク (bookmark-set, bookmark-jump)
- C-o - 改行を入れる (open-line)
- M-; - コメントの付け外し (comment-dwim)
- M-/ - 単語の補完 (dabbrev-expand。今のバッファの中だけを探す)
- M-z - 文字までキル (zap-to-char)
- M-q - 段落を詰める (fill-paragraph。Lisp ではコメントを詰める。文字列は詰めない)
- M-SPC, M-\, M-^, C-x C-o - 空白と空の行を消す (just-one-space, delete-horizontal-space, delete-indentation, delete-blank-lines)
- C-/, C-x C-/ - Undo / Redo (バッファごと)

### 改行と字下げ

- RET, C-j - 改行 (RET は字下げもする)
- TAB, C-M-q, C-M-\ - 字下げ (Emacs の scheme-mode と emacs-lisp-mode と同じ計算)
- 括弧の強調 (show-paren-mode)、シンタックスハイライト (font-lock)

### リージョン選択

- C-SPC - マーク設定 (移動で範囲が広がる。transient-mark-mode)
- C-x C-x - カーソルとマークの入れ替え
- C-x h - バッファ全体選択
- M-@, C-M-SPC, C-M-h - 単語、S 式、defun を選ぶ (mark-word, mark-sexp, mark-defun)

### 検索と置換

- C-s, C-r - 前方・後方検索 (isearch)
- C-M-s, C-M-r - 正規表現の検索
- isearch 中の C-w, M-y, M-p, M-n - 単語とキルした文字の取り込み、検索の履歴 (isearch-yank-word-or-char, isearch-yank-pop-only, isearch-ring-retreat, isearch-ring-advance)
- M-%, C-M-% - 置換 (query-replace, query-replace-regexp)。 M-x replace-string, replace-regexp

### ファイル操作

- C-x C-f - ファイルを開く (find-file。Tab でファイルの名前を補完)
- C-x C-s - 保存 (save-buffer)
- C-x C-w - 別のファイルに保存 (write-file)
- C-x C-v - 別のファイルを開き直す (find-alternate-file)
- C-x i - ファイルの中身を入れる (insert-file)
- C-x s - 変更したバッファを保存 (save-some-buffers)
- M-x revert-buffer, M-x recover-this-file - ファイル、自動保存のファイルから読み直す
- 自動保存 (`#名前#`) と、バックアップ (`名前~`)
- C-x d - ディレクトリの一覧 (dired。ファイルを開く、マーク、削除、コピー、リンク、属性、シェルのコマンドなど。サブディレクトリを足すことは無い)

### バッファ管理

- C-x b - バッファ切り替え
- C-x k - バッファを閉じる
- C-x C-b - バッファ一覧
- C-x C-c - 終了 (保存していないバッファがあれば確認)

### ウィンドウ

- C-x 2, C-x 3 - ウィンドウを分ける
- C-x o, C-x 0, C-x 1 - ウィンドウを移る、消す、ほかを消す

### Lisp

- C-x C-e, M-: - 式の評価 (eval-last-sexp, eval-expression)
- 初期設定ファイル (`~/.rseditor`。無ければ `~/.rseditor.d/init.scm`、`~/.config/rseditor/init.scm`)、Lisp で作るコマンド (define-command) とキー (global-set-key, local-set-key)、load, require, load-path
- 色とフォント (set-background-color, set-foreground-color, set-frame-font, set-face-attribute)
- howm (`lisp/howm.scm`。`(require 'howm)` で読む。M-x howm, C-c , ,)
- ERT (`ert-deftest`、`should`、`M-x ert`。`tests/lisp/*.scm` は `npm run test:scheme`)

### 検索とプロジェクト

- M-x grep (外のコマンドを使わずエディタが探す)、`*grep*` の RET (compile-goto-error)、M-g n, M-g p, C-x ` (next-error, previous-error)
- F8, M-x project-tree - 左のサイドバーの、プロジェクトのファイルのツリー

### ヘルプ (実装済み)

- C-h k - キーの説明 (describe-key)
- C-h b - キーの割り当ての一覧 (describe-bindings)

### 前置引数とマクロ

- C-u, M-0 から M-9 - 前置引数
- C-x (, C-x ), C-x e - キーボードマクロ

### その他

- M-x - コマンド実行 (Tab で補完)
- ミニバッファの M-p, M-n - 入力の履歴 (previous-history-element, next-history-element)
- C-g - キャンセル (keyboard-quit)

---

## ❌ 未実装

### 編集

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x r c` / `C-x r o` / `C-x r M-w` など | clear-rectangle など | そのほかの矩形の操作 |
| `C-x SPC` | rectangle-mark-mode | 矩形を選ぶ |
| `C-x r SPC` / `C-x r j` / `C-x r r` / `C-x r n` / `C-x r +` | point-to-register など | 位置、矩形、数のレジスタ |
| `C-x r l` | bookmark-bmenu-list | ブックマークの一覧 |
| `C-x n n` / `C-x n w` | narrow-to-region / widen | ナローイング |

### 移動

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-M-n` / `C-M-p` | forward-list / backward-list | リストの単位の移動 |
| `C-x .` | set-fill-prefix | 段落の行の始めの文字を決める (段落の移動と `M-q` で使う) |

### ファイル・バッファ・ウィンドウ

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x ^` / `C-x {` / `C-x }` / `C-x +` | enlarge-window など | ウィンドウの大きさ |
| `C-M-v` | scroll-other-window | ほかのウィンドウをスクロール |
| `C-x 4 ...` / `C-x 5 ...` | find-file-other-window など | ほかのウィンドウ、フレームで開く |
| dired の中のキー | dired-find-file など | dired での、ファイルを開く、マーク、削除、コピーなど (サブディレクトリを足すこと、圧縮、wdired は無い) |

### 検索

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `M-s o` | occur | 合う行の一覧 |
| `M-s .` | isearch-forward-symbol-at-point | カーソルの記号を検索 |

### ヘルプ (未実装)

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-h f` / `C-h v` | describe-function / describe-variable | 関数、変数の説明 |
| `C-h m` / `C-h a` / `C-h i` | describe-mode / apropos-command / info | モードの説明、コマンドの検索、マニュアル |

### モードとそのほか

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `<insert>` | overwrite-mode | 上書き |
| `C-x C-q` | read-only-mode | 読み込み専用 |
| - | auto-fill-mode / display-line-numbers-mode / visual-line-mode | 自動の折り返し、行番号、見た目の行 |
| `C-x C-+` / `C-x C--` | text-scale-adjust | 文字の大きさ |
| - | shell / eshell / compile / rgrep | 外部のプログラム (`grep` は、実装済み) |
| `C-x v ...` | vc-* | バージョン管理 |
| `M-$` | ispell-word | 綴りの確かめ |

---

## 削除された機能

括弧の自動補完は IDE 固有の機能で、Emacs の既定には無い。括弧の強調は、Emacs の既定 (show-paren-mode) なので、作り直した。

### 削除したもの

- ❌ **シンタックスハイライト** (`schemeTokenizer.ts`) - 核の字句解析 (`core/src/highlight/lisp.rs`. Scheme と Emacs Lisp) で作り直した (Emacs の既定の font-lock と同じく、色を付ける)
- ❌ **括弧マッチハイライト** (`findMatchingBracket`、`findUnmatchedClose` from `bracketMatch.ts`) - Emacs の show-paren-mode と同じく、`showParen.ts` で作り直した
- ❌ **括弧自動補完** (`bracketAutoClose.ts`) - IDE 固有機能
- ❌ **REPL コンポーネント** (`REPL.tsx`) - 評価は Emacs と同じく `C-x C-e` と `M-:` で行い、結果をミニバッファに出す

### 保持したもの

- ✅ **S-expression ナビゲーション** (`forwardSexp`、`backwardSexp`、`killSexp`) - Emacs Lisp に対応する機能

---

## まとめ

rs-editor は、Emacs の基本的な編集 (移動、kill-ring、Undo/Redo、検索と置換、ファイル、バッファ、ウィンドウ) と、Lisp のモード (字下げ、色、括弧の強調、評価) を実装しています。

次の候補は、よく使い、手間の小さいものから:

1. Lisp の移動: `C-M-n`、`C-M-p`
2. ヘルプ: `C-h f`、`C-h v`
3. Dired の中のキー (`RET` で開く、`^` で親へ、`g` で作り直す)

# キーバインド一覧

rs-editor のキーバインド (ショートカット) 一覧です。Emacs スタイルのキーバインドに準拠しています。

## 記号について

- `C-x` : Control キーを押しながら x キー
- `M-x` : Alt/Meta キーを押しながら x キー
- `C-M-x` : Control と Meta を同時に押しながら x キー
- `'` : クォート記号 (`'(+ 1 2)` = `(quote (+ 1 2))` と等価)

## カーソル移動

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-f` | forward-char | 1 文字進む |
| `C-b` | backward-char | 1 文字戻る |
| `C-n` | next-line | 次の行へ |
| `C-p` | previous-line | 前の行へ |
| `C-a` | beginning-of-line | 行の開始へ |
| `C-e` | end-of-line | 行の末尾へ |
| `M-f` | forward-word | 1 単語進む |
| `M-b` | backward-word | 1 単語戻る |
| `M-<` | beginning-of-buffer | バッファの先頭へ |
| `M->` | end-of-buffer | バッファの末尾へ |
| `C-v` | scroll-up-command | 1 画面先へ (カーソルの行を画面の上に) |
| `M-v` | scroll-down-command | 1 画面前へ (カーソルの行を画面の下に) |
| `C-l` | recenter-top-bottom | カーソルの行を画面の中央へ (続けて押すと、上、下の順) |
| `M-g g` / `M-g M-g` | goto-line | 入れた行へ移動 |
| `M-m` | back-to-indentation | 行の字下げの後ろへ |
| `M-}` / `M-{` | forward-paragraph / backward-paragraph | 次の段落の後ろ・前の段落の前へ (段落は、空白だけの行で分ける。scheme-mode では空の行だけ) |
| `M-e` / `M-a` | forward-sentence / backward-sentence | 文の終わり・始めへ (文の終わりは、`.` などの後に空白 2 つか行の終わり。`。` などは、そのまま。段落の終わりも文の終わり) |
| `C-x C-n` | set-goal-column | 今の桁を、上下に移るときの桁にする (`C-u C-x C-n` で止める) |

`C-n` / `C-p` は、続けて押すあいだ、始めの桁を保ちます。

## S式移動 (Scheme 特化)

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-M-f` | forward-sexp | 次の S 式へ移動 |
| `C-M-b` | backward-sexp | 前の S 式へ移動 |
| `C-M-u` | backward-up-list | 外のリストの始めへ (文字列の中では、文字列の中のリストを見て、無ければ文字列の始めへ)。`M-x up-list` は外のリストの終わりへ |
| `C-M-d` | down-list | 次のリストの中へ |
| `C-M-a` / `C-M-e` | beginning-of-defun / end-of-defun | defun (行の始めの開く括弧から始まる式) の始め・終わりへ |

S 式は、Emacs 30 の構文表 (Fundamental モード、emacs-lisp-mode, scheme-mode) で読みます。文字列とコメント (`;`, Scheme の `#| |#`) の中の括弧は数えません。括弧が合わなければ、動かずに知らせます (`No next sexp` など)。

## 削除・編集

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-d` | delete-char | カーソル位置の文字を削除 |
| `C-k` | kill-line | 行を削除 (kill-ring に保存。行末では改行を削除) |
| `M-d` | kill-word | 次の単語を削除 (kill-ring に保存) |
| `M-DEL` | backward-kill-word | 前の単語を削除 (kill-ring に保存) |
| `C-w` | kill-region | 選択範囲を削除 (kill-ring に保存) |
| `M-w` | kill-ring-save | 選択範囲をコピー (kill-ring に保存) |
| `C-y` | yank | kill-ring から貼り付け |
| `M-y` | yank-pop | kill-ring の別の内容を貼り付け |
| `C-t` | transpose-chars | 隣同士の文字を入れ替え |
| `M-t` | transpose-words | 前の単語と後ろの単語を入れ替え |
| `C-x C-t` | transpose-lines | 今の行と前の行を入れ替え |
| `M-;` | comment-dwim | コメントを付ける (リージョンがあれば、行をコメントにする・外す。コメントがあれば、コメントへ動く) |
| `M-/` | dabbrev-expand | 前の単語を、バッファの中の単語で補完 (続けて押すと、次の候補) |
| `C-x C-u` / `C-x C-l` | upcase-region / downcase-region | リージョンを大文字・小文字にする |
| `C-q` | quoted-insert | 次に押すキーを、そのまま入れる (`C-q C-a` で制御文字。`C-q 1 0 1` のように、8 進数で文字のコードも入れられる。制御文字は `^A` のように出す) |
| `M-=` | count-words-region | リージョンの行、文、単語、文字の数を出す (`M-x count-words` は、リージョンが無ければバッファ全体) |
| `M-z` | zap-to-char | 次に押す文字までをキル (その文字を含む。前置引数があれば、その数だけ先の文字まで) |
| `M-q` | fill-paragraph | 段落を 70 桁に詰める (Lisp では、コメントの段落) |
| `M-SPC` | just-one-space | カーソルの前後の空白を 1 つにする |
| `M-\` | delete-horizontal-space | カーソルの前後の空白を消す |
| `M-^` | delete-indentation | 今の行を前の行につなげる (つないだ所の空白は 1 つ。括弧の内側は空白なし) |
| `C-x C-o` | delete-blank-lines | 空の行を消す (続く空の行は 1 行にする。1 行だけなら消す。空でない行では、後ろの空の行を消す) |
| `M-u` | upcase-word | 次の単語を大文字に |
| `M-l` | downcase-word | 次の単語を小文字に |
| `M-c` | capitalize-word | 次の単語の先頭を大文字に |
| `C-o` | open-line | カーソルを動かさずに改行を入れる |
| `C-/` / `C-_` / `C-x u` | undo | 操作を取り消す |
| `C-x C-/` | redo | 操作をやり直す |
| `C-M-k` | kill-sexp | 次の S 式を削除 |
| `M-k` | kill-sentence | 文の終わりまでを削除 (kill-ring に保存) |

## 改行と字下げ

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `RET` / `C-m` | newline | 改行して、新しい行を字下げする (前の行の字下げも直し、前の行の終わりの空白を消す。 Emacs の electric-indent-mode) |
| `C-j` | electric-newline-and-maybe-indent | 改行だけを入れる (字下げしない) |
| `TAB` / `C-i` | indent-for-tab-command | 行を字下げする (リージョンがあれば、リージョンの行を)。 Fundamental モードでは、前の行の次の字下げの位置まで空白を入れる |
| `C-M-q` | indent-sexp | カーソルの後ろの S 式の、2 行目からを字下げする (Lisp だけ) |
| `C-M-\` | indent-region | リージョンの行を字下げする |

字下げは、Emacs 30 の scheme-mode と emacs-lisp-mode と同じです (`lisp-indent-function` の指定、コメントの `;` と `;;` と `;;;`)。Emacs の既定のとおり、タブを使い、タブの幅は 8 です。ファイルの 1 行目の `-*- indent-tabs-mode: nil; tab-width: 4 -*-` で変えられます。

カーソルの前の閉じる括弧か、後ろの開く括弧と、対になる括弧に色を付けます (Emacs の show-paren-mode)。対が無いか、括弧の種類が違えば紫にします。

続けてキルすると (`C-k C-k` など)、kill-ring の 1 つの項目につなげます。kill-ring は全てのバッファで共通です。

## リージョン選択

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-SPC` | set-mark-command | マークを置く (移動すると、マークからカーソルまでが選ばれる) |
| `C-x C-x` | exchange-point-and-mark | カーソルとマークを入れ替え |
| `C-x h` | mark-whole-buffer | バッファ全体を選択 |
| `M-@` | mark-word | 次の単語の終わりにマークを置く (続けると、リージョンを延ばす) |
| `C-M-SPC` | mark-sexp | 次の S 式の終わりにマークを置く (続けると、リージョンを延ばす) |
| `C-M-h` | mark-defun | defun を選ぶ (前のコメントと空の行も。続けると、次の defun まで延ばす) |
| `C-g` | keyboard-quit | マークを外す |

本文を書き換えると、マークは外れます (Emacs の transient-mark-mode)。

## 矩形・レジスタ・ブックマーク

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x SPC` | rectangle-mark-mode | 領域を矩形として扱う (印が無ければ、カーソルに付ける)。入っている間は、`C-w` が kill-rectangle、`M-w` が copy-rectangle-as-kill になる。矩形の強調はまだ出さない |
| `C-x r k` | kill-rectangle | マークとカーソルを角とする矩形を消して、覚える (kill-ring には入れない) |
| `C-x r y` | yank-rectangle | 最後に消した矩形を、カーソルを左上の角として入れる |
| `C-x r t` | string-rectangle | 矩形の各行を、ミニバッファで入力した文字で置き換える |
| `C-x r s` / `C-x r x` | copy-to-register | リージョンを、次に押す文字のレジスタに入れる |
| `C-x r i` / `C-x r g` | insert-register | 次に押す文字のレジスタの中身を入れる (カーソルは、入れた文字の前) |
| `C-x r m` | bookmark-set | ファイルの今の位置に、名前を付けて覚える (既定の名前は、ファイルの名前) |
| `C-x r b` | bookmark-jump | ブックマークのファイルを開いて、位置へ動く (Tab で名前を補完) |
| なし | bookmark-delete | 名前を選んで、ブックマークを消す (Tab で補完。保存し直す) |
| なし | bookmark-rename | ブックマークの名前を変える (保存し直す) |

矩形の桁は、タブを `tab-width` の倍数まで、全角の文字を 2 桁と数えます。ブックマークは `~/.config/rseditor/bookmarks` に保存し、次に起動したときも使えます。

## 検索

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-s` | isearch-forward | 前方に検索 |
| `C-r` | isearch-backward | 後方に検索 |
| `C-M-s` | isearch-forward-regexp | 正規表現で前方に検索 |
| `C-M-r` | isearch-backward-regexp | 正規表現で後方に検索 |
| `C-s` (検索中) | 次のマッチへ | 検索結果の次へ (探す文字が空なら、最後に探した文字で探す) |
| `C-w` (検索中) | isearch-yank-word-or-char | カーソルの後ろの単語 (単語でなければ 1 文字) を、探す文字に足す |
| `M-y` (検索中) | isearch-yank-pop-only | 最後にキルした文字を、探す文字に足す (続けると、1 つ古いキルした文字に替える) |
| `M-p` / `M-n` (検索中) | isearch-ring-retreat / isearch-ring-advance | 検索の履歴の、古い方・新しい方の文字で探す |
| `C-g` (検索中) | quit | 検索をキャンセル |

正規表現は JavaScript の書き方です (`^` と `$` は行の始めと終わり)。`C-w` と `M-y` で足した文字は、正規表現の検索でも、そのまま合います。
検索の履歴は、文字と正規表現で別です (16 個まで。 `RET` で確定した文字を覚え、`C-g` でやめた文字は覚えない)。

### grep (ファイルから探す)

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `M-x grep` | grep | 正規表現とディレクトリを聞き、ディレクトリの下 (深くまで) のファイルから探して、結果を `*grep*` バッファに出す (外のコマンドは使わない)。正規表現を打たずに `RET` を押すと、リージョンかカーソルの所の言葉を文字どおりに探す (`rgrep` などの仲間も同じ) |
| `M-x rgrep` | rgrep | 正規表現、ファイル名の形 (`*.ts *.tsx` のように空白で区切る。`*` と `?` が使える)、ディレクトリを聞き、下 (深くまで) のファイルから探す |
| `M-x lgrep` | lgrep | `rgrep` と同じ聞き方で、そのディレクトリの直下のファイルだけから探す |
| `M-x zrgrep` | zrgrep | `rgrep` と同じ聞き方で、名前が `.gz` で終わるファイルは、gzip を展開して探す (`.bz2` や `.xz` は探さない) |
| `M-x find-grep` | find-grep | 正規表現とディレクトリを聞き、下のすべてのファイルから探す (`find . -type f -exec grep -nH -e 正規表現 {} +` と同じ。`find` は動かさない) |
| `g` (`*grep*`) | grep-again | 最後の `grep` `rgrep` `lgrep` `zrgrep` `find-grep` をもう一度行う |
| `C-c C-k` (`*grep*`) | kill-compilation | 探しているものを止める。探すのはコマンドの中で動くので、止めるには `C-g` を押す。動いていなければ、動いていないと知らせる |
| `C-g` (`rgrep` などの途中) | (中断) | 50 ファイルごとに、見つけた分を `*grep*` に出して描き直す。そのとき `C-g` を押していれば、そこまでで止めて、`Grep interrupted ...` と出す |
| `n` / `p` (`*grep*`) | next-error-no-select / previous-error-no-select | 次・前の合った行のファイルを、ほかのウィンドウに出す (カーソルは動かさない) |
| `M-n` / `M-p` / `TAB` / `S-TAB` (`*grep*`) | compilation-next-error / compilation-previous-error | 次・前の合った行へ動く |
| `M-{` / `M-}` (`*grep*`) | compilation-previous-file / compilation-next-file | 前・次のファイルの合った行へ動く |
| `q` (`*grep*`) | quit-window | ウィンドウを閉じる |
| `RET` (`*grep*`) | compile-goto-error | その行のファイルを、ほかのウィンドウに開く |
| `M-g n` / `M-g M-n` / `` C-x ` `` | next-error | 次の合った行へ |
| `M-g p` / `M-g M-p` | previous-error | 前の合った行へ |

正規表現は Rust の regex の書き方です。大文字が無ければ、大文字と小文字を区別しません。`.` で始まるディレクトリ、`node_modules`、`target` と、文字のファイルでないものは探しません。

## 置換

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `M-%` | query-replace | カーソルから後ろを、1 つずつ聞いて置き換える |
| `C-M-%` | query-replace-regexp | 正規表現で、1 つずつ聞いて置き換える |
| (`M-x`) | replace-string | カーソルから後ろを、全て置き換える |
| (`M-x`) | replace-regexp | 正規表現で、全て置き換える |

1 つずつ聞くときは、`y` / `SPC` で置き換え、`n` / `DEL` で飛ばし、`!` で残りを全て置き換え、`.` で置き換えて終え、`q` / `RET` で終えます (`C-g` で取り消し)。
置き換える文字では、`\&`(合った全体) と `\1` から `\9`(グループ) を使えます。

## 前置引数とキーボードマクロ

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-u` | universal-argument | 次のコマンドを 4 回 (続けて押すと 16 回、後に数字を押すとその回数) 繰り返す |
| `M-0` から `M-9` | digit-argument | 次のコマンドを、その数だけ繰り返す |
| `C-x (` | start-kbd-macro | キーボードマクロの記録を始める |
| `C-x )` | end-kbd-macro | 記録を終える |
| `C-x e` | call-last-kbd-macro | 記録したマクロを実行する (`C-u 3 C-x e` で 3 回) |

前置引数の後の、割り当てのない文字は、その数だけ入れます (`C-u 3 a` で `aaa`)。ファイルやバッファなど、画面のコマンドは繰り返しません。
キーボードマクロは、エディタで押したキーを記録します。ミニバッファに入力した文字は、記録しません。

### マクロを直す、1 つずつ動かす

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x C-k e` | edit-kbd-macro | 最後のマクロのキーを `*Edit Macro*` に文で出す。`C-c C-c` で確定する |
| `C-x C-k RET` | kmacro-edit-macro | 同上 |
| `C-x C-k SPC` | kmacro-step-edit-macro | 最後のマクロを、コマンドごとに聞きながら動かす |

`C-x C-k SPC` の答えは、SPC か `y` で実行、`n` で飛ばす、`!` で残りを全部実行、`q` か `C-g` で停止です。続きのあるキー (`C-x C-f` など) は、1 つのコマンドにまとめて聞きます。

Emacs との違いは、次のとおりです。

- `C-x C-k SPC` は、途中でマクロを直せません。
- `edit-kbd-macro` は、名前を付けたマクロとキーの番号の指定を扱いません。
- `C-x C-k e` は Emacs と同じ `edit-kbd-macro` です (前は `kmacro-end-and-call-macro` でした)。同じ動きは `C-x e` です。
- `C-u C-x q` は、Emacs と同じく再帰編集に入ります。その間に打ったキーは、マクロに入れません。`C-M-c` で続け、`C-]` でマクロを止めます。

## ファイル操作

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x C-f` | find-file | ファイルを開く |
| `C-x C-s` | save-buffer | ファイルを保存 |
| `C-x C-w` | write-file | 別のファイルに保存 (ほかのファイルを置き換えるときは、聞く) |
| `C-x C-v` | find-alternate-file | 選んでいるバッファを、別のファイルを開いたバッファに置き換える (書き換えていれば、聞く) |
| `C-x i` | insert-file | ファイルの中身を、カーソルの位置に入れる |
| `C-x s` | save-some-buffers | 変更したファイルのバッファを、1 つずつ保存するか聞く (`y` / `SPC`、`n` / `DEL`、`!` で残りを全て、`.` で保存して終える、`q` / `RET` で終える) |
| (`M-x`) | revert-buffer | ファイルから読み直す (聞いてから。dired のバッファは、聞かずに一覧を作り直す) |
| (`M-x`) | recover-file | ファイルを指定して、自動保存のファイルから読み直す |
| (`M-x`) | recover-session | 異常終了したセッションの一覧を dired に出す。行で `C-c C-c` を押すと、そのファイルを 1 つずつ聞いて読み直す |
| (`M-x`) | recover-this-file | 自動保存のファイルから読み直す。2 つのファイルの一覧を見せて、`yes`、`no`、`diff` (違いを見る)、`help` を聞く |
| `M-x recentf-mode` | recentf-mode | 最近開いたファイルを覚える (`~/.rseditor.d/recentf`)。初期設定ファイルに `(recentf-mode 1)` と書くと、起動のたびに入る |
| `ESC` のあとにキー | | Meta を付けたキーになる (`ESC f` は `M-f`、`ESC SPC` は `M-SPC`) |
| `C-x C-+` / `C-x C--` / `C-x C-0` | text-scale-adjust | 今のバッファの文字を大きくする、小さくする、戻す。続けて `+` `-` `0` を打てる (画面版だけ見た目が変わる) |
| `C-x C-M-+` / `C-x C-M--` / `C-x C-M-0` | global-text-scale-adjust | 画面全体の文字の大きさを変える |
| `C-x x t` | toggle-truncate-lines | 長い行を切るか折り返すかを切り替える |
| `C-x $` | set-selective-display | 前置引数の桁以上に字下げした行を出さない (引数が無ければ戻す) |
| `C-z`、`C-x C-z` | suspend-frame | 画面版はウィンドウを最小化する。端末版は止めてシェルに戻る (`fg` で再開) |
| `M-x desktop-save-mode` | desktop-save-mode | 終了時に開いているファイルと位置を保存し、次の起動で戻す (初期設定ファイルに `(desktop-save-mode 1)` を書く) |
| `M-x desktop-save` | desktop-save | 今の状態を、指定したディレクトリに保存する |
| `M-x desktop-read` | desktop-read | 保存した状態を読んで、ファイルを開き直す |
| `M-x desktop-remove` | desktop-remove | 保存した状態のファイルを消す |
| `M-x desktop-clear` | desktop-clear | `*scratch*` と `*Messages*` 以外のバッファを消す |
| `M-x recentf-open` | recentf-open | 最近のファイルを、補完で選んで開く |
| `M-x recentf-open-files` | recentf-open-files | 最近のファイルを `*Open Recent*` に出す。数字 (`0` は 10 番目) か `RET` で開き、`q` でやめる |

ファイルのバッファは、書き換えが 30 秒止まると、同じディレクトリの `#名前#` に自動保存します (保存すると消す)。
開いたファイルの自動保存のファイルの方が新しければ、開いたときに知らせます。
開いてから初めて保存するときは、前の版のファイルを `名前~` として残します (バックアップ)。
ファイルを書き換え始めると、同じディレクトリに錠 `.#名前` を作り、保存すると消します (`create-lockfiles` を `#f` にすると作らない)。
ほかのエディタの錠があるファイルを書き換えようとすると、`s` (錠を奪う)、`q` (やめる)、`p` (錠を無視して続ける) を聞きます。

## バッファ管理

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x b` | switch-to-buffer | バッファを切り替え |
| `C-x k` | kill-buffer | 現在のバッファを閉じる |
| `C-x C-b` | list-buffers | バッファ一覧を表示 |
| `C-x C-c` | save-buffers-kill-terminal | 終了 (保存していないバッファがあれば、終わってよいか聞く) |

バッファごとに、カーソルの位置と、元に戻す履歴を覚えています。

## ウィンドウ

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x 2` | split-window-below | ウィンドウを上下に分ける |
| `C-x 3` | split-window-right | ウィンドウを左右に分ける |
| `C-x o` | other-window | 次のウィンドウへ移る (クリックでも選べる) |
| `C-x 0` | delete-window | 選んでいるウィンドウを消す |
| `C-x 1` | delete-other-windows | ほかのウィンドウを消す |

### タブ

タブごとに、ウィンドウの配置を持ちます。画面 (Tauri) の上に、タブの行を出します (初めての起動では出しません。タブが 1 つでも出します。右端の「≡」のメニューの「タブ表示」で、隠せます。隠しても「≡」だけの行は残します)。タブを押すと切り替わり、「×」で閉じ (タブが 2 つ以上のとき)、`+` で新しいタブを作ります。タブをドラッグすると、並べ替えられます (選んでいるタブは、動かしても選んだままです。Lisp では `tab-bar-move-tab-to`)。右端の「≡」のメニューから、新しいタブと「rseditor について」(ダイアログ) を選べます。タブの名前は、付けなければ、選んでいるウィンドウのバッファの名前です。

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x t 2` | tab-new | 次に新しいタブを作る (`*scratch*` を 1 つのウィンドウに出す) |
| `C-x t 0` | tab-close | タブを閉じる (残りが 1 つなら閉じられない) |
| `C-x t 1` | tab-close-other | ほかのタブを全て閉じる |
| `C-x t o` | tab-next | 次のタブへ (前置引数 N で N 個先。端まで行くと回る) |
| `C-x t O` | tab-previous | 前のタブへ |
| `C-x t RET` | tab-switch | 名前を選んで切り替える |
| `C-x t r` | tab-rename | 名前を付ける (空なら、バッファの名前に戻す) |
| `C-x t m` | tab-move | 右へ動かす (前置引数 N で N 個。負なら左) |
| `C-x t G` | tab-group | タブのグループの名前を付ける (空なら外す) |
| `C-x t t` | other-tab-prefix | 次のコマンドのバッファを新しいタブに出す |
| `C-x t p` | project-other-tab-command | 次のプロジェクトのコマンドのバッファを新しいタブに出す |
| `C-x v v` | vc-next-action | ファイルを登録するか、変更をコミットする |
| `C-x v i` | vc-register | ファイルを Git に登録する |
| `C-x v =` | vc-diff | ファイルの差分を見る |
| `C-x v D` | vc-root-diff | リポジトリ全体の差分を見る |
| `C-x v l` / `C-x v L` | vc-print-log / vc-print-root-log | ファイル / 全体の履歴を見る |
| `C-x v I` / `C-x v O` | vc-log-incoming / vc-log-outgoing | 上流との差のコミットを見る |
| `C-x v g` | vc-annotate | 行ごとのコミットを見る |
| `C-x v ~` | vc-revision-other-window | 指定した版を見る |
| `C-x v h` | vc-region-history | 領域の行の履歴を見る |
| `C-x v u` | vc-revert | 変更を捨てる |
| `C-x v +` / `C-x v P` | vc-update / vc-push | 取り込む / 送る |
| `C-x v s` / `C-x v r` | vc-create-tag / vc-retrieve-tag | タグを作る / 取り出す |
| `C-x v b c` / `b s` / `b l` | vc-create-branch / vc-switch-branch / vc-print-branch-log | 枝を作る / 切り替える / 履歴を見る |
| `C-x v m` | vc-merge | 枝を取り込む |
| `C-x v G` | vc-ignore | `.gitignore` に足す |
| `C-x v x` | vc-delete-file | ファイルを削除する |
| `C-x v d` | vc-dir | 変更のあるファイルの一覧を出す |
| `C-x v ]` / `C-x v [` | diff-hl-next-hunk / diff-hl-previous-hunk | 最後のコミットから変わった、次 / 前の所へ移る |
| `C-x 5 2` / `C-x 5 c` | make-frame-command / clone-frame | 新しいフレームを OS の別のウィンドウに作る (ターミナルでは画面を切り替える) / 今の配置を写して作る |
| `C-x 5 o` | other-frame | 次のフレームに切り替える |
| `C-x 5 0` / `C-x 5 1` | delete-frame / delete-other-frames | フレームを閉じる / ほかを閉じる |
| `C-x 5 u` | undelete-frame | 閉じたフレームを戻す |
| `C-x 5 b` / `C-x 5 f` / `C-x 5 r` | switch-to-buffer-other-frame ほか | バッファ、ファイルを新しいフレームに出す |
| `C-x 5 5` / `C-x 5 p` | other-frame-prefix / project-other-frame-command | 次のコマンドの出力を新しいフレームに出す |
| `M-$` | ispell-word | カーソルの語 (選んでいれば範囲) の綴りを確かめて、直す |
| `C-,` / `C-.` / `C-;` | flyspell-goto-next-error ほか | `flyspell-mode` で、次の誤りへ移る / 語を直す / 前の誤りを直す |
| `C-x #` | server-edit | `rseditor --client` で開いたファイルの編集を済ませ、クライアントに知らせる (サーバーが動いていなければ始める) |
| `C-x t ^ f` | tab-detach | タブを新しいフレームへ移す |
| `C-x w ^ f` / `C-x w ^ t` | tear-off-window / tab-window-detach | ウィンドウを新しいフレームへ移す |
| `C-x 4 a` | add-change-log-entry-other-window | 別のウィンドウの ChangeLog に項目を足す |
| `C-x 6 2` | 2C-two-columns | 左右に分けて 2 段で編集する |
| `C-x 6 b` | 2C-associate-buffer | 別のバッファを 2 段目にする |
| `C-x 6 s` | 2C-split | ポイントの桁で 2 つのバッファに分ける |
| `C-x 6 o` | 2C-associated-buffer | もう一方のバッファの同じ行へ移る |
| `C-x 6 RET` | 2C-newline | 両方の同じ行に改行を入れる |
| `C-x 6 1` | 2C-merge | 2 段目を今のバッファにまとめる |
| `C-x 6 d` | 2C-dissociate | 2 段の対応を解く |
| `C-x 8 RET` | insert-char | 文字を Unicode の名前か番号で入れる |
| `C-x 8 e e` / `C-x 8 e r` | emoji-insert / emoji-recent | 絵文字を名前で入れる (後者は最近使ったもの) |
| `C-x * *` / `C-x * c` | calc | 電卓 (RPN のスタックと、`'` の式の入力) |
| `C-x * q` | quick-calc | 式を 1 つ計算する |
| `C-x m` / `C-x 4 m` | compose-mail / compose-mail-other-window | メールを書く (`C-c C-c` で送信、`C-c C-k` で破棄) |
| `M-s M-w` | eww-search-words | リージョンか入力した語を eww で検索する |
| `C-x %` | goto-matching-paren | 括弧の対へ移る (括弧が無ければ `%` を入れる) |
| `C-RET` | cua-set-rectangle-mark | 矩形の選択を始める |
| `F7` / `S-F7` | point-undo / point-redo | 前のポイントの位置へ戻る、進む |
| `C-x t M` | tab-move-to | 前置引数の位置へ動かす (負なら後ろから数える) |
| `C-x t N` | tab-new-to | 前置引数の位置に新しいタブを作る |
| `C-x t n` | tab-duplicate | 今のタブを右に写す |
| `C-x t u` | tab-undo | 最後に閉じたタブを戻す |
| `C-x t b` | switch-to-buffer-other-tab | バッファを新しいタブに出す |
| `C-x t f`、`C-x t C-f` | find-file-other-tab | ファイルを新しいタブで開く |
| `C-x t C-r` | find-file-read-only-other-tab | ファイルを新しいタブで読み取り専用に開く |
| `C-x t d` | dired-other-tab | ディレクトリを新しいタブで開く |

ターミナルのアプリは、タブの行を出しません (コマンドとキーは同じ)。

同じバッファを 2 つのウィンドウに出すと、一方での書き換えは、もう一方にも写ります (カーソルと、元に戻す履歴はウィンドウごと)。

## Scheme 評価

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-x C-e` | eval-last-sexp | カーソル直前の S 式を評価 |
| `M-:` | eval-expression | ミニバッファで式を入力して評価 |

## コマンド実行

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `M-x` | execute-extended-command | コマンドを名前で実行 (この一覧のコマンドの名前は、全て使える) |
| `TAB` (ミニバッファ) | 補完 | `M-x` のコマンドの名前、`C-x b` のバッファの名前、`C-x C-f` と保存先のファイルの名前を補完する (候補が複数なら一覧を出す) |
| `C-a` / `C-e` / `C-b` / `C-f` / `M-b` / `M-f` (ミニバッファ) | カーソルの移動 | 入力の始め、終わり、前後の文字、前後の単語へ動く |
| `C-d` / `C-k` / `M-d` / `M-DEL` (ミニバッファ) | 削除と kill | 1 文字を消す。カーソルから後ろ、後ろの単語、前の単語を切る (kill-ring はエディタと同じ) |
| `C-y` / `M-y` (ミニバッファ) | yank / yank-pop | 切った文字を貼る。`M-y` は `C-y` の直後だけ効き、1 つ前の kill に置き換える |
| `M-p` / `M-n`、`↑` / `↓` (ミニバッファ) | previous-history-element / next-history-element | 入力の履歴の、古い方・新しい方を出す (履歴は、コマンドの種類ごと。ファイルの名前は、`C-x C-f`、`C-x C-w`、`C-x d` などで共通) |

## ヘルプ

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-h f` | describe-function | 関数とコマンドの説明 (定義したファイル、キー、引数、docstring) を `*Help*` に出す (`lisp/help-fns.scm`。docstring は `help-language` の言語に訳す) |
| `C-h k` | describe-key | 次に押すキーのコマンドを、実行せずにミニバッファに出す |
| `C-h b` | describe-bindings | キーの割り当ての一覧を `*Help*` バッファに出す (Lisp の割り当てを含む) |
| `C-h m` | describe-mode | 今のメジャーモードの説明を `*Help*` バッファに出す |
| `C-h C-a` | about-rseditor | rseditor の名前、バージョン (変数 `rseditor-version`)、ライセンス、リポジトリを `*Help*` バッファに出す (`lisp/help.scm`) |
| `C-h t` | help-with-tutorial | 操作して覚えるチュートリアルを、バッファ `TUTORIAL` (日本語は `TUTORIAL.ja`) に出す (`lisp/tutorial.scm`)。言語は `help-language` で決め、前置引数 (`C-u C-h t`) があれば聞く。バッファはファイルではなく、書き換えても保存しない。もう一度押すと、書き換えた続きのバッファを選ぶ |
| `C-h a` | apropos-command | 名前に入力した文字を含むコマンドを、キーと説明の最初の行つきで `*Help*` バッファに出す |
| `C-h d` | apropos-documentation | 説明に入力した文字を含む関数とコマンドを `*Help*` バッファに出す |
| `*Help*` の中 | help-go-back ほか | `l` 前の説明へ戻る、`r` 進む、`RET` 点の所の名前 (`名前'` の形か、記号) の説明を出す、`TAB` / `n` 次のリンク、`S-TAB` / `p` 前のリンク、`SPC` / `DEL` スクロール、`<` / `>` 先頭と末尾、`q` 閉じる |

## その他

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `C-g` | keyboard-quit | 操作をキャンセル (Quit メッセージ表示) |
| `C-g` (ミニバッファで) | abort-minibuffers | ミニバッファの入力 (`M-x`、`C-x C-f`, Lisp の `read-string` など) をやめる (Quit メッセージ表示) |
| `C-]` | abort-recursive-edit | ミニバッファの入力をやめる (エディタに移っていても。使っていなければ `No recursive edit is in progress`) |
| `F8` | project-tree | 左のサイドバーに、プロジェクト (`.git` のある所) のファイルのツリーを出すか消す (ディレクトリを押すと開き、ファイルを押すと開く) |
| `F9` | project-tree-focus | ツリーを出して (出ていなければ)、フォーカスを移す。ツリーの中では、`n` / `p` / `↓` / `↑` で動き、`<` / `>` で先頭と末尾、`RET` / `SPC` でディレクトリを開閉しファイルを開き、`f` / `→` でディレクトリを開き、`b` / `←` で閉じる (閉じていれば親へ)、`^` で根を 1 つ上のディレクトリにし、`g` で読み直し、`q` / `Esc` / `C-g` でエディタに戻る |

## Dired (ディレクトリの編集)

Emacs 30 の dired の既定のキーです (`emacs -Q` の `dired-mode-map` から取り出した)。rs-editor の dired は `lisp/dired.scm` と `lisp/dired-aux.scm` で、一覧は `ls -al` で作ります。
`C-x C-f` などでディレクトリを開いても dired になります。一覧のバッファは読み込み専用で、割り当ての無い文字は `undefined`(`z is undefined`)、数字と `-` は前置引数です。
`tests/batch/cases/42-dired-keys`、`48-dired-add`、`74-dired-marks`、`75-dired-visit` で、Emacs と同じに動くことを確かめています。
rs-filer のキーとの違いは [dired_vs_rs_filer.md](dired_vs_rs_filer.md) にまとめています。

### Dired を開く

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `C-x d` | dired | ディレクトリを開く | 実装済み |
| `C-x 4 d` | dired-other-window | 別のウィンドウでディレクトリを開く | 実装済み |
| `C-x 5 d` | dired-other-frame | 別のフレームでディレクトリを開く | 実装済み |
| `C-x C-j` | dired-jump | 今のファイルのディレクトリを開き、そのファイルにカーソルを合わせる | 実装済み |
| `C-x 4 C-j` | dired-jump-other-window | `C-x C-j` を別のウィンドウで | 実装済み |

### 移動

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `n` / `SPC` / `C-n` | dired-next-line | 次の行へ | 実装済み |
| `p` / `S-SPC` / `C-p` | dired-previous-line | 前の行へ | 実装済み |
| `>` | dired-next-dirline | 次のディレクトリの行へ | 実装済み |
| `<` | dired-prev-dirline | 前のディレクトリの行へ | 実装済み |
| `j` | dired-goto-file | 名前を入れて、そのファイルの行へ | 実装済み |
| `^` | dired-up-directory | 親ディレクトリへ | 実装済み (親の一覧の、元のディレクトリの行へ) |
| `M-}` / `* C-n` | dired-next-marked-file | 次のマークしたファイルへ | 実装済み |
| `M-{` / `* C-p` | dired-prev-marked-file | 前のマークしたファイルへ | 実装済み |
| `C-M-n` | dired-next-subdir | 次のサブディレクトリの見出しへ | 実装済み |
| `C-M-p` | dired-prev-subdir | 前のサブディレクトリの見出しへ | 実装済み |
| `C-M-u` | dired-tree-up | 上のサブディレクトリの見出しへ | 実装済み |
| `C-M-d` | dired-tree-down | 下のサブディレクトリの見出しへ | 実装済み |
| `M-G` | dired-goto-subdir | 名前を入れて、そのサブディレクトリの見出しへ | 実装済み |

### 開く・見る

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `RET` / `e` / `f` | dired-find-file | ファイルを開く (ディレクトリなら、その dired) | 実装済み |
| `o` | dired-find-file-other-window | 別のウィンドウで開く | 実装済み |
| `C-o` | dired-display-file | 別のウィンドウに出す (カーソルは dired に残る) | 実装済み |
| `v` | dired-view-file | 読むだけのモードで開く | 実装済み (view-mode: `SPC`、`DEL` で送り、`<`、`>`、`g`、`/`、`\`、`n`、`p`、`q` で戻る、`e` で view-mode だけ抜ける。`s`、`r` は isearch、`m`、`'` はレジスタ、`h` はヘルプ、`=` は行番号、`.`、`@`、`x` はマーク、`%` は割合、`E` は編集に戻る。`RET`、`y`、`d`、`u` は、窓ではなく点を動かす) |
| `a` | dired-find-alternate-file | dired のバッファを、開いたファイルに置き換える (既定では無効) | 実装済み |
| `E` | dired-do-open | 外部のアプリで開く | 実装済み |
| `W` | browse-url-of-dired-file | ブラウザで開く | 実装済み |
| `y` | dired-show-file-type | ファイルの種類を表示 (`file` コマンド) | 実装済み |
| `i` | dired-maybe-insert-subdir | サブディレクトリの中身を、同じバッファの下に足す (前置引数で `ls` のスイッチを聞く) | 実装済み |
| `$` | dired-hide-subdir | サブディレクトリを畳む / 開く | 実装済み |
| `M-$` | dired-hide-all | 全てのサブディレクトリを畳む / 開く | 実装済み |
| `k` | dired-do-kill-lines | マークした行を表示から消す (ファイルは消さない) | 実装済み |
| `l` | dired-do-redisplay | マークした行を読み直す | 実装済み (印の無いときは、今の行。見出しの行なら、全体) |
| `g` | revert-buffer | 一覧を読み直す | 実装済み (印と、カーソルのファイルは残る) |
| `s` | dired-sort-toggle-or-edit | 名前順と日付順を切り替える | 実装済み |
| `(` | dired-hide-details-mode | 詳細 (権限、サイズ、日付) を隠す / 出す | 実装済み |
| `w` | dired-copy-filename-as-kill | ファイル名を kill-ring にコピー (`C-u 0 w` でフルパス) | 実装済み |

### マーク

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `m` / `* m` | dired-mark | マークする | 実装済み |
| `u` / `* u` | dired-unmark | マークを外す | 実装済み |
| `DEL` / `* DEL` | dired-unmark-backward | 前の行のマークを外す | 実装済み |
| `U` / `* !` | dired-unmark-all-marks | 全てのマークを外す | 実装済み |
| `M-DEL` / `* ?` | dired-unmark-all-files | 指定した文字のマークを全て外す | 実装済み (前置引数で 1 つずつ聞くのは、無い) |
| `t` / `* t` | dired-toggle-marks | マークを反転 | 実装済み |
| `* *` | dired-mark-executables | 実行できるファイルをマーク | 実装済み |
| `* /` | dired-mark-directories | ディレクトリをマーク | 実装済み |
| `* @` | dired-mark-symlinks | シンボリックリンクをマーク | 実装済み |
| `* s` | dired-mark-subdir-files | 今のサブディレクトリのファイルを全てマーク | 実装済み |
| `* %` / `% m` | dired-mark-files-regexp | 名前が正規表現に合うファイルをマーク | 実装済み |
| `% g` | dired-mark-files-containing-regexp | 中身が正規表現に合うファイルをマーク | 実装済み |
| `* c` | dired-change-marks | マークの文字を変える | 実装済み |
| `* N` | dired-number-of-marked-files | マークした数とサイズを表示 | 実装済み |

### 削除のフラグ

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `d` | dired-flag-file-deletion | 削除のフラグ (`D`) を付ける | 実装済み |
| `x` | dired-do-flagged-delete | フラグを付けたファイルを削除 | 実装済み |
| `#` | dired-flag-auto-save-files | 自動保存のファイルにフラグ | 実装済み |
| `~` | dired-flag-backup-files | バックアップのファイルにフラグ | 実装済み |
| `.` | dired-clean-directory | 古い番号付きのバックアップにフラグ | 実装済み |
| `% d` | dired-flag-files-regexp | 名前が正規表現に合うファイルにフラグ | 実装済み |
| `% &` | dired-flag-garbage-files | 要らないファイル (`.o` など) にフラグ | 実装済み |

### ファイルの操作 (マークしたファイル、無ければカーソルの行)

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `C` | dired-do-copy | コピー | 実装済み |
| `R` | dired-do-rename | 名前の変更・移動 | 実装済み |
| `D` | dired-do-delete | 削除 (確認あり) | 実装済み |
| `+` | dired-create-directory | ディレクトリを作る | 実装済み |
| `H` | dired-do-hardlink | ハードリンクを作る | 実装済み |
| `S` | dired-do-symlink | シンボリックリンクを作る | 実装済み |
| `Y` | dired-do-relsymlink | 相対パスのシンボリックリンクを作る | 実装済み |
| `M` | dired-do-chmod | 権限を変える | 実装済み |
| `G` | dired-do-chgrp | グループを変える | 実装済み |
| `O` | dired-do-chown | 所有者を変える | 実装済み |
| `T` | dired-do-touch | 更新日時を変える | 実装済み |
| `Z` | dired-do-compress | 圧縮 / 展開 | 実装済み |
| `c` | dired-do-compress-to | 1 つのアーカイブにまとめる | 実装済み |
| `=` | dired-diff | 別のファイルと diff | 実装済み |
| `!` / `X` | dired-do-shell-command | シェルのコマンドを実行 | 実装済み |
| `&` | dired-do-async-shell-command | シェルのコマンドを非同期で実行 | 実装済み |
| `A` | dired-do-find-regexp | 中身を正規表現で検索 (`*xref*` に出す) | 一部 |
| `Q` | dired-do-find-regexp-and-replace | 中身を正規表現で置換 (ファイルごとに `query-replace-regexp`) | 一部 |
| `B` | dired-do-byte-compile | Scheme のファイルを調べる (全ての式を読み、構文のエラーを知らせる。バイトコンパイラは無い) | 一部 |
| `L` | dired-do-load | Scheme のファイルを読み込む | 実装済み |
| `I` | dired-do-info | Info のファイルとして開く (`info` コマンドの出力を、読み込み専用のバッファに出す) | 一部 |
| `N` | dired-do-man | man のページとして開く (`man` コマンドの出力を、読み込み専用のバッファに出す) | 一部 |
| `P` | dired-do-print | 印刷 (コマンドを聞く。既定は `lpr`) | 実装済み |
| `% C` | dired-do-copy-regexp | 正規表現で名前を変えてコピー | 実装済み |
| `% R` / `% r` | dired-do-rename-regexp | 正規表現で名前を変える | 実装済み |
| `% H` / `% S` / `% Y` | dired-do-hardlink-regexp ほか | 正規表現で名前を変えてリンクを作る | 実装済み |
| `% u` / `% l` | dired-upcase / dired-downcase | 名前を大文字 / 小文字にする | 実装済み |
| `: e` / `: d` / `: s` / `: v` | epa-dired-do-encrypt ほか | GnuPG で暗号化 / 復号 / 署名 / 検証 | 実装済み (`gpg` を動かす。署名は分離署名で、`.sig`) |
| `C-t` で始まるキー | image-dired-* | 画像のサムネイル (`C-t d` で表示など) | 未実装 |

### そのほか

| キー | コマンド | 説明 | 状況 |
| ------ | --------- | ------ | ------ |
| `C-x C-q` | dired-toggle-read-only | 一覧を編集して名前を変える (wdired。`C-c C-c` で確定、`C-c ESC` か `C-c C-k` で取り消し。名前より前 (印、権限、日付) と、リンクの矢印は読み込み専用で、行の最初の変更の後から効く。権限は、`wdired-allow-to-change-permissions` が真のときだけ書き換える) | 一部 |
| `C-/` / `C-x u` | dired-undo | マークなどを元に戻す | 実装済み |
| `M-s f C-s` / `M-s f C-M-s` | dired-isearch-filenames(-regexp) | ファイル名だけを isearch | 実装済み |
| `M-s a C-s` / `M-s a C-M-s` | dired-do-isearch(-regexp) | マークしたファイルの中身を isearch | 実装済み (一致が無くなった後の `C-s` で、一致のある次のファイルへ移る。`DEL` は前のファイルに戻る) |
| `?` | dired-summary | 主なキーを 1 行で表示 | 実装済み |
| `h` | describe-mode | dired の説明を表示 | 実装済み (`C-h m` と同じ) |
| `q` | quit-window | dired のウィンドウを閉じる | 実装済み |

## 実装状況

### 完全実装済み

- カーソル移動 (C-f, C-b, C-n, C-p, C-a, C-e, M-f, M-b, M-<, M->, C-v, M-v, C-l, M-g g, M-m, M-{, M-}, M-a, M-e, C-x C-n)
- S 式移動 (C-M-f, C-M-b, C-M-u, C-M-d, C-M-a, C-M-e)
- 削除・編集 (C-d, C-k, M-d, M-DEL, C-w, M-w, C-y, M-y, C-t, M-t, C-x C-t, M-u, M-l, M-c, C-o, C-/, C-x C-/, C-M-k, M-k, M-;, M-/, M-z, M-q, M-SPC, M-\, M-^, C-x C-o, C-x C-u, C-x C-l, C-q, M-=)
- リージョン選択 (C-SPC, C-x C-x, C-x h, M-@, C-M-SPC, C-M-h)
- 矩形・レジスタ・ブックマーク (C-x r k, C-x r y, C-x r t, C-x r s, C-x r i, C-x r m, C-x r b)
- 改行と字下げ (RET, C-j, TAB, C-M-q, C-M-\)、括弧の強調
- 検索 (C-s, C-r, C-M-s, C-M-r. 検索中の C-w, M-y, M-p, M-n)
- 置換 (M-%, C-M-%, replace-string, replace-regexp)
- 前置引数 (C-u, M-0 から M-9)、キーボードマクロ (C-x (, C-x ), C-x e)
- ファイル操作 (C-x C-f, C-x C-s, C-x C-w, C-x C-v, C-x i, C-x s, revert-buffer, recover-this-file)、自動保存とバックアップ
- バッファ管理 (C-x b, C-x k, C-x C-b, C-x C-c)
- ウィンドウ (C-x 2, C-x 3, C-x o, C-x 0, C-x 1)
- Scheme 評価 (C-x C-e, M-:)
- コマンド実行 (M-x)、ミニバッファの入力の履歴 (M-p, M-n)
- ヘルプ (C-h f, C-h k, C-h b)
- その他 (C-g)

### 未実装

- そのほかのヘルプ (C-h f, C-h v など)
- Dired の、`V` (メール)、画像 (`C-t`)、開始行の空き容量 (`available`)、`B` のバイトコンパイル

## howm (`lisp/howm.scm` を読み込んだとき)

`(require 'howm)` で読みます。キーは howm と同じく、`C-c ,` に続けて押します。

| キー | コマンド | 説明 |
| ------ | ---------- | ------ |
| `M-x howm`、`C-c , ,` | `howm-menu` | メニューを出す |
| `C-c , c` | `howm-create` | メモを作る |
| `C-c , e` | `howm-remember` | 速記 (`*howm-remember*` で `C-c C-c` でメモにする。 `C-c C-k` で取り消す) |
| `C-c , D` | `howm-dup` | カーソルのメモを複製する |
| `C-c , s` / `C-c , g` | `howm-search-fixed` / `howm-search-regexp` | 言葉 (キーワードを補完) / 正規表現で探す |
| `C-c , m` | `howm-search-migemo` | ローマ字で探す (ひらがなとカタカナにも合う) |
| `C-c , o` | `howm-occur` | 今のバッファの中を探す |
| `C-c , h` | `howm-history` | 探した言葉の履歴 |
| `C-c , a` / `C-c , l` / `C-c , A` | `howm-list-all` / `howm-list-recent` / `howm-list-around` | 一覧 / 最近のメモ / 前後のメモ |
| `C-c , w` | `howm-random-walk` | 酔歩 (1 回に 1 歩) |
| `C-c , .` / `C-c , :` | `howm-today` / `howm-yesterday` | 今日 / 昨日のメモ |
| `C-c , y` / `C-c , t` | `howm-list-schedule` / `howm-list-todo` | 予定 / todo |
| `C-c , d` / `C-c , T` | `howm-insert-date` / `howm-insert-dtime` | 日付 / 日時を入れる |
| `C-c , i` | `howm-insert-keyword` | キーワードを補完して入れる |
| `C-c , K` | `howm-title-to-kill-ring` | メモの題を kill ring に入れる |
| `C-c , b` / `C-c , Q` | `howm-list-buffers` / `howm-kill-all` | howm のバッファの一覧 / 全て消す |
| `C-c , r` | `howm-refresh` | 下線を引き直す (メニューなら出し直す) |
| `C-c , RET` | `howm-action` | ボタン、項目、リンク、日付を動かす |

メニューでは、ボタンの前の `"` の前の文字 (`c`、`s`、`g`、`m`、`a`、`l`、`y`、`t` など) と、ボタンや項目の上の `RET` が使えます。
一覧 (`*howmS*`) では、`n` と `p` で行を動くと、別のウィンドウにメモを出し、`RET` でその行のメモを開きます。
howm から開いたメモと、`C-x C-f` で開いたメモ (`howm-directory` の下) では、リンク (`>>>`、`<<<`、`[[ ]]`、キーワード、`file://`) と、予定と todo の項目と、日付の上の `RET` で動きます (ほかの所では改行)。

## Org mode (`lisp/org.scm` を読み込んだとき)

`(require 'org)` で読みます。`.org` のファイルを開くと、Org mode のキーになります。キーは Emacs の Org mode と同じです。

| キー | コマンド | 説明 |
| ------ | ---------- | ------ |
| `TAB` / `S-TAB` | `org-cycle` / `org-shifttab` | 見出しを開け閉めする / 全体を開け閉めする (表では、次と前の欄) |
| `RET` | `org-return` | 改行 (表では、下の欄) |
| `M-RET` / `M-S-RET` | `org-meta-return` / `org-insert-todo-heading` | 見出しか項目を足す / TODO の見出しか、チェックボックスの項目を足す |
| `C-RET` / `C-S-RET` | `org-insert-heading-respect-content` / `org-insert-todo-heading-respect-content` | 木の後に見出しを足す |
| `M-左右` / `M-S-左右` | `org-metaleft` など / `org-shiftmetaleft` など | 見出しと項目の深さ (木ごと) / 表の列を動かす、消す、足す |
| `M-上下` / `M-S-上下` | `org-metaup` など / `org-shiftmetaup` など | 木と項目と表の行を動かす / 表の行を消す、足す |
| `S-左右` / `S-上下` | `org-shiftleft` など / `org-shiftup` など | TODO の状態、項目の印、日付 / 優先度、日付 |
| `C-c C-n` / `C-c C-p` | `org-next-visible-heading` / `org-previous-visible-heading` | 次 / 前の見出し |
| `C-c C-f` / `C-c C-b` / `C-c C-u` | `org-forward-heading-same-level` など / `outline-up-heading` | 同じ深さの次 / 前の見出し / 上の見出し |
| `C-c C-t` | `org-todo` | TODO の状態を変える |
| `C-c ,` | `org-priority` | 優先度を変える |
| `C-c C-q` | `org-set-tags-command` | タグを付ける |
| `C-c .` / `C-c !` | `org-time-stamp` / `org-time-stamp-inactive` | 日付を入れる |
| `C-c C-s` / `C-c C-d` | `org-schedule` / `org-deadline` | SCHEDULED / DEADLINE を書く |
| `C-c C-c` | `org-ctrl-c-ctrl-c` | チェックボックス、表を揃える、タグ、`[/]` を数え直す |
| `C-c -` / `C-c *` | `org-ctrl-c-minus` / `org-ctrl-c-star` | リストにする (表では横線) / 見出しにする |
| `C-c \|` | `org-table-create-or-convert-from-region` | 表を作る |
| `C-c ^` | `org-sort` | 子の見出しか、項目を並べる |
| `C-c #` / `C-c C-x C-b` | `org-update-statistics-cookies` / `org-toggle-checkbox` | `[/]` を数え直す / チェックボックス |
| `C-c C-l` / `C-c C-o` | `org-insert-link` / `org-open-at-point` | リンクを入れる / 開く |
| `C-c l` / `C-c a` / `C-c c` | `org-store-link` / `org-agenda` / `org-capture` | リンクを覚える / アジェンダ / キャプチャ (Org の手引きの勧めるキー) |

アジェンダ (`*Org Agenda*`) では、`RET` (開く), `SPC` と `TAB` (ほかのウィンドウに出す), `n` と `p` (行), `f` と `b` (次と前の週), `.` (今日), `r` と `g` (作り直す), `t` (TODO の状態), `q` (閉じる) が使えます。
キャプチャ (`*Capture*`) では、`C-c C-c` でファイルに足して保存し、`C-c C-k` で止めます。

## よくある操作パターン

### S 式の評価

```text
1. カーソルをS式の直後に移動: C-f / C-b などで移動
2. C-x C-e で評価
3. 結果がミニバッファに表示される
```

### テキスト選択と削除

```text
1. C-SPC でマーク設定
2. C-f / C-b / M-f / M-b などでカーソルを移動
3. C-w で選択範囲を削除
```

### 検索と置換

```text
1. C-s で検索開始
2. 検索語を入力
3. C-s で次のマッチへ (または Esc でキャンセル)
```

### ファイルを開いて編集

```text
1. C-x C-f でファイル選択
2. ファイルが新しいバッファで開く
3. 編集後 C-x C-s で保存
```

## Scheme インタプリタの使用

### 単一の式を評価

```text
(+ 1 2 3)
⌨ C-x C-e
-> ミニバッファに"6"が表示
```

### 複数の式を入力して評価

```text
M-: でプロンプト"Eval: "を表示
(* 2 3 4) を入力して Enter
-> 結果"24"がミニバッファに表示
```

## トラブルシューティング

### キーが効かない

- 別のダイアログ (バッファ一覧など) が開いていないか確認
- ミニバッファが入力受付中でないか確認

### 検索中にキーが効かない

- Esc または C-g で検索をキャンセル
- 検索中は検索専用のキーバインド (C-s, C-w, M-y, M-p, M-n など) のみが有効

### バッファが閉じられない

- 未保存の変更がある場合、先に C-x C-s で保存が必要
- または完全に削除する場合、別の方法を検討

## キーを割り当てていないコマンド

| コマンド | 内容 |
| --- | --- |
| `mark-symbol`、`mark-word*`、`mark-string` | ポイントの所のシンボル、単語、文字列を選ぶ |
| `delete-mark-ring`、`clear-mark-ring` | マークの履歴を消す |
| `comment-or-uncomment-region` | リージョンのコメントを付け外しする |
| `comment-region` | リージョンの行をコメントにする |
| `uncomment-region` | リージョンの行のコメントを外す |
| `other-window-or-split` | 次のウィンドウへ移る (1 つなら分ける) |
| `open-junk-file` | 時刻の名前の試し書きのファイルを開く |
| `goto-last-change` | 最後に変更した所へ移る (繰り返すと前の変更へ) |
| `bm-toggle`、`bm-next`、`bm-previous` | 行の目印を付け外しし、移る |
| `bookmark-choice`、`vc-choice`、`org-choice`、`file-cache-choice`、`calendar-datetime-choice` | 1 つのキーで選ぶメニュー |

| `find-file-at-point`、`find-file-at-point-goto-line`、`dired-at-point` | カーソルの所のファイル名、URL、行番号から開く |
| `which-function-mode` | 今の定義の名前をモードラインに出す |
| `man`、`woman`、`info-lookup-symbol`、`info-apropos`、`hyperspec-lookup` | マニュアルと Info と HyperSpec を調べる |
| `customize`、`customize-apropos`、`customize-variable`、`customize-set-variable`、`customize-save-variable` | 設定を変えて保存する |
| `display-splash-screen` | 始めの画面を出す |

初期設定ファイルで割り当てます (例: `(global-set-key "F10" 'other-window-or-split)`)。

## cscope

`cscope -bR` で作った `cscope.out` を、ファイルのディレクトリから上へ探します。結果は `*xref*` に出します。

| キー | コマンド |
| --- | --- |
| `C-<f3>` / `C-<f4>` | 索引のディレクトリを決める / 取り消す |
| `C-<f5>` / `C-<f6>` | シンボル / 定義を聞いて探す |
| `C-<f7>` | カーソルの所の定義を探す |
| `C-<f8>` | 探す前の所へ戻る |
| `C-<f9>` / `C-<f11>` | 次 / 前の結果へ移る |
| `C-<f10>` / `C-<f12>` | 次 / 前のファイルの結果へ移る |
| `M-<f9>` / `M-<f10>` | 結果のバッファを出す / 出すかを切り替える |

## 設定 (`M-x customize`)

説明の付いた変数を並べます。保存した値は `custom-file` (初めの値は `~/.rseditor.d/custom.scm`) に書き、初期設定ファイルのあとで読みます。`-q` では読みません。初期設定ファイルのあとで `require` する Lisp (Org など) の変数は、読み込んだときに初めの値へ戻ります。

| キー (`*Customize*`) | 動作 |
| --- | --- |
| `RET` | この起動の間だけ値を変える |
| `s` | 値を変えて保存する |
| `S` | 今の値を保存する |
| `r` | 変える前の値に戻し、保存した値を消す |
| `g` / `q` | 読み直す / 閉じる |

## SKK (`C-\`)

| キー | 動作 |
| --- | --- |
| 大文字 | 読み (▽) を始める。読みの途中の大文字は送り仮名の始め |
| `Q` | 空の読みを始める (数字で始まる読みに使う) |
| `SPC` / `x` | 次 / 前の候補 |
| `q` / `l` / `L` | カタカナ / 英数 / 全角英数 |
| `/` | 略語を入力する |
| `TAB` | 利用者の辞書の読みを補完する |
| `C-j` | 確定する。英数と全角英数ではひらがなに戻る |

確定した候補は利用者の辞書 (`skk-jisyo`) の先頭に移します。EUC-JP の辞書は `iconv` で読みます。利用者の辞書が UTF-8 でなければ、書き換えません。

## シェル (`M-x shell`)

`*shell*` バッファで、シェル (環境変数 `SHELL`。`explicit-shell-file-name` で変える) を動かします。始めのディレクトリは、呼んだバッファのディレクトリです。`cd` した先に、バッファのディレクトリも追従します。前置引数を付けると、バッファの名前を聞きます。

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `RET` | shell-send-input | 入力を送る。前の行では、その行をもう一度送る |
| `M-p` / `M-n` | shell-previous-input / shell-next-input | 入力の履歴をたどる |
| `C-a` | shell-beginning-of-line | 入力の始め (入力の外では行の始め) に移る |
| `C-c C-c` | shell-interrupt | 割り込む |
| `C-c C-d` | shell-send-eof | ファイルの終わりを送る |
| `C-c C-u` | shell-kill-input | 入力を消す |
| `C-d` | shell-delchar-or-send-eof | 次の文字を消す。バッファの終わりでは、ファイルの終わりを送る |

色は表示しません。`vim` や `top` のように端末の画面を使うプログラムは、`M-x term` か下のターミナルで動かしてください。

## eshell (`M-x eshell`)

`*eshell*` バッファで、Lisp で書いたシェルを動かします。前置引数を付けると新しいバッファを作り、数の引数は `*eshell*<N>` を開きます。行は eshell が解析し、外部のコマンドだけを `/bin/sh` に渡します。

| 書き方 | 説明 |
| ------ | ------ |
| `a; b`、`a && b`、`a \|\| b` | 順に実行、成功したら実行、失敗したら実行 |
| `a \| b` | パイプ。組み込みのコマンドと Lisp の式もつなげる |
| `> file`、`>> file`、`< file`、`2> file`、`2>&1`、`&> file` | リダイレクト |
| `> #<buffer 名前>`、`>> #<名前>`、`>>> #<名前>` | 出力をバッファに書く (置き換え、末尾、ポイントの位置) |
| `$VAR`、`$?`、`$_`、`$1`、`$*` | 変数、終了コード、直前の最後の引数、位置引数 |
| `${コマンド}`、`$(式)`、`(式)` | コマンドの出力、Lisp の式の値 |
| `*`、`?`、`[...]`、`**/` | ファイル名のパターン。合わなければそのまま |
| `for x in 1 2 {echo $x}` | 繰り返し |
| `if {コマンド} {…} {…}`、`unless`、`while`、`until` | 条件は `{コマンド}` か `(式)` |
| `!!`、`!$`、`!3`、`!-2`、`!ec` | 履歴の展開 |
| `*名前` | 別名や組み込みではなく、外部のコマンドを実行する |

組み込みのコマンドは `.` `source` `addpath` `alias` `unalias` `cd` (`cd -`、`cd -2`、`cd =`) `clear` `clear-scrollback` `echo` `exit` `export` `setenv` `unset` `history` `listify` `printnl` `pwd` `which` です。`man` と、2 つのファイルの `diff` は、専用のバッファで開きます。別名は `alias ll 'ls -l $*'` のように定義します。履歴と別名は `user-emacs-directory` の `eshell-history` と `eshell-aliases` に保存します。

| キー | コマンド | 説明 |
| ------ | --------- | ------ |
| `RET` | eshell-send-input | 行を実行する。コマンドの実行中は、コマンドに送る。前の行では、その行をもう一度実行する |
| `TAB` | eshell-complete | コマンド名、変数名、ファイル名を補完する |
| `M-p` / `M-n` | eshell-previous-input / eshell-next-input | 入力の履歴をたどる |
| `M-r` / `M-s` | eshell-previous-matching-input / eshell-next-matching-input | 正規表現に合う履歴を、前と後ろに探す |
| `C-a`、`C-c C-a` | eshell-beginning-of-line | 入力の始め (入力の外では行の始め) に移る |
| `C-c C-p` / `C-c C-n` | eshell-previous-prompt / eshell-next-prompt | 前と次のプロンプトに移る |
| `C-c C-r` | eshell-show-output | 直前の出力の始めに移る |
| `C-c C-o` | eshell-delete-output | 直前の出力を消す |
| `C-c M-o` | eshell-clear-scrollback | プロンプトより前を消す |
| `C-c C-c` | shell-interrupt | 実行中のコマンドに割り込む |
| `C-c C-d` | shell-send-eof | 実行中のコマンドに、ファイルの終わりを送る |
| `C-c C-u` | eshell-kill-input | 入力を消す |

## term (`M-x term`)

`*terminal*` バッファの端末エミュレータで、プログラムを動かします。起動するプログラムは、聞かれたときに指定します (省くと環境変数 `SHELL`。`explicit-term-file-name` で変える)。プログラムが動いていれば、同じバッファを出します。端末の大きさは、ウィンドウに合わせます。

起動した直後は char mode で、キーをそのままプログラムに送ります。`M-x`、`M-:`、`C-c` で始まるキーはエディタが受け持ちます。

| キー | コマンド | 説明 |
| :--- | :--- | :--- |
| `C-c C-c` | term-interrupt-subjob | `C-c` を送る |
| `C-c C-d` | term-send-eof | ファイルの終わり (`C-d`) を送る |
| `C-c C-j` | term-line-mode | line mode にする |
| `C-c C-k` | term-char-mode | char mode に戻る |
| `C-c` のあとに、ほかのキー | | `C-x` のあとにそのキーを押したのと同じ (`C-c o`、`C-c b`、`C-c k` など) |

line mode では、出力は書き換えられません。末尾の行をバッファで編集して送ります。

| キー | コマンド | 説明 |
| :--- | :--- | :--- |
| `RET` | term-send-input | 入力した行を送る |
| `M-p` / `M-n` | term-previous-input / term-next-input | 入力の履歴をたどる |

## エージェント (`M-x agent-shell`)

コーディングエージェントと、バッファ `Claude @ プロジェクト名` でやり取りします。準備と使い方は [エージェントのマニュアル](agent.md) にあります。

| キー | コマンド | 説明 |
| :--- | :--- | :--- |
| `RET` | agent-shell-submit | 入力を送る。見出しの上では、中身を開閉する |
| `M-RET` | agent-shell-submit-override | 作業中の回に指示を足す |
| `C-j` | newline | 入力の中で改行する |
| `C-c C-c` | agent-shell-interrupt | 確認してから、作業を中断する |
| `TAB` / `S-TAB` | agent-shell-next-item / agent-shell-previous-item | 次または前のプロンプト、見出し、ボタンに移る。入力の `/` と `@` の後の `TAB` は補完 |
| `n` / `p` | 同上 | 入力の外では移動し、入力の中では文字を打つ |
| `C-TAB` | agent-shell-cycle-session-mode | 次のモードに変える |
| `C-c C-m` | agent-shell-set-session-mode | モードを選ぶ |
| `C-c C-v` | agent-shell-set-session-model | モデルを選ぶ |
| `C-c C-t` | agent-shell-set-session-thought-level | 思考の深さを選ぶ |
| `C-c C-s` | agent-shell-set-session-config-option | 設定の項目と値を選ぶ |

エージェントが許可を聞くと、枠が出ます。枠の上では、次のキーで答えます。

| キー | 説明 |
| :--- | :--- |
| `y` | 今回だけ許可する |
| `!` | これからも許可する |
| `C-c C-c` | 断って、作業を中断する |
| `v` | 差分を `*agent-shell-diff*` に出す (`y` で許可、`C-c C-c` で断る、`q` で閉じる) |

`M-x agent-shell-send-region` は、リージョン (無ければ今の行) を、ファイルと行番号を付けて入力に入れます。そのほかのコマンドは [エージェントのマニュアル](agent.md) にあります。

## ターミナル

「≡」のメニューの「ターミナル表示」で、エディタのウィンドウの下に、ターミナルを出し入れします。ターミナルにフォーカスがあるあいだは、キーをシェルに渡します。

| キー | 動作 |
| :--- | :--- |
| `C-x o` | エディタへ戻る |
| `C-x` のあとに、`o` 以外のキー | `C-x` と、そのキーを、シェルに送る |

上の縁をドラッグすると、高さを変えられます。

# 結合試験仕様書

rs-editor の画面 (Tauri のアプリ) を、人が実際に操作して確かめる試験の仕様です。
単体試験 (`npm run test`、`cargo test --workspace`) では、画面 (CodeMirror の描画、IME、マウス) と Rust の核をつないだ動きを確かめられないため、この試験で補います。

## 1. 目的と範囲

- 目的は、画面を Rust の核につなぎ替えた作り (`docs/core_migration.md`。画面は核の frame を描き、キーと文字を核に送るだけ) で、エディタが実際のアプリで動くことを確かめること。
- 範囲は、起動、編集と表示 (キー、IME、マウス、ウィンドウ、スクロール、色付け)、ファイル (自動保存、バックアップ、フック)、バッファ、ヘルプ、`M-x grep`、`list-buffers`、dired、ブックマーク、ミニバッファの補完、`*Messages*` と `*Warnings*`、速さ。
- 範囲外は、字下げ、移動、検索、矩形など、コマンドの結果を Emacs の結果と自動で比べている機能 (`core/tests/` が確かめる)。ここでは、画面に出ることだけを確かめる。

## 2. 試験の環境

| 項目 | 内容 |
| --- | --- |
| 対象 | `npm run tauri:dev` で起動したアプリ、または `npm run tauri:build` で作ったアプリ |
| OS | Linux (Ubuntu など)。macOS と Windows では、キーの違い (Meta キー) だけ確かめる |
| 初期設定ファイル | `~/.rseditor` (試験の前に、読み込みの失敗が無いことを確かめる) |
| ログ | `~/.local/share/rseditor/logs/rseditor.log` |
| 試験用のファイル | `~/work/a.txt` (中身は `note`)、`~/work/sub/` (空のディレクトリ)、`~/work/src/` (`.rs` を含む) |

試験の前に、次を用意する。

1. `mkdir -p ~/work/sub ~/work/src`
2. `printf 'note\n' > ~/work/a.txt`
3. `printf 'fn main() {}\nfn helper() {}\n' > ~/work/src/main.rs`
4. アプリを起動し直して、前の試験の状態 (バッファ、ブックマーク) を消す。ブックマークは `~/.rseditor.d/bookmarks` を消す。

キーは Emacs の書き方で書く (`C-x` は Ctrl を押しながら x、`M-x` は Alt を押しながら x)。
「RET」は Enter。

## 3. 判定の基準

- 「期待する結果」の通りなら合格。
- 画面下に `Error:` が出たら、期待する結果に書いていない限り、不合格。
- 不合格のときは、番号、操作、実際の画面の文、ログの該当行を、結果の表に書く。

## 4. 試験項目

### 4.1 起動と初期設定

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-001 | 初期設定ファイルが正しい | アプリを起動する | `*scratch*` が出る。モードラインは `-:--- *scratch* [1/2]` で、`Lisp Interaction` と出る |
| IT-002 | 同上 | `C-x C-b` | 一覧に `*scratch*` と `*Messages*` が出る |
| IT-003 | 初期設定ファイルに、存在しないファイルの `load` を書く | アプリを起動する | 画面下に `Error:` が出る。`C-x b` `*Warnings*` RET で、`Error (initialization): An error occurred while loading the init file: …` が出る |
| IT-004 | `~/.rseditor` が無い | アプリを起動する | エラーなく起動する。`*Warnings*` のバッファは作られない (`C-x C-b` の一覧に無い) |
| IT-005 | 同上 | 初期設定ファイルに `(global-set-key "C-c h" 'hello)` と `hello` の `define-command` を書き、起動して `C-c h` | `hello` が動く |

### 4.2 バッファの切り替えと削除

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-010 | 起動直後 | `C-x C-f` `~/work/a.txt` RET | `note` が開く。モードラインは `-:--- a.txt [3/3]` |
| IT-011 | IT-010 の後 | `C-x b` `*scratch*` RET | `*scratch*` に戻る。モードラインは `[1/3]` |
| IT-012 | IT-010 の後 | `C-x b` `nothing` RET | 空の `nothing` バッファができる |
| IT-013 | `a.txt` を開いた (変更なし) | `C-x k` | `Kill buffer (default a.txt):` と聞く。RET で `a.txt` が消える (確認は出ない) |
| IT-014 | `a.txt` を開き、1 文字足した | `C-x k` RET | `Buffer a.txt modified; kill anyway? (yes or no)` と聞く |
| IT-015 | IT-014 の続き | `no` RET | 消さない。`a.txt` のまま。`yes` RET なら消える |
| IT-016 | `*scratch*` に文字を足した | `C-x k` RET | 確認なしで消え、別のバッファ (`*Messages*`) が出る |
| IT-017 | `C-x k` で `*scratch*` と `*Messages*` を全て消す | `C-x C-b` | `*scratch*` が作り直されている |
| IT-018 | 2 つ以上のバッファがある | `C-x k` で、名前に `*scratch*` と入力して RET | 指定したバッファが消える |

### 4.3 終了

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-020 | `*scratch*` に文字を足しただけ | `C-x C-c` | 確認なしで終了する |
| IT-021 | `a.txt` を開いて 1 文字足した | `C-x C-c` | `Modified buffers exist; exit anyway? (yes or no)` と聞く |
| IT-022 | IT-021 の続き | `no` RET | 終了しない。`yes` RET なら終了する |
| IT-023 | `a.txt` を開いて 1 文字足した | 窓の × ボタン | IT-021 と同じ確認が出る |
| IT-024 | `a.txt` を開いただけ (変更なし) | `C-x C-c` | 確認なしで終了する |

### 4.4 `*Messages*` と `*Warnings*`

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-030 | 起動直後 | `M-x` `bogus` RET、`C-x b` `*Messages*` RET | `Undefined command: bogus` が 1 行ある。モードラインは `-:%%- *Messages*` |
| IT-031 | IT-030 の後 | 文字を打つ | 入らない (読み取り専用) |
| IT-032 | `C-x 3` で窓を分け、右の窓に `*Messages*` を出し、左の窓に戻る | `M-x` `bogus2` RET | 右の窓の `*Messages*` に、すぐ `Undefined command: bogus2` が足される |
| IT-033 | `a.txt` を開いて変更した | `C-x C-s` | 画面下に `Wrote …`。`*Messages*` にも同じ行が足される |
| IT-034 | `*Messages*` を `C-x k` で消した | `M-x` `bogus` RET | `*Messages*` が作り直され、その行だけがある |
| IT-035 | 起動直後 | `M-:` `(display-warning 'test "hello" 'error)` RET | 別の窓に `*Warnings*` が出て、`Error (test): hello` がある。`C-x o` で移れる |
| IT-036 | IT-035 の後 | `M-:` `(display-warning 'test "quiet" 'debug)` RET | 窓は増えず、`*Warnings*` に `Debug (test): quiet` が足される |
| IT-037 | 起動直後 | `C-h e` | 別の窓に `*Messages*` が出る |

### 4.5 ヘルプ

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-040 | 起動直後 | `C-h k` `C-x C-f` | `*Help*` に `C-x C-f runs the command find-file` と、docstring が出る |
| IT-041 | 同上 | `C-h k` `C-f` | `C-f runs the command forward-char` と、docstring (`Move point N characters forward …`) が出る |
| IT-043 | 同上 | `C-h b` | `*Help*` にキーの割り当ての一覧が出る。`C-h b` と、Lisp の `global-set-key` で足したキーを含む |
| IT-044 | 同上 | `C-h l` | 最近押した 300 キーまで出る。直前に押した `C-h` と `l` も含む |
| IT-045 | 同上 | `C-h f` `find-file` RET | 定義したファイル (`files.scm`)、キー (`C-x C-f`)、引数の形、docstring が出る |
| IT-046 | 同上 | `C-h f` `kill-buffer` RET | `kill-buffer is an interactive Lisp function in 'window.scm'.` と、`C-x k` が出る |
| IT-047 | 同上 | `C-h v` `help-language` RET | 変数の値と docstring が出る |
| IT-048 | 同上 | `C-h w` `find-file` RET | `find-file can be invoked by C-x C-f.` と出る |
| IT-049 | 同上 | `C-h ?` | ヘルプの一覧 (`You have typed C-h, the help character.`) が出る。`q` で閉じる |
| IT-050 | 同上 | `C-h c` `C-x C-f` | 画面下に `C-x C-f runs the command find-file` と出る |
| IT-051 | 同上 | `C-h x` `grep` RET | `grep` の docstring が出る |
| IT-052 | 同上 | `C-h s` | 構文表の説明が出る |
| IT-053 | `*Help*` が出ている | `q` | `*Help*` の窓が閉じる |
| IT-164 | 起動直後 | `C-h t` | バッファ `TUTORIAL` (`LANG` が日本語なら `TUTORIAL.ja`) が開き、先頭に `RSEDITOR TUTORIAL` (または `RSEDITOR チュートリアル`) と出る。バッファは変更なしで、文字を打てる |
| IT-164A | 起動直後 | `C-h C-a` | `*Help*` バッファが開き、`rseditor <バージョン>`、`License: GPL-3.0-or-later`、`Repository: https://github.com/sluchin/rs-editor` が出る。`M-x about-rseditor` でも同じ |
| IT-165 | IT-164 の後、チュートリアルで文字を打った | `C-x b` で別のバッファへ、`C-h t` | 打った文字が残る同じバッファに戻る (作り直さない) |
| IT-166 | 起動直後 | `C-u C-h t`、`Japanese` RET | バッファ `TUTORIAL.ja` が開く |
| IT-167 | `C-h f` `find-file` RET で、docstring に `名前'` の形でヘルプのある名前が出ている | `*Help*` を見て、その名前を押す | ヘルプのある名前は青い下線で描かれ、押すとその名前のヘルプに替わる。ヘルプの無い名前は、色が付かない。`TAB` と `RET` でも、同じ動きになる |
| IT-168 | `F8` でツリーを出す | 右の端にマウスを合わせて左右に引く。`F9` のあとで `{` と `}` を押す | 端で、カーソルが左右の矢印になり、引いた分だけ幅が変わる。120px より狭く、600px より広くはならない。`{` で 20px 狭く、`}` で 20px 広くなる |
| IT-169 | `F9` でツリーに移り、ディレクトリの行で `a`、名前 `x.txt`、`RET` | 続けて `A`、名前 `sub`、`RET`。ファイルの行で `r`、新しい名前、`RET`。`d` のあと `y` (別のキーなら、やめる) | `x.txt` ができて、開く。`sub` ができる。名前が変わる。`y` でだけ消える。ツリーは、そのたびに読み直す。同じ名前、`/` を含む名前は、できずに赤い知らせが出る |
| IT-170 | 数行のテキストで、`C-SPC` のあと `C-x SPC`、`C-n` と `C-f` で動かす | 動かしたあとに、`C-w` や `M-w` を押す | 動かすたびに、カーソルとマークを角にした矩形だけが青く強調され、行全体は強調されない。短い行は、桁に届いた所までが強調される。`C-g` で、強調が消える。`C-w` は、強調した矩形だけを切る |
| IT-171 | IT-170 の矩形を選んだまま | `C-x C-x`、`C-o`、(新しく矩形を選んで) `C-t` と `x` RET、(`C-x r k` で矩形を消したあとで、また選んで) `C-y` | `C-x C-x` で、カーソルが同じ行の反対の角へ動き、矩形は変わらない。`C-o` で、矩形の幅だけ空き、右へずれる。`C-t` で、各行の矩形が `x` に変わる。`C-y` で、矩形の左上に、消した矩形が入る。どれも、矩形の選択は終わる (`C-x C-x` は続く) |
| IT-172 | `M-x delete-selection-mode` を入れ、`C-SPC` で数文字を選ぶ | 文字を打つ。`C-SPC` で選び直して、`DEL`、`C-d`、`RET`、(何かを `M-w` で写したあとで) `C-y` を、それぞれ押す | 選んだ範囲が消えて、打った文字、改行、貼った文字に置き換わる。`DEL` と `C-d` は、範囲だけを消す。モードを切る (`M-x delete-selection-mode`) と、選んだ範囲は残ったまま、後ろに文字が入る |
| IT-173 | 数行のテキストを開く | `M-x display-line-numbers-mode`、`M-x hl-line-mode`、`M-x visual-line-mode` (長い行がある) を順に実行する。`M-x column-number-mode` と `M-x show-paren-mode` も実行する | 行番号が左に出る。カーソルの行に背景が付く。長い行が窓の端で折り返す。モードラインから `C` が消える。括弧の強調が出なくなる。もう一度実行すると、元に戻る |
| IT-174 | `M-x overwrite-mode` を入れる (または `<insert>`) | 行の途中で文字を打つ。行末で打つ | 後ろの文字を置き換える。行末では、次の行を消さずに足す。もう一度 `<insert>` で、挿入に戻る |
| IT-175 | `M-x electric-pair-mode` を入れる | `(` `[` `{` `"` を打つ。続けて、閉じる文字を打つ | 対の文字が入り、カーソルは間に居る。閉じる文字を打つと、後ろの閉じる文字を越える。次が文字の前では、対にしない |
| IT-176 | `M-x auto-fill-mode` を入れ、`C-x f` で幅を 20 にする | 20 桁を越えるまで、単語と空白を打つ | 空白を打つと、幅を越えた単語の前で行が折れて、字下げは前の行と同じになる |
| IT-177 | `F3` でマクロを 2 つ作る (1 つ目: `x` を打つ、2 つ目: `y` を打つ。それぞれ `F4` で終える) | `C-x C-k C-n`、`C-x C-k C-p`、`C-x C-k C-t`、`C-x C-k C-v`、`C-x C-k C-d` を押す | 押すたびに、今のマクロが環の中で入れ替わり、エコー領域にキーが出る。`F4` で動かすマクロが変わる。`C-x C-k C-d` で今のマクロが消えて、次のマクロになる |
| IT-178 | 数行のテキストで、`C-SPC` で範囲を選ぶ。`F3` `M-<` `-` `F4` でマクロを作る | `C-x C-k r` を押す | 選んだ各行に、マクロが動く。`C-x C-k b` で `C-c m` を割り当てると、`C-c m` でマクロが動く |
| IT-179 | `F3` `C-x q` `x` `F4` でマクロを作る (`C-x q` は覚えるだけ) | `C-u 3 F4` で動かす | 2 回目の `C-x q` で、`Proceed with macro?` と聞く。`y` か SPC なら、続けて `x` を打つ。ほかのキーなら、マクロが止まる |
| IT-180 | Rust のファイルを開く (`fn` を含む) | `M-g i` を押して、`fn` の名前の途中まで打って Tab、RET | 補完の候補は、ファイルの `fn` `struct` `enum` `trait` `mod` `type` の名前。選ぶと、その行の先頭の文字に移る。元の位置は、`C-u C-SPC` で戻れる |
| IT-181 | `M-x eldoc-mode` を入れ、`*scratch*` で `(string-join` と打つ | 続けて空白を打つ。`)` で閉じて、外へ出る | 呼び出しの中で、エコー領域に `(string-join ...)` の使い方が出る。外に出ると出ない。`M-x eldoc-mode` で止まる |
| IT-182 | `M-x ielm` | `(+ 1 2)` RET、`(car 5)` RET、`M-p` | `*ielm*` に出て、プロンプト (`ELISP>`) の後の式が評価されて、値が次の行に出る。失敗は `***` で始まる行に出る。`M-p` で、前の入力が戻る |
| IT-183 | `F8` でツリーを出し、`{` で幅を変える | アプリを閉じて開き直す。ファイルを別のアプリで作ってから、このアプリの窓に戻る | 開き直すと、同じ根のツリーが同じ幅で出る。窓へ戻ると、作ったファイルがツリーに出る |
| IT-184 | `M-x project-tree-set-root` | ディレクトリを入力して RET | そのディレクトリを根にしたツリーが出る |
| IT-185 | `/usr/local/share/rseditor/site-lisp/site-start.scm` に `(define site-loaded 1)` を置く | `rseditor` と、`rseditor --no-site-file` と、`rseditor -Q` を、それぞれ起動して、`M-: site-loaded` | 引数なしでは `1` と出る。`--no-site-file` と `-Q` では、未定義のエラーになる |
| IT-186 | ほかの利用者のホームに `.rseditor` がある | `rseditor --user その利用者` | その利用者の初期設定ファイルを読む (`user-init-file` で確かめる) |
| IT-187 | `M-x` に `kill` と入力して Tab を押し、候補の一覧を出す | `M-<down>` を 2 回、`M-<up>`、`RET` | 選んだ候補が反転して出る。`RET` で、その候補が入力に入り、一覧が消える (確定はしない)。もう一度 `RET` で実行する |
| IT-188 | `M-x` に `f-f` と入力して Tab を押す | 結果を見る | `find-file` に補完される。複数に当たる入力 (`f-c` など) は、入力のまま一覧を出す |
| IT-189 | `LANG=ja_JP.UTF-8` で起動し、`C-h f` に `find-file` を入力する | `*Help*` で `e` を 2 回押す | 初めは訳した説明が出る。1 回目で元の英語の説明に、2 回目で訳した説明に戻り、エコー領域に知らせが出る |
| IT-190 | `*scratch*` で `M-x paredit-mode` を入れ、`(` `a` `SPC` `b` と打つ | `)` を打つ。`C-b` を 2 回押して、`M-s` | `(` で `()` が入り、`)` で閉じ括弧の後ろへ動く。`M-s` でリストの括弧が取れ、中身が残る。`DEL` は、空の `()` なら対ごと、中身があれば括弧を越えるだけ |
| IT-191 | 見出し (`#` から `###`)、強調、`` `code` ``、リンク、リストを書いた `.md` のファイルを開く | `C-c C-n`、`C-c C-f`、`C-c C-u`、`C-c C--` | モードラインに Markdown と出る。見出しが色と太字で出る (レベルごとに色が違う)。キーで見出しの間を動き、`C-c C--` で `#` が 1 つ減る |
| IT-192 | `C-\` で SKK を入れ、`k` `a` `q` `k` `a` `q` と打つ | `K` `a` `n` `j` `i` と打ち、`SPC` を 2 回、`x` を 1 回 | `かカ` と出る。`▽かんじ` が、`SPC` で `▼漢字` (辞書があれば) になり、2 回目で次の候補、`x` で前の候補に戻る。続けて文字を打つと確定する。辞書に無い読みは、ミニバッファで語を聞き、`~/.skk-jisyo` に書く |
| IT-193 | `F3` `a` `b` `F4` でマクロを作る | `C-x C-k RET`、続けて `C-e x` を足して `C-c C-c`、`F4` | `*Edit Macro*` に `a b` が文で出る。`C-c C-c` でバッファが消え、`F4` で `a b C-e x` の動きをする |
| IT-194 | `lisp/simple.scm` の字下げを乱す (例: `with-current-buffer` の本体を 1 桁にする) | `npm run format:scheme:check` を動かし、`npm run format:scheme` で直す | 乱したファイルの名前が出て、終了の符号は 1。`format:scheme` で字下げが 2 桁に戻り、再び `--check` が通る |
| IT-195 | `lisp/` の `.scm` の関数に、定義していない名前の呼び出しを書き足す | `npm run lint:scheme` を動かす | `ファイル:行: undefined name: 名前` が出て、終了の符号は 1。その行の終わりに `; scmlint:ignore` を足すと出なくなる |
| IT-196 | 3 コマンドのキーボードマクロ (`C-a` `C-k` `C-e` など) を作る | `C-x C-k SPC` を押し、SPC、`n`、`!` で答える | コマンドごとに `Next: C-k ...` と聞く。SPC で実行、`n` で飛ばし、`!` で残りを全部動かす。`q` で止まる |
| IT-197 | `lisp/` の `.scm` の関数に、使わない `let` の変数 (`(let ((a 1)) 2)`) を書き足す | `npm run lint:scheme` を動かす | `ファイル:行: unused variable: a` が出て、終了の符号は 1。名前を `_a` にすると出なくなる |
| IT-198 | 初めての起動 (`localStorage` が空) | アプリを開く | タブの行も、サイドバーのツリーも、ターミナルも出ていない (画面の上に、「≡」だけの細い行がある)。「≡」のメニューの 3 つのチェックは、すべて外れている |
| IT-199 | IT-198 の後 | `C-x t 2` のあと、2 つめのタブの「×」を押す。`F8` でツリーを消して、アプリを開き直す | 「×」でタブが閉じ、1 つに戻る。開き直すと、ツリーは消えたまま (消した状態を保つ) |
| IT-200 | 3 つ以上のタブを作る (`C-x t 2` を 2 回) | 1 つめのタブを押したまま、右へ動かして 3 つめの上で放す | 放したタブが 3 番目に移る。選んでいたタブは、選んだままで、動かしても切り替わらない。動かした直後の放した場所のクリックでは、タブを選ばない |
| IT-201 | 起動直後 | タブの行の右端の「≡」を押す。「rseditor について」を選ぶ | メニューに「新しいタブ」と「rseditor について」が出る。ダイアログに、バージョン (`tauri.conf.json` の値)、`GPL-3.0-or-later`、リポジトリの URL が出る。「閉じる」、`Esc`、`Enter`、ダイアログの外を押すと閉じる。メニューは、外を押すか `Esc` でも閉じる |
| IT-202 | 起動直後 | 「≡」のメニューの「新しいタブ」を選ぶ | タブが増える (`C-x t 2` と同じ) |
| IT-203 | `C-x C-f` でミニバッファを開く (まだ答えない) | タブの行のタブ、「×」、「+」、別のウィンドウ (`C-x 2` で分けてあるとき) を順に押す。そのあと、ウィンドウの上で `C-g` を押す。もう一度 `C-x C-f` を開いて、ウィンドウの上で `a` を押す | ミニバッファは開いたまま、タブが切り替わり、閉じ、増え、押したウィンドウにカーソルが動く (Emacs と同じ)。固まらない。`C-g` で、ミニバッファの入力をやめる。`a` を押すと、フォーカスがミニバッファに戻る (ミニバッファの外では、文字を打てない) |
| IT-204 | 別のバッファを出して、`C-x t 2` で新しいタブを作る。`M-x` を開く | タブを作る。`M-x` のあと `↑` `↓` を押す | 新しいタブは `*scratch*` を出し、元のタブは元のバッファのまま。`↑` で履歴の古い方、`↓` で新しい方、一番新しい先で入力していた文字が出る (`M-p` `M-n` と同じ) |
| IT-205 | 初期設定ファイル (`~/.rseditor`) があり、`(require 'howm)` などで別のファイルを読んでいる | 起動して `C-x b` `*Messages*` RET | `Loading /…/.rseditor (source)...done` と、読んだファイルごとの `Loading /…/howm.scm (source)...done` が、読んだ順に並ぶ (Emacs の起動と同じ) |
| IT-206 | `F8` でツリーを出す | `M-x` を開く。タブの行と、画面の下のミニバッファの位置を見る | タブの行とミニバッファは、ツリーの右 (エディタの側) だけにあり、ツリーの上と下には、かぶらない。補完の一覧も、ツリーの右に出る |
| IT-207 | `C-x C-f` でミニバッファを開く | ウィンドウの「×」を押す | 問いをやめて、終わる (保存していないバッファがあれば、終わってよいか聞く) |
| IT-208 | 起動直後 | 「≡」のメニューの「プロジェクトツリー表示」と「タブ表示」のチェックを外す。アプリを終了して、起動し直す | ツリーとタブの行が消える (タブの行の代わりに、「≡」だけの細い行が残る)。起動し直しても、隠したままになる。もう一度チェックを付けると、戻る |
| IT-209 | 起動直後 | 「≡」のメニューの「ターミナル表示」にチェックを付ける。`ls` を打つ。上の縁をドラッグする。`C-x o` を押して、エディタで文字を打つ。チェックを外して、付け直す | エディタのウィンドウの下に、ターミナルが出て、シェルが動き、`ls` の結果が出る。ドラッグで高さが変わる。`C-x o` で、エディタにキーが届く。外しても、シェルは動いたままで、付け直すと、同じシェルが出る |
| IT-210 | ターミナルを出している | アプリを終了して、起動し直す。ターミナルで `exit` を打つ | 起動し直すと、前と同じ高さで、ターミナルが出る。`exit` で、ターミナルが消え、チェックが外れる (もう一度付けると、新しいシェルが出る) |
| IT-211 | ツリーを出している | ディレクトリを右クリックして「プロジェクトルートに設定」を選ぶ。アプリを終了して、起動し直す | ツリーの根が、そのディレクトリになる。起動し直しても、その根で出る。ファイルを右クリックしても、メニューは出ない |
| IT-212 | 初期設定ファイルに `(set! project-tree-default-root "~/src")` と書く | 起動して、「≡」のメニューの「プロジェクトツリー表示」にチェックを付ける (または `F8`) | `~/src` を根にしたツリーが出る (バッファのプロジェクトの根は、使わない)。この設定を消すと、バッファのプロジェクトの根を使う |

### 4.6 `M-x grep` と `next-error`

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-060 | `~/work/src/main.rs` がある | `M-x` `grep` RET | `In directory:` と聞く。既定は `~/` |
| IT-061 | IT-060 の続き | `~/w` と打って Tab | `~/work/` に補完される (`~/` で始まる名前の補完) |
| IT-062 | IT-061 の続き | `~/work/s` Tab | `~/work/s` から `~/work/sub/`、`~/work/src/` の候補になる |
| IT-063 | IT-060 の続き | `~/work/src/` RET、パターンに `fn` RET | `*grep*` が出て、`main.rs:1:fn main() {}` と `main.rs:2:fn helper() {}` が出る |
| IT-064 | IT-063 の後 | `*grep*` で 1 行目に移って RET | `main.rs` が開き、1 行目にカーソルがある |
| IT-065 | IT-063 の後 | `M-g n`、`M-g p` | 次と前の一致へ移る。最後の次は `Moved past last grep hit`、最初の前は `Moved back before first grep hit` と出る |
| IT-066 | 一致が無いパターンで `grep` | 実行 | `*grep*` に `no matches` が出る |
| IT-067 | 続けて `grep` を 2 回、3 回と実行する | 実行 | 毎回、`*grep*` が新しい結果で作り直される (2 回目以降も出る) |
| IT-068 | ディレクトリに `~/` を指定する (ホーム全体) | `grep` | `node_modules`、`target`、`.` で始まる名前のディレクトリは探さない。数秒以内に終わる |
| IT-069 | 起動直後 | `M-g n` | `No buffers contain error message locations` と出る (エラーで止まらない) |

### 4.7 `list-buffers` (`C-x C-b`)

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-070 | `a.txt` を開いて変更した | `C-x C-b` | `*Buffer List*` に、`CRM Buffer Size Mode File` の見出しと、各バッファの行が出る。`a.txt` の行に `*` が付く |
| IT-071 | IT-070 の続き | `n`、`p` | 次の行、前の行に移る |
| IT-072 | IT-070 の続き | 行を選んで RET (または `f`) | その行のバッファが出る |
| IT-073 | IT-070 の続き | `o` | その行のバッファを、別の窓に出す (窓の操作が足りないときは、`TODO.md` の通り) |
| IT-074 | IT-070 の続き | `q` | `*Buffer List*` の窓が閉じる |
| IT-075 | `*Messages*` がある | `C-x C-b` | `*Messages*` の行の 2 列目に、読み取り専用の印 (`%`) が出る |

### 4.8 dired (`C-x d`)

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-080 | `~/work` がある | `C-x d` `~/work` RET | `ls -al` 形式の一覧が出る。モードラインは `Dired by name` |
| IT-081 | IT-080 の続き | `M-x` `revert-buffer` RET | 一覧が作り直される |
| IT-082 | IT-080 の続き | `C-x C-f` | ミニバッファの既定が `~/work/` になる (dired のディレクトリ)。`a.txt` RET で開く |
| IT-083 | IT-080 の続き | `C-x d` `~/work/sub` RET | `~/work/sub` の dired が別のバッファで開く。`C-x d` `~/work` RET で、元の dired に戻る |
| IT-084 | 同上 | `C-x C-b` | 一覧の `Mode` の列に `Dired by name` が出る |
| IT-085 | `a.txt` を開いている | `M-x` `dired-jump` RET | `a.txt` のあるディレクトリの dired が開く |

### 4.9 ブックマーク

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-090 | ファイルを開いていない (`*scratch*`) | `C-x r m` | `Error: Buffer not visiting a file` が出る |
| IT-091 | `a.txt` を開いて、カーソルを動かした | `C-x r m` RET | ブックマークの名前を聞く。既定は `a.txt`。RET で登録され、`~/.rseditor.d/bookmarks` ができる |
| IT-092 | IT-091 の後 | 別のバッファに移り、`C-x r b` `a.txt` RET | `a.txt` が開き、カーソルが登録した位置にある |
| IT-093 | IT-091 の後 | `M-x` `bookmark-bmenu-list` RET | `*Bookmark List*` に、`a.txt` の行が出る |
| IT-094 | ブックマークが 1 つも無い | `C-x r b` | `Error: No bookmarks` が出る |
| IT-095 | IT-091 の後、アプリを終了して起動し直す | `C-x r b` `a.txt` RET | 前の起動で登録したブックマークで、`a.txt` が開く |

### 4.10 ミニバッファの補完

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-100 | 起動直後 | `M-x` `find-fi` Tab | `find-file` に補完される |
| IT-101 | 同上 | `C-x C-f` `~/w` Tab | `~/work/` に補完される |
| IT-102 | 同上 | `C-x C-f` `/tm` Tab | `/tmp/` に補完される |
| IT-103 | 同上 | `C-x b` `*S` Tab | `*scratch*` に補完される |
| IT-104 | ミニバッファで入力中 | `C-g` | 入力をやめ、`Quit` と出る |

### 4.11 読み取り専用

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-110 | 起動直後 | `C-x b` `*Messages*` RET、文字を打つ | 入らない。モードラインの状態は `%%` |
| IT-111 | IT-110 の続き | `M-:` `(set-buffer-read-only #f)` RET、文字を打つ | 打てる。モードラインの状態は `%*` |
| IT-112 | IT-111 の続き | `M-:` `(set-buffer-read-only #t)` RET | また打てなくなる |
| IT-113 | `C-h f` で `*Help*` を出した | `*Help*` で文字を打つ | 入らない |

### 4.12 Lisp の実行

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-120 | `*scratch*` | `(+ 1 2)` と書いて `C-x C-e` | 画面下に `3` が出る。`*Messages*` にも `3` が足される |
| IT-121 | 同上 | `M-:` `(car 1)` RET | `Error:` で始まる文が出る。アプリは動き続ける |
| IT-122 | 同上 | `M-:` `(define-command (hi) (message "hi"))` RET、`M-x` `hi` RET | `hi` が出る |
| IT-123 | `*scratch*` | `(read-string "Name: ")` を `C-x C-e` で評価し、答えを入力 | ミニバッファで聞き、答えが返る。`C-g` で `Quit` |

### 4.13 編集と表示

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-130 | `a.txt` を開いた | 文字を打つ、`C-f`、`C-b`、`C-n`、`C-p`、`C-a`、`C-e`、`M-f`、`M-b` | 文字が入り、カーソルが Emacs と同じく動く。モードラインの行と列が変わる |
| IT-131 | 同上 | `C-SPC` で印を付けて `C-n` で動き、`C-w`、`C-y`、`M-y` | 選んだ範囲に色が付き、切り取り、貼り付け、前に切ったものとの入れ替えができる |
| IT-132 | 同上 | `C-/` を数回、`C-g` の後に `C-/` | 元に戻す。`C-g` の後は、やり直す |
| IT-133 | 同上 | `C-s` `no` | 一致する所に移り、エコー領域に `I-search: no` と出る。`C-s` で次へ、RET で止める。`C-g` で元の位置に戻る |
| IT-134 | 同上 | `M-%` `note` RET `memo` RET、`y` | 置き換えを聞き、`y` で置き換える |
| IT-135 | 同上 | `C-x (`、`hello`、`C-x )`、`C-x e` | `hello` がもう一度入る |
| IT-136 | 同上 | `C-x 2`、`C-x 3`、`C-x o`、`C-x 0`、`C-x 1` | ウィンドウが上下と左右に分かれ、移り、消える。それぞれにモードラインがある |
| IT-137 | `C-x 2` で同じバッファを 2 つ出した | 片方で文字を打つ | もう片方にも、すぐ同じ文字が出る |
| IT-138 | 100 行以上のファイルを開いた | `C-v`、`M-v`、`C-l` を 3 回、`M-r` を 3 回 | 1 画面ずつ動く。`C-l` で、カーソルの行が中、上、下に来る。`M-r` で、カーソルが中、上、下の行に動く |
| IT-139 | 同上 | 本文をマウスで押す、ドラッグする | 押した所にカーソルが動く。ドラッグした範囲が選ばれる (`C-w` で切れる) |
| IT-140 | 同上 | 日本語の入力 (IME) で `にほんご` を変換して確定する | 変換中の文字は出るが核には送らず、確定した `日本語` だけが入る。`C-/` で一度に消える |
| IT-141 | `*scratch*` | 文字の貼り付け (Ctrl+Shift+V など、OS の貼り付け) | 貼り付けた文字が入る |
| IT-142 | `.scm` のファイルを開いた | 見る | Emacs の scheme-mode と同じ色が付く。括弧の上で、対の括弧が強調される |
| IT-143 | `*scratch*` | `M-x` `highlight-regexp` RET `foo` RET RET | `foo` に下線 (既定の face `hi-yellow`) が付く。`M-x` `unhighlight-regexp` で消える |
| IT-144 | `.org` のファイルを開いた (`(require 'org)` を初期設定に書く) | 見出しで `TAB` | 見出しの下が閉じ、もう一度で開く。見出しの色が付く |
| IT-145 | 読み取り専用のバッファ (`*Messages*`) | `C-k` | `Buffer is read-only: #<buffer *Messages*>` と出て、消えない |

### 4.14 ファイル

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-150 | `a.txt` を開いて 1 文字足した | 30 秒、何もしない | 画面下に `Auto-saving...done` と出る。`~/work/#a.txt#` ができ、足した文字を含む |
| IT-151 | IT-150 の後 | `C-x C-s` | `~/work/a.txt~` (前の中身 `note`) ができ、`~/work/#a.txt#` が消える |
| IT-152 | IT-151 の後 | もう一度足して `C-x C-s` | `~/work/a.txt~` は前のまま (訪れてから初めての保存だけ、バックアップを作る) |
| IT-153 | `#a.txt#` が `a.txt` より新しい (IT-150 の後、保存せずに `C-x k` `yes`) | `C-x C-f` `~/work/a.txt` RET、`M-x` `recover-this-file` RET `yes` RET | 自動保存の中身に戻る |
| IT-154 | 初期設定ファイルに `(add-hook 'find-file-hook (lambda () (message "opened %s" (buffer-name))))` | `C-x C-f` `~/work/a.txt` RET | `opened a.txt` と出る。開いているファイルをもう一度開いても出ない |
| IT-155 | 初期設定ファイルに `(add-hook 'after-save-hook (lambda () (message "saved")))` | 書き換えて `C-x C-s` | `saved` と出る |
| IT-156 | `a.txt` を開いた | 別のエディタで `a.txt` を書き換え、`M-x` `revert-buffer` RET `yes` RET | 新しい中身になる。`C-/` で元に戻せる |
| IT-157 | サイドバーを出す (`F8`) | ファイルを押す | 選んでいるウィンドウに開く。今のファイルが強調される |
| IT-158 | `~/work/new.txt` が無い | `C-x C-f` `~/work/new.txt` RET、文字を足して `C-x C-s`、もう一度足して `C-x C-s` | 初めの保存では `~/work/new.txt~` はできず、2 度目の保存でできる (Emacs と同じ) |
| IT-159 | `*scratch*` に文字を足した | `C-x C-w` `~/work/w.txt` RET | `~/work/w.txt` に書かれ、バッファの名前が `w.txt` になる |
| IT-160 | `*scratch*` で、リージョンを選んだ | `M-x` `write-region` RET `~/work/r.txt` RET。もう一度同じ操作をして `no` RET | リージョンだけが書かれる。2 度目は `File ... already exists; overwrite anyway? (yes or no)` と聞き、`no` なら書かない |
| IT-161 | `~/work/a.txt` がある | `M-x` `copy-file` RET `~/work/a.txt` RET `~/work/sub/` RET (ディレクトリ) | `~/work/sub/a.txt` に写る |
| IT-162 | `~/work/a.txt` を開いた | `M-x` `set-visited-file-name` RET `~/work/v.txt` RET、`M-x` `basic-save-buffer` RET | バッファの名前が `v.txt` になり、`~/work/v.txt` に書かれる |
| IT-163 | ファイルを開いて書き換えた | `M-x` `do-auto-save` RET | `Auto-saving...done` と出て、`#名前#` ができる |

### 4.15 速さ

| 番号 | 事前の状態 | 操作 | 期待する結果 |
| --- | --- | --- | --- |
| IT-160 | 10 MB のファイル (`seq 1 1500000 > ~/work/big.txt`) | `C-x C-f` で開く | 数秒以内に開く |
| IT-161 | IT-160 の後 | 文字を打ち続ける、`C-n` を押し続ける、`M->`、`M-<` | 打った文字とカーソルが遅れずに出る |

## 5. 結果の記録

試験のたびに、次の表を `docs/integration_test_results/` に、日付 (`2026-11-02.md` など) の名前で作る。

| 番号 | 結果 (合格 / 不合格 / 対象外) | 備考 (不合格のときは、実際の画面の文とログの該当行) |
| --- | --- | --- |
| IT-001 | | |

## 6. 不合格のときの扱い

1. 不合格の番号と再現の手順を、`TODO.md` か Issue に書く。
2. 直したら、同じ番号をもう一度試し、合格を確かめる。
3. 単体試験 (`tests/frontend/`、`core/tests/`) で確かめられるものは、その試験を足す。足したら、この仕様書の該当の番号に、試験の名前を書く。

## 7. 既知の違い (不合格にしない)

- `C-h f` で、Rust の組み込みの手続き (`car`、`insert` など) は、docstring が `Not documented.` になる (`TODO.md` の Phase 18)。
- `kill-buffer` を Lisp から名前付きで呼ぶと、聞かずに消す (書き換えたファイルのバッファならエラー)。
- 古い JSON 形式のブックマークは、読み込まない。
- dired には、`RET`、`n`、`p`、`^`、`g` などの専用のキーがまだ無い (一覧と `dired-jump` だけ)。

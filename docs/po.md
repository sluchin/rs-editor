# docstring の翻訳 (PO ファイル)

rs-editor の Lisp の関数と変数の docstring は英語で書き、翻訳は gettext の PO 形式のファイル (`po/*.po`) に置きます。
`C-h f` (`describe-function`) は、変数 `help-language` の言語の翻訳があれば翻訳を、無ければ英語の docstring を `*Help*` に出します。

エコー領域に出すメッセージ (`message`、`error`、`user-error`) の書式も、同じ PO ファイルで訳します。
`msgctxt` の無い項目が、メッセージの書式です。`msgid` は、`lisp/*.scm` の `(message "書式" ...)` に書いた、英語の書式そのものです (「メッセージの翻訳」)。

## ファイル

| ファイル | 内容 |
| --- | --- |
| `lisp/*.scm` | docstring の元 (英語) |
| `po/rseditor.pot` | 全ての docstring の一覧 (テンプレート)。`tools/po/update.py` が作る生成物なので、手で直さない |
| `po/ja.po` | 日本語の翻訳。`msgstr` を手で書く |
| `tools/po/update.py` | `lisp/*.scm` から docstring を集めて、POT を作り、各言語の PO に混ぜる (gettext の `xgettext` と `msgmerge` に当たる) |
| `core/build.rs` | `po/*.po` を、ビルドのときに `.mo` (gettext のバイナリ形式) に変える。翻訳の無い項目と、`fuzzy` の項目は入れない。`msgfmt` は要らない (純 Rust の `polib` を使う) |
| `core/src/scheme/po.rs` | エディタが翻訳を引く所。`.mo` を埋め込み (`include_bytes!`)、`gettext` の crate で読む |

PO の 1 つの項目は次の形です。

```po
#: lisp/org.scm
msgctxt "function:org-cycle"
msgid "Move to the next table field, cycle the heading, or indent."
msgstr "表なら次の欄へ, 見出しなら開け閉め, ほかは字下げ (TAB)."
```

- `msgctxt` は `function:名前` (関数とコマンド) か `variable:名前` (変数)。
- `msgid` は英語の docstring、`msgstr` はその翻訳です。

## 手順

### 1. docstring を英語で書く

- 関数とコマンド (`define`、`define-command`) は、引数の後に文字列を書きます。

  ```scheme
  (define (org-take items n)
    "Return the first N elements of ITEMS."
    ...)
  ```

  本体が文字列だけの関数では、その文字列は docstring になりません (値です)。docstring を付けるときはその前に書きます。
- 変数は、`define` の 3 つ目に書きます。

  ```scheme
  (define org-directory "~/org" "Directory where Org files are kept.")
  ```

- Emacs の書き方に合わせます。
  - 1 行目は、それだけで分かる 1 つの文にします (命令形: `Return ...`、`Move ...`)。
  - 引数は大文字で書きます (`ITEMS`、`N`)。
  - ほかの関数や変数は、`` `org-directory' `` のように書きます。
  - 文字列の中の `"` と `\` は、`\"` と `\\` にします。

### 2. PO を作り直す

```sh
npm run po:update
```

`tools/po/update.py` が、次のことをします。

- `lisp/*.scm` の外側の `define` と `define-command` から docstring を集め、`po/rseditor.pot` を作り直す。
- 各言語の PO (`po/*.po`) に混ぜる。
  - 新しい docstring は、`msgstr ""` (訳が空) の項目として足す。
  - docstring の文が変わったものは、今までの訳に `#, fuzzy` の印を付け、元の英文を `#| msgid` に残す。
  - 無くなった docstring の項目は消す。
- 言語ごとに、訳した数、`fuzzy` の数、訳していない数を出す。

```text
po/ja.po: 534 translated, 0 fuzzy, 0 untranslated
```

### 3. 訳す

`po/ja.po` を開いて、次のように直します (エディタで直すか、Poedit などの翻訳の道具を使う)。

- 訳していない項目: `msgstr ""` に訳を書く。
- `fuzzy` の項目: `#| msgid` (元の英文) と今の `msgid` を比べて訳を直し、`#, fuzzy` の行と `#|` の行を消す。
  `fuzzy` のままの訳は使われず、英語の docstring が出る。

訳の書き方:

- 文の終わりは「.」、文の中の区切りは「,」にします (`po/ja.po` の、ほかの訳に合わせる)。
- 引数の名前 (`ITEMS` など) は、英語のまま残します。
- 改行の位置は、英語と同じでなくてもかまいません。
- コマンドの訳には、キーを添えてもかまいません (`"今の木を浅くする (M-S-左)."`)。

### 4. 確かめる

```sh
npm run po:update   # 訳していない数と fuzzy の数が 0 か
npm run check       # po:check (作り直し忘れ) を含む
```

- `npm run po:check` (`update.py --check`) は、ファイルを書かずに、作り直しが要れば失敗します。docstring を変えて `npm run po:update` を忘れると、`npm run check` (CI) で見つかります。
- PO はビルドのときに埋め込むので、アプリで見るにはビルドし直します。
- アプリで `C-h f` を押し、関数の名前を入れて訳が出るかを見ます。英語と比べるときは、`M-:` で `(set! help-language "en")` にします (戻すときは `"ja"`)。

## メッセージの翻訳

`lisp/*.scm` の `(message "書式" 引数...)`、`(error "書式" 引数...)`、`(user-error "書式" 引数...)` の、最初の引数が文字列のリテラルのとき、その文字列が `po/rseditor.pot` の項目 (`msgctxt` なし) になります。
`npm run po:update` で集め、`po/ja.po` の `msgstr` に訳します。

- 訳した書式に、`%s` や `%d` を、元と同じ順序と個数で入れる (位置を指定する `%1$s` は使えない)。
- 実行のときは、`message`、`error`、`user-error` が、最初の引数を、変数 `message-language` の言語で引き直してから、`format` に渡す。訳が無ければ、英語のまま出す。
- `message-language` の既定は `"en"`。ミニバッファとエコー領域に出す文を、Emacs と同じ英語のままにするため、アプリも起動のときに変えない。日本語で出すときは、初期設定ファイルに `(set! message-language "ja")` と書く。
- Rust が出す失敗は、コマンドが失敗してエコー領域に出すとき (`CommandLoop::finish`) に、`message-language` の言語で訳す。`tools/po/update.py` は、`core/src/error.rs` の種類の説明 (`End of buffer` など) と、`core/src/` の静的な `Err("...")` と `Error::plain("...")` の文を集める。ただし、先頭が小文字の文 (関数や変数の名前で始まる文) と、`expects` を含む文 (Scheme の手続きの使い方の誤り) は集めない。
- 値を埋め込んだ後の文 (`No such buffer: foo.txt`) は、`%s` を含む書式の一覧 (`core/build.rs` が、PO から `ja.fmt` として作る) と照らして訳す。`tools/po/update.py` は、`Err(format!("..."))` の `{...}` を `%s` に変えて集める。
- 訳すのは、文全体か、コロンの前の説明だけ (`Wrong type argument: stringp, 3` の `Wrong type argument`)。値を埋め込んだ文の、値の部分は訳さない。
- 問い (`read-string`、`read-file-name`、`completing-read`、`read-key` のプロンプト) も、同じ表で訳す。`y-or-n-p`、`yes-or-no-p`、`read-number` は、問いの文と、`(y or n)` などの後ろの部分を、別々に訳して組み立てる。
- Lisp で文を組み立てるときは、手続き `translate-message` で先に訳す。`message`、`error`、`user-error` と問いは、最初の引数を自分で訳すので、使わなくてよい。
- `message` などの書式は、`(message "...%d..." n)` のように、文字列のリテラルで渡す。`(message (format ...))` の形は、訳せない。
- 単数と複数は、`(message (if (= n 1) "1 件" "n 件") n)` のように、文全体を `if` で選ぶ。`update.py` は、この形の両方の文を集める。
- 条件で書式を選ぶ `if` (入れ子も) と `cond` の枝も、すべて集める。名詞や動詞を渡して組み立てる関数 (`dired--mark-if`、`dired--transfer`、`modes--command`) の、文字列の引数も集めて、`translate-message` で訳す。
- 部品をつなぐ文と、Org の状態名は、訳さない。

## 言語を足す

例えばフランス語 (`fr`) を足すとき。

1. `po/rseditor.pot` を `po/fr.po` に写す。始めの `#` の行 (説明) をフランス語の訳のものに書き換え、ヘッダの `msgstr` に `"Language: fr\n"` の行を足す (`po/ja.po` のヘッダと同じ形)。
2. `npm run po:update` を実行する (`po/*.po` は全て作り直す)。
3. `core/build.rs` の `LANGUAGES` に `"fr"` を、`core/src/scheme/po.rs` の `LANGUAGES` に `("fr", include_bytes!(concat!(env!("OUT_DIR"), "/fr.mo")))` を足す。
4. `msgstr` を訳し、上の「4. 確かめる」をする。

## どの言語を出すか

- 変数 `help-language` の言語の訳を出します。既定は、環境変数から決めます。POSIX と同じく、`LC_ALL`、`LC_MESSAGES`、`LANG` のうち、空でない最初の値を使います (`ja_JP.UTF-8` なら `ja`。値が無いか、`C` か `POSIX` なら `en`)。画面の文字列 (`src/lib/i18n.ts`) は、バックエンドのコマンド `ui_language` が返す言語を使います。環境変数は同じ順で調べ、どれも無ければ OS の表示言語を使います (Windows では、環境変数が無いのが普通です)。
- 初期設定ファイル (`~/.rseditor`) に `(set! help-language "en")` と書けば、いつも英語です。
- 訳の無い言語や、訳の無い項目は、英語の docstring を出します。

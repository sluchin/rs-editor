# C / C++ のシンタックスハイライト 設計方針

状態: 段階 1 (C の字句)、段階 2 (C++)、段階 3 (宣言の名前)、段階 4 (再解析の効率化。全ての言語) を実装済み。

## 1. 目的と範囲

- C と C++ のソースに、色を付けます。Tauri の画面と ncurses の TUI の**両方**で同じ結果にします。
- そのため、字句の解析は、核 (`core/`、Rust) に置きます。画面の TypeScript に置くと、TUI で使えないためです。
- 手本は Emacs 30 の `c-mode` / `c++-mode` の font-lock です。Emacs の既定は `font-lock-maximum-decoration` が `t` (最も詳しい段階) です。
- 言語ごとの違いは、データ (`LanguageSpec`、3.1) にして、言語を足せる形にします。
- 範囲外: 字下げ (`c-indent`)、構文木。C と C++ 以外の言語は、3.4 (Lisp)、3.5 (Rust)、3.6 (TypeScript) にあります。

### 段階

| 段階 | 内容 |
| :--- | :--- |
| 1 | C の字句 (コメント、文字列、文字、プリプロセッサ、キーワード、型、定数)。Tauri と TUI に色を出す。Emacs と比べる |
| 2 | C++ (キーワードと型の表、raw 文字列 `R"x(...)x"`) |
| 3 | 宣言の名前 (関数の名前、変数の名前、型の名前。3.2 を参照) |
| 4 | 再解析の範囲を絞る効率化 (3.11) |

## 2. 現状

- 色は、核の `core/src/highlight/` が字句に分けて付けます。言語は C、C++、Rust、TypeScript、Scheme、Emacs Lisp です。Tauri と TUI の両方に、同じ色が付きます。
- TUI (`tui/src/ncurses_screen.rs`) は、字句の種類ごとに ncurses の色の対を作ります (8 色と 256 色。5 章)。`highlight-regexp` で強調した所は、下線 (`A_UNDERLINE`) を引きます。
- メジャーモードの判定は核の 1 か所です。
  - `lisp/files.scm` の `auto-mode-alist` と `set-auto-mode` が、ファイルの名前と、1 行目の `-*- mode: NAME -*-` から、バッファの方言 (`Dialect`。Fundamental、Elisp、Scheme) と、`major-mode` の名前を決めます。方言は、構文表 (`core/src/syntax.rs`)、字下げ、段落の区切りに使います。
  - `core/src/mode.rs` の `Buffer::mode_info` が、モードラインの名前と、括弧の読み方 (`scheme` / `elisp` / なし)、字下げのタブとタブの幅 (ファイルの変数 `indent-tabs-mode` `tab-width`) を返します。Tauri の画面は `BufferFrame.mode` で受け取り、TUI のモードラインも同じ名前を使います。
  - 画面には、モードを決める処理を置きません。

## 3. 方針の中心: 核が「範囲と種類」を返す

核は色を知りません。「本文の、どこからどこまでが、どの種類か」だけを返します。色への割り当ては各フロントが行います。

```rust
/// 字句の種類 (Emacs の font-lock の face に対応する).
pub enum TokenKind {
    Comment,          // font-lock-comment-face
    CommentDelimiter, // font-lock-comment-delimiter-face (隣の空白 1 つを含む)
    DocComment,       // font-lock-doc-face ("/** ... */" の全体)
    String,           // font-lock-string-face (文字列, 文字定数, #include の <...>, #error の本文)
    Keyword,          // font-lock-keyword-face (if, return, static, struct, typedef ...)
    Type,             // font-lock-type-face (int, void ... 組み込みの型)
    Constant,         // font-lock-constant-face (NULL, true, false)
    Preprocessor,     // font-lock-preprocessor-face (行頭の空白から "#include" まで)
    Number,           // 字句としては返すが, 色は既定で付けない (3.2)
    FunctionName,     // font-lock-function-name-face (宣言と定義の関数, 関数ポインタ, 関数のような #define)
    VariableName,     // font-lock-variable-name-face (宣言の変数, 引数, メンバー, 列挙子, #define)
}

/// 本文の範囲 (文字 (char) の位置. `end` は含まない).
pub struct Span { pub start: usize, pub end: usize, pub kind: TokenKind }

/// 本文の全体を字句に分ける (始まりの順. 重ならない. 色の付かない文字は含まない).
pub fn tokenize(language: Language, text: &str) -> Vec<Span>;
```

### 3.1 解析の方式: 本文を 1 回で読む字句解析器

- 正規表現ではなく、手書きの字句解析器 (`core/src/highlight/mod.rs`) にします。ブロックコメント `/* */`、行の継続 (`\` で終わる行。`//` コメント、文字列、プリプロセッサの行が続く) が、行をまたぐためです。行ごとの正規表現では扱えません。
- 本文の先頭から終わりまでを、1 回の走査で読みます。状態 (指示の行の中か、行の始まりか) は、走査の変数で持ちます。
- バッファ (`Buffer::token_spans`) は、結果を本文の版 (`version`) と言語で覚えます。本文を書き換えるまでは同じ結果を使い回します。書き換えると、次の要求で読み直します (C と C++ は、変わった所より手前を読み直さない。段階 4、3.11)。
- 画面には、字句が前に送ったものと変わったときだけ送ります (`core/src/frame.rs`)。カーソルの移動などでは、位置の変換も送り直しもしません。
- 言語ごとの違い (キーワード、型、定数の表) は、データ (`LanguageSpec`、`core/src/highlight/lang.rs`) にして、字句解析器は 1 つにします。表は、Emacs の `c-keywords-regexp`、`c-primitive-type-key`、`c-constant-key` から取りました。
- `Buffer::line_token_spans(line)` は、行の中の位置に切った範囲を返します (TUI が使います)。

### 3.2 Emacs に合わせる点

Emacs 30.2 の `c-mode` で、`font-lock-ensure` の結果を確かめた点です。

- 数値 (`0x1F`、`0`) と、関数の呼び出し (`foo()`) には、色が付きません。`Number` は字句としては返しますが、既定では色を付けません。
- 大文字の名前 (`MAX_LEN`) は、定数の色になりません。`#define MAX_LEN` の名前は、変数の名前の色 (`font-lock-variable-name-face`) です。使う側の `MAX_LEN` には色が付きません。
- 宣言の名前には色が付きます。`int count` の `count`、`struct point { int x; }` の `x` は変数の名前の色、`int main(void)` の `main` は関数の名前の色、`struct point` の `point` と `typedef ... point_t` の `point_t` と `size_t n` の `size_t` は型の色です。これは cc-mode の宣言の推測 (`c-font-lock-declarations`) によるもので、字句だけでは決まりません。段階 3 で扱います (3.3)。
- コメントの区切り: `/*` は、続く `*` (最後の `*` が `*/` の一部なら除く) と空白まで。`*/` は、前の空白から (終わりの `*` は 1 つだけ)。`//` は続く `/` と空白まで。本文が空 (空白だけ、`/**/`、`/*****/`) なら、全体が区切りです。
- ドキュメントのコメント: `/**` の次が `/` と `*` 以外なら、区切りも含めた全体が `font-lock-doc-face` です。
- プリプロセッサ: 行頭の空白から、指示の名前まで (行頭に空白がある `#` から `include` まで) が `font-lock-preprocessor-face` です。`#include <...>` の `<...>` と、`#error` と `#warning` の本文は、文字列の色です。`#if` と `#elif` の行の `defined` は、指示の色で、`_` で区切った部分にも付きます (`__off64_t_defined` の終わりの `defined`)。
- 閉じない文字列は、始まりの引用符が警告の色で、本文だけが文字列の色です。
- 比べ方: `emacs -Q --batch` で、`c-mode` の `font-lock-ensure` を実行して、各文字の face を範囲にして、rs-editor の `token-spans` と比べます (`tests/c-highlight/`。`npm run test:c-highlight`)。宣言の名前の色 (関数、変数、型、ラベル) も比べます。ただし、ファイルの名前に `lexical` が付くケースは、C++ の宣言の名前を扱わない構文 (テンプレート、名前空間、クラスなど) を含むため、字句だけで決まる種類 (コメント、文字列、キーワード、プリプロセッサ) に絞ります。範囲の前後の改行は含めません。
- C++ の生の文字列 `R"x(...)x"` (`R` `LR` `uR` `UR` `u8R` の接頭辞): 色が付くのは `(` から `)` までで、引用符と区切りの `x` は付きません。区切りの書き方が正しくなければ (空白、括弧、`\`、引用符を含む、または 16 文字より長い)、普通の文字列です。閉じなければ、`(` の次から本文の終わりまでが文字列です。
- C++ の数値の区切り (`1'000'000`) は、数値の一部で文字定数ではありません。
- キーワードと型の表は、Emacs の `c-keywords-regexp`、`c-primitive-type-key`、`c-constant-key` (`c-mode` で読んだ値) から取っています。

### 3.3 宣言の名前 (段階 3)

- 字句解析器は、本文を読むときに、コードの字句 (語、数値と文字列、記号 1 文字。コメントとプリプロセッサの行は除く) の並びも覚えます。`core/src/highlight/decl.rs` が、この並びを文の始まりから読み、宣言の名前に色を付けます。結果の範囲は、字句の範囲と合わせて始まりの順に並べます。名前は、キーワードでない語だけなので、字句の範囲とは重なりません。
- 文の始まりは、本文の先頭と、`;` `{` `}` `else` `do` の次、`for (` の次、`case ...:` と `default:` の次です。文の始まりから、宣言として読めるかを試し、読めなければ式として読み飛ばします (読み取った名前は捨てます)。
- 宣言は、型と、`,` で区切った宣言子です。
  - 型: 前に付く語 (`static` `const` `typedef` など)、組み込みの型、`struct` `union` `enum` (`class`) の名前と本体、`typeof(...)`、`__attribute__((...))`、型の名前。型の名前は、後ろが名前か `*` `&` のときだけ型の色にします (`foo(x)` や `x = y` は宣言ではありません)。`auto` は型の代わりです。
  - 宣言子: `*` の後ろの名前、`[...]`、ビットフィールド `: 幅`、`= 初期値` (括弧の外の `,` か `;` まで読み飛ばす)、関数の宣言子 `名前(引数)`、関数ポインタ `(*名前)(引数)`。名前は、`typedef` なら型の色、後ろが `(` なら関数の名前の色 (関数ポインタも)、それ以外は変数の名前の色です。
  - 引数: 型と名前を読めた引数に色を付けます。名前の無い引数は型だけです。`...` は読み飛ばします。
  - 列挙子は変数の名前の色です。
- ラベル (`名前:`) と `goto 名前` の名前は、定数の色です。
- `#define` の名前は、変数の名前の色、名前の直後に `(` があれば (関数のような形) 関数の名前の色で、引数の名前は変数の名前の色です。`#undef` など、ほかの指示の名前には色を付けません。
- Emacs に合わせた癖: `_Complex` と `_Imaginary` が付く宣言には、色を付けません。
- C++ では、さらに次の形を読みます (Emacs の `c++-mode` と比べて確かめた形です)。
  - 修飾した名前 `std::string`: `::` の前の名前は定数の色、最後の名前は、型、変数、関数の名前の色です。テンプレートの引数 `vector<int>` は、`::` の前の名前と、`<` が続く名前だけに色を付けます (`Foo<Bar>` の `Bar` には付けません)。
  - `namespace` の名前は定数の色、`using 名前 = 型;` の名前は型の色です。
  - `enum class E : int { ... }` と、クラスの継承 `class D : public B` の名前は、型の色です。
  - コンストラクタとデストラクタ (クラスの本体の中の、型の無い `D(int x)` と `~D()`)、クラスの外の定義 `D::D()` `D::~D()` `void D::f()`、初期化子の並び `: v(x)`、`= default` `= 0`。
  - `template <typename T, int N>` の仮引数 (`T` は型の色、`N` は変数の名前の色)。
  - 範囲 `for (auto x : v)` の `x`。
  - 演算子の関数: クラスの中の `V operator+(...)` は、演算子の記号 (`+` `==` `()` `[]` `<<`) が関数の名前の色です。クラスの外の `V::operator+` は、`::` の前の名前だけに色が付きます (Emacs と同じ)。
  - `typename T::value_type x` (`T` は定数の色、`value_type` は型の色)。
  - 配列へのポインタと参照 `int (*p)[4]` `int (&r)[4]` の名前は、変数の名前の色です (関数ポインタ `(*f)(int)` は、関数の名前の色)。
  - `if` `while` `switch` の条件の中の宣言 `if (auto it = m.find(k); ...)`。変数に初期値が付く形だけです。
- 扱わない形: ファイルの先頭の、型の無い関数の呼び出し (`MODULE_LICENSE("GPL");`) は、Emacs も色を付けないので同じです。変換演算子 `operator bool()` と、`operator new` の名前は読みません。

### 3.4 Scheme と Emacs Lisp

- `core/src/highlight/lisp.rs` が、行ごとに、字句を 1 つずつ読みます (状態は行をまたいで覚えます。字句は行をまたぎません)。`tokenize(Language::Scheme | Language::Elisp, text)` が呼びます。C と C++ の字句の表 (`LanguageSpec`) は使わないので、`Language::spec()` は `None` を返します。
- 色を付けるのは、Emacs の `scheme-font-lock-keywords-2` と `lisp-el-font-lock-keywords-2` と同じ所です: コメント、文字列、`(` の直後の特別な形 (`define`、`defun`、`if` など)、特別な形で定義する名前 (関数、変数、型)、`:key` などの印。`car` などの関数と、数には付けません。Emacs Lisp では、文字列の中の正規表現のグループ (`\\(`)、キーの名前 (`\\[command]`)、要らない `\`、`` `name' ``、閉じた括弧の後ろに続く引数 (見落としやすい。警告の色) にも、付けます。
- 種類は、C と同じ `TokenKind` に、`Builtin` (`:key`)、`Warning`、`RegexpGroup` を加えたものです。コメントの区切り (`;`) は、コメントと同じ種類です (色が同じ)。
- 言語は、構文の方言 (`Buffer::dialect`) で決まります (`emacs-lisp-mode` は Emacs Lisp、`scheme-mode` は Scheme)。`*scratch*` の `lisp-interaction-mode` は、Scheme を評価するので、Scheme です (モード名から決め、コマンドは方言も Scheme にします)。
- 比べ方: `tests/lisp-highlight/` (`npm run test:lisp-highlight`)。`emacs -Q --batch` で、`scheme-mode` と `emacs-lisp-mode` の `font-lock-ensure` を実行し、`token-spans` と比べます。範囲は行をまたがず、色を付けない文字と改行は含みません。
- Lisp の色付けは核だけで行います (画面には、Lisp の字句解析器を置きません)。
- 再解析の効率化 (段階 4、3.11 と同じ考え方) にも対応します。行ごとに状態 (`State`) を覚えるので、各行の始まりで、その時点の状態を記録しておき (`checkpoints`)、書き換えた所より前で、一番後ろの記録から読み直します (`lisp::Incremental`、`lisp::tokenize_incremental`)。`pending`、`line_depth`、`hidden_arg` は、どの行でも始まりで必ず初期値に戻るので、記録に残す値によらず、正しく再開できます。

### 3.5 Rust

- `core/src/highlight/rust.rs` が、rust-lang/rust-mode (`rust-font-lock-keywords`) と同じ並びの正規表現 (`regex` クレート) を、同じ順に当てます。文字ごとに種類を持ち、先に付いた色は上書きしません (Emacs の `override` が `nil`: 範囲に 1 文字でも色が付いていれば、全体を付けない。`keep`: 色の無い文字にだけ付ける)。`Language::spec()` は `None` です。
- コメント、文字列、文字、生の文字列は、正規表現より先に読みます (rust-mode の構文表と `rust-syntax-propertize` に当たる)。入れ子のブロックコメント、`r#"..."#`、文字とライフタイム (`'a` と `'a'`) を区別します。`///` `//!` `/** */` は `DocComment` です。
- `Foo::` (型) と `foo::` (定数) は、後ろに `<` が続かないときだけ付けます (rust-mode の `rust-path-font-lock-matcher`)。
- 種類の対応 (rust-mode の face → 種類): `rust-unsafe` → `Warning`、`font-lock-preprocessor-face` (属性とマクロ) → `Preprocessor`、書式のマクロと `?` → `Builtin`、文字列の中の `{}` → `String`。
- 比べ方: `tests/rust-highlight/` (`RUST_MODE_DIR=<rust-mode の clone> npm run test:rust-highlight`)。rust-mode は Emacs の組み込みではないので、clone を `-L` で読みます。
- 扱わない形: rust-mode の `rust-string-interpolation` の斜体 (種類は文字列と同じ)、`rust-ampersand-face` (既定の色)。
- 再解析の効率化 (段階 4、3.11) は、構文 (コメント、文字列、文字、生の文字列) だけに対応します。規則は、属性 `#[...]` (`]` までの間)、書式のマクロと `write!`・`writeln!` の呼び出し (開き括弧までの間) が、改行をまたいで当たりうるので、増分では毎回、本文の全体に当て直します。行の終わりの `'` は、次の行の始めの文字を見て、文字 (`'\n'`) かどうかを決めます。そのため、再開できる位置ごとに、そこまでに読んで確かめた一番先の位置 (`reach`) も覚えます (HTML (3.10) と同じ)。

### 3.6 TypeScript

- `core/src/highlight/typescript.rs` が、emacs-typescript/typescript-mode (`typescript--font-lock-keywords-4`) の規則を、同じ順に当てます。Rust (3.5) と同じ `paint.rs` (文字ごとの種類。`nil` / `keep` / `t` の上書きの決まり) を使います。`Language::spec()` は `None` です。
- 構文を先に読みます: `//` と `/* */` (入れ子にしない)、`'` `"` `` ` `` の文字列 (行をまたぐ)、正規表現のリテラル `/.../` (`typescript-syntax-propertize` と同じ見分け方: `=([{,:;|&!` と `return` の後ろ、行の始め)、先頭の `#!`。
- 括弧を読む規則も移しました: `const` `let` `var` の名前 (`{a: b}` と `[a, b]` の分割代入を含む。探すのは行の終わりまで)、`function` とメソッドとアロー関数の引数、ジェネリクス `Foo<T>` の型、`{ class: 1 }` のキーのキーワードの色を消す規則。Emacs が、行の終わりまでしか探さない所は、同じにしています。
- 種類は、`DocTag` `DocType` `DocValue` を足しました (JSDoc の `@param` `{string}` と名前。typescript-mode の `typescript-jsdoc-tag` `-type` `-value`。色は固定: SlateGray, SteelBlue, gold4)。`/**` のコメントの中だけです。
- typedoc の `` (`+).*?\1 `` (後方参照) は、正規表現を使わず、同じ順に手で探します (`typescript.rs` の `backquoted`。理由は 3.8 と同じ)。
- 比べ方: `tests/ts-highlight/` (`TS_MODE_DIR=<typescript-mode の clone> npm run test:ts-highlight`)。Emacs の結果は `tests/ts-highlight/expected/` に入れてあり (`run.sh -u` で書き直す)、`core/tests/test_highlight_typescript.rs` が、Emacs が無くても比べる。
- 扱わない形: `class` の framework の宣言 (Dojo, ExtJS, Prototype。typescript-mode の `typescript-enabled-frameworks`)。Emacs が `scan-error` で止まる入力 (閉じ括弧だけがあるアロー関数など) は、引数を探すのをやめるだけです。
- `.js` と `.jsx` は含めません。Emacs は、これらを組み込みの `js-mode` で開き、font-lock の規則が違うためです (`.ts` `.tsx` `.mts` `.cts` だけが `typescript-mode`)。`js-mode` は 3.8 です。
- 再解析の効率化 (段階 4、3.11) は、構文 (コメント、文字列、正規表現のリテラル) だけに対応します (JavaScript (3.8) と同じ考え方。構文の文字ごとの種類と、コメント・文字列の終わりも、増分の結果として覚える)。括弧を読む規則は、行の終わりまでしか探さないものが多いものの、`{...}` の対応や、ジェネリクスの `<...>` など、改行をまたいで当たりうる形も残るので、増分では毎回、本文の全体に当て直します。

### 3.7 設定ファイル (conf-unix-mode と conf-toml-mode)

- `core/src/highlight/conf.rs` が、Emacs の `conf-mode.el` の font-lock (`conf-font-lock-keywords` と `conf-toml-font-lock-keywords`) の規則を、同じ順に当てます。
- 構文を先に読みます: `#` から行末まではコメント、`"` と `'` は文字列 (行をまたぐ。`\` は次の 1 文字を飛ばす。閉じなければ、本文の終わりまで)。
- `conf-unix-mode` の規則は 3 つです: `[section]` の名前 (型)、`name = ...` の名前 (変数名) と `name[index] = ...` の添え字 (定数)、`name {` の名前 (型。先の色を上書きする)。
- `conf-toml-mode` の規則は 3 つです: `[section]` と `[[section]]` の名前 (型。上書きする)、`name = ...` の名前と添え字 (conf-unix-mode と同じ)、`false` と `true` (キーワード)。
- TOML の `[section]` は、`conf-toml-recognize-section` と同じです。最後の `[` に対応する括弧 (`forward-list`。コメントを飛ばし、文字列の中は数えず、括弧の種類は見比べない) の中が名前です。閉じていなければ、行末までです。名前に `,` があれば配列と見なして、Emacs と同じく、そこで探すのをやめます (後ろの section には、色を付けません)。
- `false` と `true` の正規表現 `\_<false\|true\_>` は、`\_<false` と `true\_>` の選択なので、`falsey` の `false` と、`untrue` の `true` にも色が付きます。
- `.toml` と `Cargo.lock` は `conf-toml-mode`、`.gitmodules` と `.gitconfig` は `conf-unix-mode` です。Emacs の `-Q` は、`.gitmodules` と `Cargo.lock` を `fundamental-mode` で開きますが (`.gitconfig` は `conf-mode` で開き、中身から `conf-unix-mode` に決まる)、ここでは色を付けます。
- 比べ方: `tests/conf-highlight/` (`npm run test:conf-highlight`)。Emacs の結果は `tests/conf-highlight/expected/` に入れてあり (`run.sh -u` で作り直す)、`core/tests/test_highlight_conf.rs` が、Emacs 無しで比べます。
- 扱わないもの: `conf-mode` が内容から選ぶ、ほかの方言 (`conf-space-mode`、`conf-colon-mode`、`conf-javaprop-mode`、`conf-windows-mode`、`conf-ppd-mode`、`conf-xdefaults-mode`)。
- 再解析の効率化 (段階 4、3.11) にも対応します。構文 (コメントと文字列) は、行の始まりで安全に再開できる位置を覚え、増分で読み直します (`conf::Incremental`)。1 行の中だけで決まる規則は、`conf-unix-mode` ならそのまま増分にできます。`conf-toml-mode` では覚えられません。`[section]` の規則 (`toml_sections`) が先に当たり、`name = ...` と `false`・`true` の `Fill::Whole` の結果が、その塗り方に左右されるためです (この塗り方は、本文の離れた所の書き換えでも変わりうる)。行をまたぐ規則 (`name {`、`[section]`) と、それに左右される規則は、増分でも毎回、本文の全体を読み直します。

### 3.8 JavaScript と JSON (js-mode と js-json-mode)

- `core/src/highlight/js.rs` が、Emacs 30 の `js.el` の font-lock (`js--font-lock-keywords-3`) の規則を、同じ順に当てます。`paint.rs` は、Rust と TypeScript と共通です。`Language::spec()` は `None` です。
- 構文を先に読みます: `//` と `/* */` (`/**` で始まるものはドキュメントのコメント)、`'` `"` `` ` `` の文字列、先頭の `#!` (コメント)、正規表現のリテラル (`js-syntax-propertize` と同じ見分け方: `=([{,:;|&!` と `return` の後ろ、行の始め)。
- 規則の並び: `#define` などの前処理の指示 (`cpp-font-lock-keywords`)、`import`、`function` の見出し、キーワード、組み込みの型、定数、`.prototype`、`const` `let` `var` の変数名 (分割代入を含む。探すのは行の終わりまで)、`new` と `instanceof` の型、`function` の引数 (後の同じ行の `function` は、行の終わりから先を探す Emacs の動きと同じ)、前の行から続く引数。
- `js-json-mode` は、同じ規則を使います。違うのは、正規表現のリテラルと `#!` を読まないことだけです (`syntax-propertize-function` が `ignore`)。
- 正規表現は regex クレートで当てます。Emacs の記号の境目 (`\_<` と `\_>`) は、正規表現の外で確かめます (`js.rs` の `Sym`)。境目の無い正規表現で探し、見つけた後で前と後ろの文字を確かめ、外れたら 1 文字先から探し直します。語の並びは、長い語から並べます (`in` が `instanceof` の頭に当たって外れ、`instanceof` を見逃さないため)。fancy-regex の後読みと先読みで書くと、本文を 1 文字ずつ試すので遅く、大きな本文 (JSON は 9 万文字ほど、JavaScript は 30 万文字ほど) では、バックトラックの上限を超えて止まらなくなります。
- 比べ方: `tests/js-highlight/` (`npm run test:js-highlight`)。Emacs の結果は `tests/js-highlight/expected/` に入れてあり (`run.sh -u` で作り直す)、`core/tests/test_highlight_js.rs` が、Emacs 無しで比べます。
- `.js` `.jsx` `.mjs` `.cjs` は `js-mode`、`.json` は `js-json-mode` です (`.jsx` と `.mjs` と `.cjs` は、Emacs の `-Q` では `js-mode` ではありません)。
- 扱わないもの: JSX、class の framework の宣言 (Dojo、ExtJS など。`js--class-styles`)。
- 再解析の効率化 (段階 4、3.11) は、構文 (コメント、文字列、正規表現のリテラル) だけに対応します。正規表現のリテラルの判定 (`regex_starts`) は、手前の空白とコメントを飛ばした字句を見ます。そのため、構文の文字ごとの種類 (`class`) と、コメント・文字列の終わり (`run_end`) も、増分の結果として覚えます。規則は、改行をまたいで当たりうる (`#define` の引数、複数行の引数など) ので、増分では毎回、本文の全体に当て直します。

### 3.9 CSS (css-mode)

- `core/src/highlight/css.rs` が、Emacs 30 の `css-mode.el` の font-lock (`css--font-lock-keywords`) の規則を、同じ順に当てます。大文字と小文字は区別しません (`css-font-lock-defaults` の 3 つ目が `t`)。
- 構文を先に読みます: `/* */` (コメント)、`"` と `'` の文字列 (行をまたぐ。`\` は次の 1 文字を飛ばす)、`url(...)` (引用符の無い URL は、`(` から `)` までが文字列。`css-syntax-propertize-function`)。
- 規則の並び: `!important` と `@規則` (builtin)、セレクタ (function-name。`keep` なので、色の付いていない文字にだけ付ける。複数行のセレクタと、疑似クラス・疑似要素を含む)、`--変数` (variable-name)、プロパティ (keyword)、`url(...)` の括弧 (色を消す)。
- 正規表現は regex クレートで当てます。`--変数` の前の文字 (`[\p{Alphabetic}\p{N}_\-@#.|]` でないこと) は、後読みを使わず、正規表現の外で確かめます (`Css::variables`。理由は 3.8 と同じ)。
- 比べ方: `tests/css-highlight/` (`npm run test:css-highlight`)。Emacs の結果は `tests/css-highlight/expected/` に入れてあり (`run.sh -u` で作り直す)、`core/tests/test_highlight_css.rs` が、Emacs 無しで比べます。
- 扱わないもの: `css-fontify-colors` (`#ff0000` などの色を、その色の背景にする)、`-webkit-` などの独自のプロパティの斜体、SCSS と LESS。
- 再解析の効率化 (段階 4、3.11) は、構文 (コメントと文字列) だけに対応します。規則は、ほとんどが改行をまたいで当たりうる (`!important` の `!` と `important` の間、セレクタの `,` やブレースの前など。正規表現の空白の決まりに改行を含む) ので、増分では毎回、本文の全体に当て直します。`url(` も、`(` と `)` の間の改行を許します。そのため、当たらなかった `url(` も含めて、正規表現が読みうる一番先の位置 (`reach`) を覚えます (HTML (3.10) と同じ)。

### 3.10 HTML (mhtml-mode)

- `core/src/highlight/html.rs` が、Emacs 30 の `mhtml-mode` と同じく、本文を HTML の部分と、`<script>` の中 (JavaScript。3.8) と、`<style>` の中 (CSS。3.9) に分けて、それぞれの font-lock を当てます。
- HTML の部分は、`sgml-mode.el` の `sgml-font-lock-keywords-2` の規則です: `<!DOCTYPE` (keyword)、タグの名前 (function-name。`svg:rect` の `svg` は builtin)、属性の名前 (variable-name)、`&amp;` などの実体 (variable-name)。コメント `<!-- -->` と、タグの中の `"` と `'` の文字列は、構文で先に決めます。タグの外の引用符は、文字列にしません (`sgml-font-lock-syntactic-face`)。
- `<script ...>` と `<style ...>` は、開始タグが 1 行で閉じているときだけ、中身を JavaScript と CSS にします (`mhtml--syntax-propertize` の `<script.*?>`)。中身は、最初の `</script>` と `</style>` までです。
- Emacs は、言語ごとの部分を、行の単位で塗ります (`mhtml--submode-fontify-region`。部分の終わりを、次の行の始めまで広げる)。そのため、開始タグと同じ行の中身と、閉じタグと同じ行の残りは、前の部分の言語で塗ります (`<script>var a = 1;</script>` の 1 行は、全て HTML の規則だけ)。ここも、同じ順に塗ります。
- 比べ方: `tests/html-highlight/` (`npm run test:html-highlight`)。Emacs の結果は `tests/html-highlight/expected/` に入れてあり (`run.sh -u` で作り直す)、`core/tests/test_highlight_html.rs` が、Emacs 無しで比べます。
- 扱わないもの: `<h1>` や `<b>` などの中の文字の、太字と斜体と下線 (`sgml-tag-face-alist`。色ではない)、`<script>` の JavaScript の文字列が、閉じタグを越えて続く入力 (Emacs は、その後の引用符の組をずらす)。
- 再解析の効率化 (段階 4、3.11) は、構文 (コメント、タグの中の文字列、`<script>` と `<style>` の範囲) だけに対応します。コメントと、`<script>`・`<style>` の閉じタグは、ずっと先まで探すことがあります。そのため、再開できる位置ごとに、そこまでに探して確かめた一番先の位置 (`Html::reach`) も覚えます (`decl.rs` の `reach` と同じ考え方)。この位置が書き換えた位置より先なら、そこからは再開しません。再開するときは、再開する位置で覚えた `reach` から続けます (閉じタグの行から再開しても、その閉じタグを確かめたことを失わないため)。タグの深さ (`depth`) も、行の始まりごとに覚えて、正しい深さから再開します。言語ごとの部分への塗り分けと、タグ・属性などの規則は、本文の全体に塗るたびに読み直します。

### 3.11 再解析の効率化 (段階 4)

本文を書き換えても、変わった所より手前は読み直さない (`core/src/highlight/mod.rs` の `Incremental`、`Buffer::token_spans`)。対応済みは C、C++、Scheme、Emacs Lisp、設定ファイル (3.7)、CSS (3.9)、Rust (3.5)、JavaScript と JSON (3.8)、TypeScript (3.6)、HTML (3.10)。全ての言語に対応済み。`Incremental` は言語ごとに形が違う列挙型 (`CState`、`lisp::Incremental`、`conf::Incremental`) で、対応していない言語は `None`。

- `core/src/highlight/paint.rs` の `Painter::resumed` は、正規表現の規則を当てる言語 (3.5 以降) が共通して使う仕組み。新しい本文の `Painter` を作り、`resume` より手前の色だけ、前回の結果からそのまま写す。行をまたぐ規則 (3.7 の TOML の `[section]` など) は、そのままでは増分にできないので、言語ごとに見きわめが要る (3.7 を参照)。

- 字句解析器 (`Lexer::run`) は、プリプロセッサの指示が `\` で続いていない、素の改行の直後を、安全に再開できる行の始まりとして覚える (`safe_restarts`)。ブロックコメントと生の文字列は、1 回の呼び出しで終わりまで読むので、その途中の行は含まれない。
- 本文を書き換えた、一番手前の文字の位置 (`Buffer::token_dirty_from`。複数回書き換えても、一番手前を覚える) より前で、一番後ろの `safe_restarts` から、字句解析器を読み直す。それより前の字句の範囲とコードの字句 (`Tok`) は、前回の結果から複製せずに動かして使う (削る分だけ捨てる)。
- 宣言の名前 (`decl::Parser::scan`) も、同じ考え方で増分にする。一番外側の呼び出し (`top_level`。`struct` と `class` の本体は、別の呼び出しなので含めない) が、文の始まり (`depth` が 0 で、`case` の途中でない所) を、再開できるトークンの位置として覚える (`decl::Incremental::restarts`)。
- 宣言かどうかの判定は、文の終わりより先を読むことがある (閉じない `(` は、対応する `)` まで読む)。そのため、再開できる位置ごとに、そこまでの判定が読んだ一番奥のトークンの位置も覚える (`reach`。字句を読む関数が、全て記録する)。字句が変わっていないトークンの位置より手前だけを読んだ位置から、読み直す。
- 字句が変わっていない所でも、その先のトークンが (間がコメントになったなどで) ずっと先になることがある。そのため、宣言の名前を使い回せる範囲は、次のトークンの位置と、字句解析器が本文の変わっていないと保証する位置の、小さいほうまでに留める。
- 字句ごとの語 (`words: Vec<String>`) も、前回の結果から複製せずに動かして使う (文字列の複製は、大きい本文では無視できない重さのため)。
- 測った結果 (リリースビルド、3.5 MB の C、4 万の宣言): 最初の全体の解析が約 80 ms。末尾への 1 文字の編集は 13 ms (ほとんどが、本文を `String` と `Vec<char>` にする分と、並べ替え)、真ん中への編集は約 40 ms。
- 増分の状態 (字句、範囲、行の始まり、語の文字列) は、バッファごとに持ち続ける。大きい本文では、そのぶんメモリを使う (3.5 MB の C で、数十 MB)。
- 比べ方: `core/tests/test_highlight_incremental.rs`。多くの編集の位置で、増分の結果が全体を読み直した結果と一致することを、疑似乱数による編集も含めて確かめる。

#### 見えている範囲だけに規則を当てる

- 正規表現の規則を当てる言語 (設定ファイル、CSS、Rust、JavaScript と JSON、TypeScript、HTML) は、ウィンドウが見せている範囲だけに規則を当てる (`tokenize_incremental` の `ranges`)。C、C++、Scheme、Emacs Lisp は、速いので、いつも全体に当てる (`Language::colors_by_ranges`)。
- 見えている範囲は、ウィンドウ (フレームの名前と番号) ごとに、バッファが覚える (`Buffer::show_range`)。画面のアプリと TUI は、描く前に、一番上の行と行の数から知らせる (`core/src/frame.rs` の `screen_rows`、`tui/src/render.rs`)。描く内容を作るとき、今はそのバッファを出していないウィンドウの範囲を忘れる (`Buffer::retain_shown`)。見えている範囲が無いバッファは、全体に当てる。
- 規則を当てる範囲は、見えている範囲を行の単位に広げ、前後に 20 行 (`RULE_MARGIN_LINES`) を足し、重なるものをまとめる。各言語は、その範囲の本文だけを 1 つの本文とみなして、全体のときと同じ規則の処理を動かす (`Painter::region`)。コメントと文字列の色は、全体を読んだ構文の結果を写しておくので、範囲の前から続くものも正しい。HTML の埋め込みの言語 (`<script>` と `<style>`) は、範囲と重なれば、部分の全体を読む。
- 範囲の外は、構文の色 (コメントと文字列など) だけになる。ただし、一度規則を当てた範囲の色は覚えておき (`Painted`)、スクロールしても残す。書き換えたときは、それより前の範囲はそのまま、後ろの範囲は長さの差だけずらして残し、書き換えに触れた範囲だけを捨てる。本文を読み直したら、全て捨てる。見えている範囲は、毎回当て直す。Emacs が、一度付けた色を文字と一緒に動かし、見えている所を塗り直すのと同じ形。
- 色の基準: 見えている範囲の色は、その範囲だけに規則を当てた色。改行をまたいで当たる規則が範囲の端にかかると、全体に当てた色と違うことがある (Emacs と同じ)。前後の 20 行は、これを減らすため。Lisp の `token-spans` は、見えている範囲によらず、全体に当てた結果を返す (`Buffer::token_spans_full`)。
- 測った結果 (リリースビルド、100 万文字ほどの本文の真ん中に 1 文字を書いたとき、見えている範囲は 3000 文字): JavaScript は 50 ms から 12 ms、TypeScript は 65 ms から 12 ms、CSS は 48 ms から 18 ms、HTML は 36 ms から 9 ms、Rust は 40 ms から 7 ms。残りは、本文の全体に比例する処理 (本文の `String` と文字の表を作る、前回の構文の結果を写す、字句の範囲にする)。
- 比べ方: `core/tests/test_highlight_ranges.rs` (範囲を全体にすれば全体の結果と同じこと、範囲の外は構文の色だけのこと、1 行で閉じる構文なら範囲の中が全体の結果と同じこと) と、`core/tests/test_buffer_token_ranges.rs` (見えている範囲、塗った範囲のずらし方、Lisp の全体の結果)。

## 4. 言語とモードの結び付け

- 方言 (`Dialect`) は、Lisp の構文表、字下げ、段落、コメントに使われていて、`Fundamental` でなければ Lisp として扱う箇所が多くあります。そのため、C は方言を増やさず、`text-mode` と同じく、方言は `Fundamental` のままで、`major-mode` の名前 (`Buffer::mode_name`) を `c-mode` にします。`Buffer::highlight_language()` が、この名前から言語を決めます。
- 核の `auto-mode-alist` (`lisp/files.scm`) に、`.c` と `.h` (`c-mode`)、`.cc` `.hh` `.cpp` `.hpp` `.cxx` `.hxx` `.c++` `.h++` `.ii` と、大文字の `.C` `.H` など (`c++-mode`) があります。コマンド `c-mode` と `c++-mode` は `lisp/simple.scm` にあります。Emacs は `.h` を内容で C か C++ に決めますが、ここでは C にします。
- Scheme からは、`(token-spans)` が、バッファの字句を `(始まり 終わり 種類)` の並びで返します (位置は 1 から。終わりは含まない)。比較の試験が使います。
- モードラインの名前 (`C`、`C++`) は、核の `mode_info` が決めます (画面と TUI で同じ)。`language` は `null` のままで、色は核の字句で付けます。
- 既存の `highlight-regexp` は、そのまま残します。ハイライトは、「字句の種類」の層と、「`highlight-regexp`」の層の 2 つです。後者が上に重なります (Emacs の hi-lock と同じ)。

## 5. フロントへの渡し方

### Tauri (画面)

- 核は、ウィンドウの見えている行 (`WindowFrame.rows` の `RowFrame`) だけを、描画に入れて送ります。字句は、行の中の範囲と種類 (`tokens`) で入れます。どの行のどの文字かは、TUI と同じく、折り返しと幅の広い文字を考えて決めます (`core/src/view.rs` の `window_rows`)。
- `highlight-regexp` の強調は `faces` (範囲と face の名前)、綴りの誤りの語は `underline` (範囲) で、字句とは別に送ります。どれも重なってよいためです。
- 送るのは見えている行だけなので、描画の大きさは、本文の長さによらず、窓の大きさで決まります。画面は、本文も字句の全体も持ちません。
- 画面 (`src/components/ScreenView.tsx`) は、種類を CSS のクラス `cm-tok-<種類>` にし、色は `src/styles/CodeEditor.css` で、既存の `--font-lock-*` の変数 (明るい / 暗い) から決めます。
- Scheme と Elisp も同じ仕組みです (3.4)。

### TUI (ncurses)

- 画面のマス (`tui/src/screen.rs` の `Cell`) に、字句の種類 (`token`) を持たせます。`tui/src/render.rs` が、`Buffer::line_token_spans` から、折り返しと幅の広い文字を考えて、マスごとの種類を決めます。
- 種類から色への表は、`tui/src/screen.rs` の `token_style` と `token_pair` の 1 か所です。ncurses の描画 (`tui/src/ncurses_screen.rs`) が、起動のときに `start_color` と `use_default_colors` と `init_pair` を呼び、マスごとに色の対を付けます。端末が色に対応していなければ (`has_colors` が偽)、色を付けません。`highlight-regexp` の下線は、そのままです。
- 色は、8 色の端末で、暗い背景の Emacs の font-lock の色に合わせます (コメントは黄、文字列とドキュメントと型は緑、キーワードはシアンの太字、定数はマゼンタ、プリプロセッサは青の太字)。256 色以上の端末では、Emacs の顔の色 (chocolate1、LightSalmon、Cyan1 など) に近い xterm の色を使います (太字は警告と正規表現のグループだけ)。

## 6. テストと 100% カバレッジ

- 核の字句解析器は、単体テストで、種類ごと、行をまたぐ場合ごとに確かめます (`core/tests/test_highlight_c.rs`)。宣言の名前は `core/tests/test_highlight_decl.rs` です。
- Emacs との比較は、`tests/c-highlight/cases/` の C のファイルを、Emacs と rs-editor の両方で処理して、範囲と種類を比べます。ケースは、コメントの区切りの全ての形、文字列と文字定数のエスケープ、行の継続、プリプロセッサ、キーワード、型、定数、日本語、改行のない終わり、空のファイルを含みます。
- Tauri の側は、核の `FrameBuilder` (`core/tests/test_frame.rs`、`test_frame_rows.rs`、`test_frame_tokens.rs`) と、画面 (`tests/frontend/`) を単体テストします。`test_frame_tokens.rs` は、疑似乱数の編集を続けて、覚えた字句を直しながら作った見えている行が、同じ本文から初めて作った見えている行と同じになることを確かめます。TUI の側は、マスの種類と、種類から色への表を単体テストします (`tui/tests/test_render.rs`)。ncurses の描画そのものは、端末が要るので自動のテストの対象外です。
- 100% の行カバレッジ (`npm run coverage:be`、`npm run coverage:fe`) を守ります。
- ja.po: 新しい公開コマンドと変数の docstring を、`npm run po:update` で足して、日本語に訳します。

## 7. 決定事項

1. **範囲**: 段階 1 は C だけ、段階 2 で C++ を足す。
2. **数値の色**: Emacs に合わせて既定は色なし。
3. **モード判定**: 核の `auto-mode-alist` と `mode_info` の 1 か所で決める (画面では判定しない)。
4. **TUI の色**: 8 色を既定にして、256 色以上の端末では Emacs に近い色を使う。

## 8. 実装の順序

1. 済: `core/src/highlight/` に `TokenKind`、`Span`、`LanguageSpec` と、C の字句解析器。単体テスト。
2. 済: `c-mode`、`auto-mode-alist`、`(token-spans)`。
3. 済: `tests/c-highlight/` の Emacs との比較の枠組みと、C のケース。
4. 済: `frame.rs` で、Tauri に出す (見えている行の字句。`ScreenView.tsx` が描く)。
5. 済: `tui/` で、ncurses の色を出す。
6. 済: C++ (`c++-mode`、キーワードと型の表、生の文字列、数値の区切り) と、比較のケース。
7. 済: 宣言の名前 (段階 3。`core/src/highlight/decl.rs`、`tests/c-highlight/cases/14-decls.c` と `15-cpp-decls.cpp`)。
8. 済: 再解析の効率化 (段階 4、3.11)。全ての言語で、構文 (コメントと文字列など) は、変わった所より手前は読み直さない。C と C++ は、宣言の名前も同じ形にした。正規表現の規則を当てる言語 (Rust 以降) は、規則が改行をまたいで当たりうるものが多いため、規則の当て直しは、まだ全体を読み直す。

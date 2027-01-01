#!/bin/bash
# docs/integration_test.md の試験に使うファイルを ~/work に作る.
# ~/work がもうあれば, 何もせずに終わる (作り直すときは, 先に自分で名前を変えるか消す).
set -eu
W=$HOME/work
R=$(cd "$(dirname "$0")/../.." && pwd)
[ -e "$W" ] && { echo "$W がもうあります. 何もしませんでした." >&2; exit 1; }
mkdir -p "$W"/{sub,src,code,web,ediff,lisp}
cd "$W"

# 2 章, 4.1 から 4.14 (`% g note` で a.txt だけに印が付くように, ほかのファイルに note と書かない)
printf 'note\n' > a.txt
printf 'one\ntwo\n' > b.txt
printf 'fn main() {}\nfn helper() {}\n' > src/main.rs
# IT-218 (約 10 MB)
seq 1 1500000 > big.txt
# IT-394, IT-395
seq 1 10000 > lines.txt
printf '0123456789%.0s' {1..500} > long.txt
echo >> long.txt
# IT-311
printf 'see ~/work/a.txt:2 here\n' > link.txt
# IT-331 から IT-334
printf 'Teh editer works\n' > typo.txt

# 4.12, 4.13, 4.26, 4.28 の Lisp
cat > lisp/a.scm <<'E'
#| outer #| (car 'inner) |# still a comment |#
(define it-389-a 1)
#;(car 'skipped)
(define it-389-b (+ it-389-a 1))
(message "a.scm loaded: %s" it-389-b)
E
cat > lisp/bad.scm <<'E'
;; IT-390: the error is on line 3
(define x 1)
(car 5)
E
cat > lisp/region.scm <<'E'
;; IT-142, IT-335, IT-392: a coment with a speling error
(define (square x)
  ;; multiply
  (* x x))

(define greeting "helo world")
E
printf '(a) b\n' > lisp/paredit.scm
cat > o.org <<'E'
* First
body one
** Child
body two
* Second
body three
E

# 4.5 (IT-191), 4.16
cat > m.md <<'E'
# Title

Some **strong**, *emphasis* and `code`, and a [link](https://example.com/).

## List

- one
- two

### Code

```rust
fn main() { println!("hi"); }
```

## Script

<script>alert(1)</script>
E
cat > d.adoc <<'E'
= Title

== Table

|===
|Name |Value

|a |1
|b |2
|===
E
cat > p.html <<'E'
<h1>Heading</h1>
<script>document.body.innerHTML = 'SCRIPT RAN'</script>
<p>paragraph</p>
E

# 4.17
cat > x.css <<'E'
/* comment */
@media (max-width: 600px) {
  .box > a:hover { color: #ff0000; margin: 10px; content: "str"; }
}
E
cat > x.html <<'E'
<!DOCTYPE html>
<html>
<head>
<style>
/* css */
body { color: red; }
</style>
<script>
// js
const n = 42; function f() { return "str"; }
</script>
</head>
<body class="main"><!-- comment --><p>text</p></body>
</html>
E
cat > x.js <<'E'
// comment
const answer = 42;
function greet(name) { return `hello ${name}` + "!"; }
E
printf '{\n  "name": "x",\n  "count": 3,\n  "ok": true,\n  "none": null\n}\n' > x.json
cat > x.toml <<'E'
# comment
[package]
name = "x"
version = "0.1.0"
numbers = [1, 2]
E
printf 'version = 4\n\n[[package]]\nname = "x"\nversion = "0.1.0"\n' > Cargo.lock
cat > x.ts <<'E'
// comment
interface User { name: string; age?: number }
export const f = (u: User): string => `${u.name}`;
E
cat > x.c <<'E'
#include <stdio.h>
/* comment */
static int add(int a, int b) { return a + b; }
int main(void) { printf("%d\n", add(1, 2)); return 0; }
E
cat > x.cc <<'E'
#include <string>
// comment
namespace demo {
template <typename T> class Box { public: T value; };
}
int main() { demo::Box<std::string> b{"str"}; return 0; }
E
cat > code/color.rs <<'E'
//! IT-242, IT-303, IT-312
#[derive(Debug)]
struct Point { x: i32 }

fn show(p: &Point) -> String {
    // comment
    format!("{}", p.x)
}
E
# IT-274. src/ には置かない (IT-063 の grep に余分な行が出るので)
printf '\f\ncolor.rs,19\nfn show(\177show\0015,69\n' > code/TAGS

# 4.28 (IT-364 から IT-367)
cp "$R/src-tauri/icons/128x128.png" web/pic.png
cat > web/index.html <<'E'
<p>before</p><img src="pic.png" alt="pic"><p>after</p>
<form action="result.html">
<input name="q" value="abc"> <input type="checkbox" name="c">
<select name="s"><option>one</option><option>two</option></select>
<input type="submit" value="Go">
</form>
E
printf '<p>result</p>\n' > web/result.html
# IT-402: 模擬のエージェント
mkdir -p agent
cat > agent/outside-agent.py <<'E'
"""IT-402 の模擬のエージェント (ACP). 指示を受けると, プロジェクトの外のファイルの読み取りと書き込みをエディタに頼み, 返事をそのまま出す."""
import json
import os
import sys

OUTSIDE = os.path.dirname(os.getcwd())


def send(**message):
    print(json.dumps({"jsonrpc": "2.0", **message}), flush=True)


def ask(number, method, **params):
    send(id=number, method=method, params={"sessionId": "s", **params})
    for line in sys.stdin:
        message = json.loads(line)
        if message.get("id") == number and "method" not in message:
            return json.dumps(message.get("result", message.get("error")))


for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    result = {}
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {}}
    elif method == "session/new":
        result = {"sessionId": "s"}
    elif method == "session/prompt":
        read = ask(1001, "fs/read_text_file", path=OUTSIDE + "/a.txt")
        write = ask(1002, "fs/write_text_file", path=OUTSIDE + "/outside.txt", content="X")
        content = {"type": "text", "text": f"READ {read}\n\nWRITE {write}"}
        update = {"sessionUpdate": "agent_message_chunk", "content": content}
        send(method="session/update", params={"sessionId": "s", "update": update})
        result = {"stopReason": "end_turn"}
    if "id" in request:
        send(id=request["id"], result=result)
E
# IT-371, IT-372: 2 行目は A だけ, 6 行目は B だけ, 4 行目は両方で変えた
printf '%s\n' one two three four five six seven > ediff/base.txt
printf '%s\n' one TWO-A three FOUR-A five six seven > ediff/a.txt
printf '%s\n' one two three FOUR-B five SIX-B seven > ediff/b.txt

# 4.20
git init -q repo
printf 'one\n' > repo/r.txt
git -C repo add r.txt
# 名前とメールを設定していない PC でも作れるように, ここで渡す
git -C repo -c user.name=test -c user.email=test@example.com commit -q --no-gpg-sign -m 'Add r.txt'
# 項目との対応. `% g` (IT-225) に当たらないように, ここにも a.txt の中身の語は書かない
cat > README.md <<'README'
# 結合試験のファイル

`docs/integration_test.md` の試験に使うファイルと、項目の番号の対応です。

## ファイルごとの対応

| ファイル | 項目 | 使い方 |
| --- | --- | --- |
| `a.txt` | IT-010、IT-013 から IT-015 | 開く、バッファの削除 |
| | IT-021、IT-023、IT-024 | 終了の確認 |
| | IT-033 | 保存のメッセージ |
| | IT-070 | バッファの一覧 |
| | IT-082、IT-085、IT-220 から IT-225 | dired |
| | IT-091 から IT-093、IT-095 | ブックマーク |
| | IT-130 | 編集とカーソルの動き |
| | IT-150 から IT-154、IT-156、IT-161、IT-162、IT-226 | 自動保存、バックアップ、読み直し、コピー |
| | IT-266、IT-272 | ChangeLog、ibuffer |
| | IT-311 | `link.txt` からのジャンプの先 |
| | IT-300、IT-329、IT-336、IT-341、IT-342、IT-344 | 起動の引数、クライアント、端末 |
| | IT-385 | Claude から開く |
| `b.txt` | IT-223、IT-224、IT-272、IT-339 | 2 つ目のファイル |
| `sub/` | IT-062、IT-083、IT-161 | 空のディレクトリ |
| `src/main.rs` | IT-060 から IT-064、IT-242 | grep、色付け |
| `code/color.rs` | IT-242、IT-303、IT-312、IT-274 | 色付け、関数名の表示、タグの定義の場所 |
| `code/TAGS` | IT-274 | `visit-tags-table` で選ぶ。定義の名前は `show` |
| `big.txt` | IT-218 | 約 10 MB のファイル |
| `link.txt` | IT-311 | `~/work/a.txt:2` を含む本文 |
| `typo.txt` | IT-331 から IT-334 | `Teh editer works` を含む本文 |
| `m.md` | IT-191、IT-230、IT-231 | Markdown のモード、ビューア |
| `d.adoc` | IT-232 | ビューア |
| `p.html` | IT-233 | ビューア |
| `x.css`、`x.html`、`x.js`、`x.json` | IT-240 | 色付け |
| `x.toml`、`Cargo.lock` | IT-241 | 色付け |
| `x.ts` | IT-242 | 色付け |
| `x.c`、`x.cc` | IT-243 | 色付け |
| `o.org` | IT-144 | 初期設定に `(require 'org)` が要る |
| `lisp/a.scm` | IT-389 | 入れ子のコメントと `#;` |
| `lisp/bad.scm` | IT-390 | 3 行目でエラーになる |
| `lisp/region.scm` | IT-142、IT-335、IT-392 | 色付け、注釈と文字列の綴り、コメントの付け外し |
| `lisp/paredit.scm` | IT-373 | `(a) b` |
| `repo/r.txt` | IT-280 から IT-284 | git のリポジトリ。`r.txt` はコミット済み |
| `web/` | IT-364 から IT-367 | `web/` で `python3 -m http.server 8000` を動かす |
| `ediff/base.txt`、`ediff/a.txt`、`ediff/b.txt` | IT-371、IT-372 | 元、変更 A、変更 B |
| `lines.txt`、`long.txt` | IT-394、IT-395 | 10000 行のファイル、長い 1 行のファイル |
| `code/color.rs` | IT-399 | `**` で探すファイル |
| `web/` | IT-404 | `a[1].txt` を読む |
| `agent/outside-agent.py`、`repo/r.txt`、`a.txt` | IT-402 | 模擬のエージェント。プロジェクトの外のファイルの読み書きをエディタに頼む |

`ediff/` の違いは、2 行目が A だけ、6 行目が B だけ、4 行目が両方の変更です。

ディレクトリ `~/work` そのものは、IT-080、IT-101、IT-227、IT-263 で使います。

## 試験の前に無いことを確かめるファイル

試験の中で作られるファイルです。前の試験の分が残っていれば消します。

| ファイル | 項目 |
| --- | --- |
| `#a.txt#`、`a.txt~` | IT-150 から IT-153 |
| `new.txt`、`new.txt~` | IT-158 |
| `w.txt` | IT-159 |
| `r.txt` | IT-160 |
| `sub/a.txt` | IT-161 |
| `v.txt` | IT-162 |
| `ln` | IT-222 |
| `new2.txt` | IT-227 |
| `ChangeLog` | IT-266 |
| `bytes`、`code/loop` | IT-399 |
| `web/a[1].txt` | IT-404 (中身は `brackets`) |
| `outside.txt` | IT-402 (できないことを確かめる) |

## ここに無いもの

- 設定のファイル: `~/.rseditor` (IT-004、IT-144、IT-154、IT-205、IT-212、IT-217)、`site-start.scm` (IT-185)
- 起動した後に作るもの、ほかのアプリやアカウントが要るもの

## 作り直し

`~/work` の名前を変えるか消してから、リポジトリの `tests/integration/make-work.sh` を実行します。
README
echo "$W に作りました."

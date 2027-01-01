#!/usr/bin/env python3
"""速さを測り, Emacs か前の版と比べる.

使い方: tests/perf/run.py [-n 回数] [-b 前の版] [-o 結果.json] [-l] [試験の名前の一部...]
  既定では Emacs と比べ, 表を出す.
  -b PATH  Emacs の代わりに, 前の版の rs-editor (/usr/bin/rseditor など) と比べる. 遅くなった試験があれば, 終了コード 1
  -n N     1 つの試験を動かす回数 (既定は 5. 一番短い時間を使う)
  -o FILE  結果を JSON で書く
  -l       試験の一覧を出して終わる
環境変数:
  EMACS      Emacs の実行ファイル (既定は emacs)
  RSEDITOR   測る rs-editor (既定は target/release/rseditor. デバッグ版は遅いので, 使わない)

2 つの実行ファイルは, 交互に動かす (ほかの仕事の影響を, どちらにも同じように受けるように).
"""

import argparse
import fcntl
import json
import os
import pty
import select
import shutil
import signal
import statistics
import struct
import subprocess
import sys
import tempfile
import termios
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# 遅くなったとみなす境目: 割合と, 差 (秒). 短い試験の揺れを数えないように, 両方を超えたときだけ
SLOWER = 1.25
MARGIN = 0.005
TIMEOUT = 30

OPEN = '(find-file "%s")'
# 名前: (説明, 開くファイル (無ければ None), 測る前に動かす Lisp, 測る Lisp).
# 測る Lisp は, Emacs と rs-editor で同じ文. 違うときは (Emacs, rs-editor) の組
BATCH = {
    "open-10mb": ("10 MB のファイルを開く (150 万行)", None, "", OPEN % "big.txt"),
    "open-100mb": ("100 MB のファイルを開く (1,350 万行)", None, "", OPEN % "huge.txt"),
    "open-long-line": ("5 MB の 1 行のファイルを開く", None, "", OPEN % "long.txt"),
    "open-code": ("2 MB の C のファイルを開く", None, "", OPEN % "code.c"),
    "search-end": ("10 MB の終わりの語を探す", "big.txt", "", '(search-forward "1500000")'),
    "search-regexp": (
        "10 MB で正規表現を 200 回続けて探す",
        "big.txt",
        "",
        (
            '(dotimes (i 200) (re-search-forward "^[0-9]+99$"))',
            '(let loop ((i 0)) (when (< i 200) (re-search-forward "^[0-9]+99$") (loop (+ i 1))))',
        ),
    ),
    "replace": (
        "2 MB の C で 2 千か所を置き換える",
        "code.c",
        "",
        (
            '(dotimes (i 2000) (search-forward "value") (replace-match "result"))',
            '(let loop ((i 0)) (when (< i 2000)'
            ' (search-forward "value") (replace-match "result") (loop (+ i 1))))',
        ),
    ),
    "goto-line": ("10 MB の終わりの行へ動く", "big.txt", "", "(forward-line 1499990)"),
    "insert-middle": (
        "10 MB の中ほどに 1 文字ずつ 1 万回入れる",
        "big.txt",
        "(goto-char 5000000)",
        (
            '(dotimes (i 10000) (insert "x"))',
            '(let loop ((i 0)) (when (< i 10000) (insert "x") (loop (+ i 1))))',
        ),
    ),
    "kill-yank": (
        "10 MB を全て切って貼る",
        "big.txt",
        "",
        "(kill-region (point-min) (point-max)) (yank)",
    ),
    "undo": (
        "1 万回の変更を元に戻す",
        "big.txt",
        (
            "(goto-char 5000000) (buffer-enable-undo)"
            ' (dotimes (i 10000) (insert "x") (undo-boundary))',
            "(goto-char 5000000)"
            ' (let loop ((i 0)) (when (< i 10000) (insert "x") (undo-boundary) (loop (+ i 1))))',
        ),
        "(undo 10000)",
    ),
    "save": ("10 MB を保存する", "big.txt", '(insert "x")', "(save-buffer)"),
    "sort-lines": (
        "12 万行を並べ替える",
        "code.c",
        "",
        ("(sort-lines nil (point-min) (point-max))", "(sort-lines #f (point-min) (point-max))"),
    ),
    "lisp-fib": (
        "Lisp の計算 (fib 24)",
        None,
        (
            "(defun fib (n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))",
            "(define (fib n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))",
        ),
        "(fib 24)",
    ),
}

# 端末で測る試験. 名前: (説明, 開くファイル, 測る前に打つキー, 打つキー, 回数).
# 回数が 0 なら, キーを 1 度打って画面が落ち着くまで. そうでなければ, 1 回ごとに画面が変わり始めるまでの中央値
DOWN, END, TOP = "\x0e", "\x1b>", "\x1b<"
SCREEN = {
    "key-type": ("10 MB で文字を打つ (1 文字)", "big.txt", "", "x", 100),
    "key-next-line": ("10 MB で C-n (1 回)", "big.txt", "", DOWN, 100),
    "key-page": ("10 MB で C-v (1 回)", "big.txt", "", "\x16", 50),
    "key-type-code": ("2 MB の C で文字を打つ (1 文字)", "code.c", END, "x", 100),
    "key-page-code": ("2 MB の C で C-v (1 回. 色付き)", "code.c", "", "\x16", 50),
    "key-type-long": ("50 万文字の 1 行で文字を打つ (1 文字)", "line.txt", "", "x", 10),
    "jump-end": ("10 MB で M->", "big.txt", "", END, 0),
    "jump-end-code": ("2 MB の C で M-> (色付き)", "code.c", "", END, 0),
}


def write_files(directory):
    """測るファイルを作る."""

    def write(name, text):
        with open(os.path.join(directory, name), "w") as file:
            file.write(text)

    numbers = "\n".join(map(str, range(1, 1500001))) + "\n"
    write("big.txt", numbers)
    with open(os.path.join(directory, "huge.txt"), "w") as file:
        for _ in range(9):
            file.write(numbers)
    write("long.txt", "lorem ipsum dolor sit amet " * 190000)
    write("line.txt", "lorem ipsum dolor sit amet " * 19000)
    write(
        "code.c",
        "".join(
            f"/* function {n} */\nstatic int f{n}(int value)\n{{\n"
            f'    const char *s = "text {n}";\n    return value + {n};\n}}\n'
            for n in range(20000)
        ),
    )


def pick(text, emacs):
    """Emacs か rs-editor の文を選ぶ."""
    return text if isinstance(text, str) else text[0 if emacs else 1]


class Editor:
    """測る相手."""

    def __init__(self, name, path, emacs):
        self.name, self.path, self.emacs = name, path, emacs

    def environment(self, directory):
        home = os.path.join(directory, "home")
        os.makedirs(home, exist_ok=True)
        keep = {k: os.environ[k] for k in ("PATH",) if k in os.environ}
        # TERM=screen は, 端末への問い合わせ (答えを待つ時間) を出さない
        return {**keep, "HOME": home, "TERM": "screen-256color", "LANG": "C.UTF-8"}

    def batch(self, case, directory):
        """バッチモードで動かし, 測った秒を返す."""
        _, file, before, body = case
        clock = "(float-time)" if self.emacs else "(current-time)"
        setup = "(setq large-file-warning-threshold nil)" if self.emacs else ""
        if file:
            setup += OPEN % file
        code = (
            f"{setup} {pick(before, self.emacs)}\n"
            f"(let ((t0 {clock})) {pick(body, self.emacs)}\n"
            f'  (princ (format "\\nSECONDS %s\\n" (- {clock} t0))))\n'
        )
        script = os.path.join(directory, "case.el" if self.emacs else "case.scm")
        with open(script, "w") as out:
            out.write(code)
        options = ["-Q", "--batch"] if self.emacs else ["--batch"]
        done = subprocess.run(
            [self.path, *options, "-l", script],
            cwd=directory,
            env=self.environment(directory),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=TIMEOUT,
        )
        for line in done.stdout.splitlines():
            if line.startswith("SECONDS "):
                return float(line.split()[1])
        raise RuntimeError((done.stderr or done.stdout).strip()[-300:])

    def screen(self, case, directory):
        """端末で動かし, 測った秒を返す."""
        _, file, before, key, count = case
        if self.emacs:
            command = [self.path, "-Q", "-nw", "--eval", "(setq large-file-warning-threshold nil)"]
        else:
            command = [self.path, "-nw", "-Q"]
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(directory)
            os.execve(shutil.which(self.path), [*command, file], self.environment(directory))
        try:
            fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 100, 0, 0))
            settle(fd, 1.0, TIMEOUT)
            if before:
                os.write(fd, before.encode())
                settle(fd, 1.0, TIMEOUT)
            if count == 0:
                began = time.monotonic()
                os.write(fd, key.encode())
                return settle(fd, 0.5, TIMEOUT)[1] - began
            times = []
            for _ in range(count):
                began = time.monotonic()
                os.write(fd, key.encode())
                first, _last = settle(fd, 0.02, 10)
                times.append(first - began)
            return statistics.median(times)
        finally:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
            os.close(fd)


def settle(fd, quiet, limit):
    """出力が QUIET 秒止まるまで読み, 初めと終わりの出力の時刻を返す."""
    first = last = None
    deadline = time.monotonic() + limit
    while time.monotonic() < deadline:
        ready, _, _ = select.select([fd], [], [], quiet if first else deadline - time.monotonic())
        if not ready:
            break
        try:
            data = os.read(fd, 65536)
        except OSError as error:
            raise RuntimeError("エディタが終わった") from error
        if data:
            last = time.monotonic()
            first = first or last
    if first is None:
        raise RuntimeError("画面が変わらない")
    return first, last


def shown(seconds):
    """時間を, 読みやすい単位にする."""
    if seconds is None:
        return "-"
    return f"{seconds:.2f} s" if seconds >= 1 else f"{seconds * 1000:.1f} ms"


def measure(name, editors, directory, repeat):
    """1 つの試験を交互に動かし, 実行ファイルごとの一番短い時間を返す."""
    best, errors = {}, {}
    for _ in range(repeat):
        for editor in editors:
            if editor.name in errors:
                continue
            # 保存する試験があるので, ファイルはその都度写す
            work = tempfile.mkdtemp(dir=directory)
            try:
                case = BATCH.get(name) or SCREEN[name]
                for file in os.listdir(os.path.join(directory, "files")):
                    if file in str(case):
                        shutil.copy(os.path.join(directory, "files", file), work)
                run = editor.batch if name in BATCH else editor.screen
                seconds = run(case, work)
                best[editor.name] = min(seconds, best.get(editor.name, seconds))
            except (RuntimeError, subprocess.TimeoutExpired) as error:
                errors[editor.name] = str(error)
                best.pop(editor.name, None)
            finally:
                shutil.rmtree(work, ignore_errors=True)
    return best, errors


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("-n", type=int, default=5)
    parser.add_argument("-b", metavar="PATH")
    parser.add_argument("-o", metavar="FILE")
    parser.add_argument("-l", action="store_true")
    parser.add_argument("names", nargs="*")
    options = parser.parse_args()
    cases = {**BATCH, **SCREEN}
    if options.l:
        for name, case in cases.items():
            print(f"{name}\t{case[0]}")
        return 0
    names = [n for n in cases if not options.names or any(p in n for p in options.names)]
    new = Editor("rs-editor", os.environ.get("RSEDITOR", f"{ROOT}/target/release/rseditor"), False)
    if options.b:
        base = Editor("前の版", options.b, False)
    else:
        base = Editor("Emacs", os.environ.get("EMACS", "emacs"), True)
    for editor in (base, new):
        if not shutil.which(editor.path):
            print(f"{editor.path} が見つかりません", file=sys.stderr)
            return 2
    results, failed = {}, False
    with tempfile.TemporaryDirectory(prefix="rseditor-perf.") as directory:
        os.mkdir(os.path.join(directory, "files"))
        write_files(os.path.join(directory, "files"))
        print(f"| 試験 | 内容 | {base.name} | {new.name} | 倍率 |\n| --- | --- | ---: | ---: | ---: |")
        for name in names:
            best, errors = measure(name, (base, new), directory, options.n)
            old, now = best.get(base.name), best.get(new.name)
            ratio = f"{now / old:.2f}" if old and now is not None else "-"
            slower = old is not None and now is not None and now > old * SLOWER + MARGIN
            if options.b and slower:
                ratio += " 遅い"
            failed |= new.name in errors or bool(options.b and slower)
            print(f"| {name} | {cases[name][0]} | {shown(old)} | {shown(now)} | {ratio} |", flush=True)
            for editor, error in errors.items():
                print(f"{name}: {editor}: {error}", file=sys.stderr)
            results[name] = {base.name: old, new.name: now}
    if options.o:
        with open(options.o, "w") as file:
            json.dump(results, file, ensure_ascii=False, indent=2)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())

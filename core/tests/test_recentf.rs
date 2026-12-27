//! recentf (`lisp/recentf.scm`) のテスト.

use std::path::Path;
use std::sync::Mutex;

use rseditor_core::editor::Editor;
use rseditor_core::scheme::editor_host::EditorHost;
use rseditor_core::scheme::evaluator::Evaluator;
use rseditor_core::scheme::host::Host;
use rseditor_core::scheme::value::Value;

/// 補完の問いに, 決まった答えを返す画面の偽物.
#[derive(Default)]
struct Ui {
    answer: Mutex<String>,
}

impl Host for Ui {
    fn call(&self, op: &str, _args: Vec<Value>) -> Result<Value, rseditor_core::error::Error> {
        match op {
            "completing-read" => Ok(Value::String(self.answer.lock().unwrap().clone())),
            "message" | "local-set-key" => Ok(Value::Nil),
            _ => Err(format!("ui: {op}").into()),
        }
    }
}

struct Fixture {
    ev: Evaluator,
    host: EditorHost<Ui>,
    dir: tempfile::TempDir,
}

impl Fixture {
    /// 一覧の保存先を一時ディレクトリにした, 評価器とエディタ. `a` `b` `c` のファイルを作る.
    fn new() -> Self {
        let fixture = Fixture {
            ev: rseditor_core::scheme::loadup::evaluator(),
            host: EditorHost::new(Editor::new(), Ui::default()),
            dir: tempfile::tempdir().unwrap(),
        };
        fixture.eval(include_str!("../../lisp/simple.scm"));
        for name in ["a", "b", "c"] {
            std::fs::write(fixture.path(name), name).unwrap();
        }
        fixture.eval(&format!(
            "(set! recentf-save-file {:?})",
            fixture.path("sub/list")
        ));
        fixture
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    fn eval(&self, code: &str) -> String {
        self.ev.eval_with(code, &self.host).unwrap()
    }

    fn visit(&self, name: &str) {
        self.eval(&format!("(find-file {:?})", self.path(name)));
    }

    /// 一覧のファイルの名前.
    fn list(&self) -> Vec<String> {
        let list = self.eval("recentf-list");
        list.trim_matches(['(', ')'])
            .split_whitespace()
            .map(|item| {
                Path::new(item.trim_matches('"'))
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    fn buffer(&self) -> String {
        self.eval("(buffer-name)").trim_matches('"').to_string()
    }
}

#[test]
fn test_the_mode_keeps_the_files_visited_and_saved() {
    let fx = Fixture::new();
    fx.visit("a");
    fx.eval("(recentf-mode)");
    assert!(fx.list().is_empty());
    fx.visit("b");
    fx.visit("c");
    // 開いてあるバッファに戻っただけでは動かず, 保存すると先頭になる
    fx.visit("b");
    assert_eq!(fx.list(), ["c", "b"]);
    fx.eval("(insert \"x\")");
    fx.eval("(save-buffer)");
    assert_eq!(fx.list(), ["b", "c"]);
    let saved = std::fs::read_to_string(fx.path("sub/list")).unwrap();
    assert!(saved.contains(&fx.path("b")), "{saved}");
    // 切ると, 覚えない. もう一度切っても, 何もしない
    fx.eval("(recentf-mode 0)");
    fx.eval("(recentf-mode 0)");
    fx.eval("(kill-buffer (current-buffer))");
    fx.visit("a");
    assert_eq!(fx.list(), ["b", "c"]);
}

#[test]
fn test_the_list_is_read_back_without_missing_files_and_is_cut() {
    let fx = Fixture::new();
    fx.eval("(recentf-mode 1)");
    fx.eval("(set! recentf-max-saved-items 2)");
    for name in ["a", "b", "c"] {
        fx.visit(name);
    }
    assert_eq!(fx.list(), ["c", "b"]);
    fx.eval("(recentf-mode -1)");
    fx.eval("(set! recentf-list '())");
    std::fs::remove_file(fx.path("c")).unwrap();
    fx.eval("(recentf-mode 1)");
    assert_eq!(fx.list(), ["b"]);
}

#[test]
fn test_recentf_open_turns_the_mode_on_and_visits_the_answer() {
    let fx = Fixture::new();
    // 答えは, 一覧にあるものだけを受ける
    *fx.host.ui().answer.lock().unwrap() = fx.path("a");
    fx.eval(&format!("(set! recentf-list (list {:?}))", fx.path("a")));
    fx.eval("(recentf-open)");
    assert_eq!(fx.eval("recentf--enabled"), "#t");
    assert_eq!(fx.buffer(), "a");
    assert_eq!(fx.list(), ["a"]);
    fx.eval(&format!("(recentf-open {:?})", fx.path("b")));
    assert_eq!(fx.buffer(), "b");
}

#[test]
fn test_open_files_lists_the_files_and_opens_by_line_or_number() {
    let fx = Fixture::new();
    assert!(fx
        .ev
        .eval_with("(recentf-open-files)", &fx.host)
        .unwrap_err()
        .to_string()
        .contains("no recent file"));
    fx.eval("(recentf-mode 1)");
    fx.visit("a");
    fx.visit("b");

    fx.eval("(recentf-open-files)");
    assert_eq!(fx.buffer(), "*Open Recent*");
    let text = fx.eval("(buffer-string)");
    assert!(text.contains(&format!("  [1] {}", fx.path("b"))), "{text}");
    assert!(text.contains(&format!("  [2] {}", fx.path("a"))), "{text}");
    // 始めの位置は, 1 番目の行
    assert_eq!(fx.eval("(line-number-at-pos)"), "4");
    fx.eval("(forward-line 1)");
    fx.eval("(recentf-open-files-action)");
    assert_eq!(fx.buffer(), "a");
    assert_eq!(fx.eval("(get-buffer \"*Open Recent*\")"), "#f");

    // 数字で開く. 無い番号は失敗し, 0 は 10 番目
    fx.eval("(recentf-open-files)");
    assert!(fx
        .ev
        .eval_with("(recentf-open-most-recent-file 0)", &fx.host)
        .is_err());
    // 開いてあるバッファに戻っても, 一覧の順は変わらない
    fx.eval("(recentf-open-most-recent-file 2)");
    assert_eq!(fx.buffer(), "a");
    fx.eval("(set! last-command-event \"1\")");
    fx.eval("(recentf-open-most-recent-file)");
    assert_eq!(fx.buffer(), "b");

    // 見出しの行の RET は何もせず, [Cancel] の行か q で閉じる
    fx.eval("(recentf-open-files)");
    fx.eval("(goto-char (point-min))");
    fx.eval("(recentf-open-files-action)");
    assert_eq!(fx.buffer(), "*Open Recent*");
    fx.eval("(goto-char (point-max))");
    fx.eval("(recentf-open-files-action)");
    assert_eq!(fx.eval("(get-buffer \"*Open Recent*\")"), "#f");

    // 11 番目より後ろは, 番号を付けない
    for i in 0..11 {
        std::fs::write(fx.path(&format!("f{i}")), "").unwrap();
        fx.visit(&format!("f{i}"));
    }
    fx.eval("(recentf-open-files)");
    let text = fx.eval("(buffer-string)");
    assert!(text.contains(&format!("  [0] {}", fx.path("f1"))), "{text}");
    assert!(
        text.contains(&format!("\\n  {}\\n", fx.path("f0"))),
        "{text}"
    );
}

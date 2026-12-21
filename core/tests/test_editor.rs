//! エディタの状態 (`editor`) のテスト.

use rseditor_core::editor::{prefix_numeric_value, Editor, PrefixArg, SCRATCH};
use rseditor_core::window::Direction;

#[test]
fn test_prefix_numeric_value() {
    // 値は `emacs -Q --batch` の `prefix-numeric-value`
    assert_eq!(prefix_numeric_value(None), 1);
    assert_eq!(prefix_numeric_value(Some(PrefixArg::Minus)), -1);
    assert_eq!(prefix_numeric_value(Some(PrefixArg::Universal(4))), 4);
    assert_eq!(prefix_numeric_value(Some(PrefixArg::Universal(16))), 16);
    assert_eq!(prefix_numeric_value(Some(PrefixArg::Number(-7))), -7);
    let mut editor = Editor::default();
    assert_eq!(editor.prefix_arg, None);
    editor.prefix_arg = Some(PrefixArg::Number(5));
    assert_eq!(prefix_numeric_value(editor.prefix_arg), 5);
}

#[test]
fn test_buffers() {
    let mut editor = Editor::new();
    assert_eq!(editor.buffer_list(), vec![SCRATCH]);
    assert_eq!(editor.current_buffer_name(), SCRATCH);
    assert!(editor.get_buffer("a").is_none() && editor.get_buffer_mut("a").is_none());
    // 無ければ作り, あればそのバッファを返す
    editor.get_buffer_create("a").insert("x");
    assert_eq!(editor.get_buffer_create("a").text(), "x");
    // 名前が重なれば番号を付ける
    assert_eq!(editor.generate_new_buffer("a"), "a<2>");
    assert_eq!(editor.generate_new_buffer("a"), "a<3>");
    assert_eq!(editor.generate_new_buffer("b"), "b");
    assert_eq!(
        editor.buffer_list(),
        vec![SCRATCH, "a", "a<2>", "a<3>", "b"]
    );
    // 今のバッファ
    editor.set_buffer("a").unwrap();
    assert_eq!(editor.current_buffer().text(), "x");
    editor.current_buffer_mut().insert("y");
    assert_eq!(editor.get_buffer("a").unwrap().text(), "xy");
    assert_eq!(editor.set_buffer("z").unwrap_err(), "No such buffer: z");
}

#[test]
fn test_with_buffer() {
    let mut editor = Editor::new();
    editor.generate_new_buffer("a");
    let name = editor
        .with_buffer("a", |e| e.current_buffer_name().to_string())
        .unwrap();
    assert_eq!(name, "a");
    // 動かした後は, 元の今のバッファに戻る
    assert_eq!(editor.current_buffer_name(), SCRATCH);
    assert_eq!(
        editor.with_buffer("z", |_| ()).unwrap_err(),
        "No such buffer: z"
    );
    // 動かしている間に, 元のバッファを消したら, 戻さない
    editor
        .with_buffer("a", |e| e.kill_buffer(SCRATCH).unwrap())
        .unwrap();
    assert_eq!(editor.current_buffer_name(), "a");
}

#[test]
fn test_kill_buffer() {
    let mut editor = Editor::new();
    editor.generate_new_buffer("a");
    editor.generate_new_buffer("b");
    let second = editor.split_window(Direction::Below);
    editor.set_window_buffer(second, "a").unwrap();
    editor.set_buffer("a").unwrap();
    // 消したバッファを出していたウィンドウと今のバッファには, 使った最も新しいバッファを出す
    editor.kill_buffer("a").unwrap();
    assert_eq!(editor.buffer_list(), vec![SCRATCH, "b"]);
    assert_eq!(editor.window_buffer(second), Some(SCRATCH));
    assert_eq!(editor.current_buffer_name(), SCRATCH);
    assert_eq!(
        editor.window_buffer(editor.selected_window()),
        Some(SCRATCH)
    );
    // 出していないバッファを消しても, 出しているバッファは変わらない
    editor.kill_buffer("b").unwrap();
    assert_eq!(editor.window_buffer(second), Some(SCRATCH));
    // 無いバッファは失敗にする. 最後の 1 つを消すと, *scratch* を作り直す
    assert_eq!(editor.kill_buffer("z").unwrap_err(), "No such buffer: z");
    editor.generate_new_buffer("c");
    editor.kill_buffer(SCRATCH).unwrap();
    editor.kill_buffer("c").unwrap();
    assert_eq!(editor.buffer_list(), vec![SCRATCH]);
    assert_eq!(editor.current_buffer_name(), SCRATCH);
}

#[test]
fn test_windows() {
    let mut editor = Editor::new();
    assert_eq!(editor.window_list(), vec![1]);
    assert_eq!(editor.selected_window(), 1);
    editor.generate_new_buffer("a");
    // 分けると, 新しいウィンドウは同じバッファを出し, 選んだウィンドウは変わらない
    let two = editor.split_window(Direction::Below);
    let three = editor.split_window(Direction::Right);
    assert_eq!((two, three), (2, 3));
    assert_eq!(editor.window_list(), vec![1, 3, 2]);
    assert_eq!(editor.selected_window(), 1);
    assert_eq!(editor.window_buffer(3), Some(SCRATCH));
    assert_eq!(editor.window_buffer(9), None);
    // set-window-buffer は, 今のバッファを変えない. select-window は変える
    editor.set_window_buffer(2, "a").unwrap();
    assert_eq!(editor.current_buffer_name(), SCRATCH);
    editor.select_window(2).unwrap();
    assert_eq!(editor.current_buffer_name(), "a");
    assert_eq!(editor.selected_window(), 2);
    assert_eq!(editor.select_window(9).unwrap_err(), "No such window: 9");
    assert_eq!(
        editor.set_window_buffer(9, "a").unwrap_err(),
        "No such window: 9"
    );
    assert_eq!(
        editor.set_window_buffer(1, "z").unwrap_err(),
        "No such buffer: z"
    );
    // 次のウィンドウへ (一周する. 負なら前へ)
    editor.other_window(1);
    assert_eq!(editor.selected_window(), 1);
    editor.other_window(-1);
    assert_eq!(editor.selected_window(), 2);
    editor.other_window(1);
    editor.other_window(1);
    assert_eq!(editor.selected_window(), 3);
    assert_eq!(editor.layout().window_ids(), vec![1, 3, 2]);
}

#[test]
fn test_window_edges_and_dedicated_windows() {
    let mut editor = Editor::new();
    editor.set_screen_size(25, 80);
    editor.get_buffer_create("a");
    assert_eq!(editor.window_edges(1), Some([0, 0, 80, 24]));
    editor.split_window(Direction::Right);
    editor.select_window(2).unwrap();
    editor.split_window(Direction::Below);
    assert_eq!(editor.window_edges(1), Some([0, 0, 40, 24]));
    assert_eq!(editor.window_edges(2), Some([40, 0, 80, 12]));
    assert_eq!(editor.window_edges(3), Some([40, 12, 80, 24]));
    assert_eq!(editor.window_edges(9), None);
    // 強く専用のウィンドウには, 別のバッファを出せない (同じバッファは出せる)
    editor.dedicated.insert(1, "t".to_string());
    assert_eq!(
        editor.set_window_buffer(1, "a").unwrap_err(),
        "Window is dedicated to ‘*scratch*’"
    );
    editor.set_window_buffer(1, SCRATCH).unwrap();
    // ほかの専用は, 別のバッファを出すと外れる
    editor.dedicated.insert(3, "interactive".to_string());
    editor.set_window_buffer(3, "a").unwrap();
    assert!(!editor.dedicated.contains_key(&3));
    // display-buffer は, 選んでいない専用でないウィンドウを使う. 無ければ分ける
    assert_eq!(editor.window_for_display(), 3);
    editor.dedicated.insert(3, "t".to_string());
    assert_eq!(editor.window_for_display(), 4);
}

#[test]
fn test_delete_windows() {
    let mut editor = Editor::new();
    editor.split_window(Direction::Below);
    editor.split_window(Direction::Right);
    // 選んでいないウィンドウを消す
    editor.delete_window(3).unwrap();
    assert_eq!(editor.window_list(), vec![1, 2]);
    assert_eq!(editor.selected_window(), 1);
    // 選んでいるウィンドウを消すと, 前 (無ければ次) のウィンドウを選ぶ
    editor.delete_window(1).unwrap();
    assert_eq!(editor.selected_window(), 2);
    editor.split_window(Direction::Below);
    editor.select_window(4).unwrap();
    editor.delete_window(4).unwrap();
    assert_eq!(editor.selected_window(), 2);
    // 1 つだけのウィンドウは消せない. 無いウィンドウも失敗にする
    assert_eq!(
        editor.delete_window(2).unwrap_err(),
        "Attempt to delete minibuffer or sole ordinary window"
    );
    assert_eq!(editor.window_list(), vec![2]);
    assert_eq!(editor.delete_window(9).unwrap_err(), "No such window: 9");
    // 選んでいるウィンドウだけにする
    editor.split_window(Direction::Right);
    editor.split_window(Direction::Right);
    editor.delete_other_windows();
    assert_eq!(editor.window_list(), vec![2]);
    assert_eq!(editor.window_buffer(5), None);
}

#[test]
fn test_window_configuration() {
    let mut editor = Editor::new();
    editor.get_buffer_create("a");
    editor.get_buffer_create("b");
    let second = editor.split_window(Direction::Below);
    editor.set_window_buffer(second, "a").unwrap();
    let saved = editor.save_window_configuration();
    // 設定を覚えた後に, ウィンドウを分け直し, バッファを変え, 選び直す
    editor.delete_other_windows();
    editor
        .set_window_buffer(editor.selected_window(), "b")
        .unwrap();
    editor.select_window(editor.selected_window()).unwrap();
    assert_eq!(editor.window_list().len(), 1);
    editor.restore_window_configuration(saved).unwrap();
    assert_eq!(editor.window_list(), vec![1, second]);
    assert_eq!(editor.window_buffer(1), Some(SCRATCH));
    assert_eq!(editor.window_buffer(second), Some("a"));
    assert_eq!(editor.selected_window(), 1);
    assert_eq!(editor.current_buffer_name(), SCRATCH);
    // 覚えた後に消したバッファを出していたウィンドウは, 今のバッファを出す
    editor.kill_buffer("a").unwrap();
    editor.restore_window_configuration(saved).unwrap();
    assert_eq!(editor.window_buffer(second), Some(SCRATCH));
    // 新しいウィンドウの番号は, 戻した設定のものと重ならない
    assert_eq!(editor.split_window(Direction::Right), second + 1);
    assert!(editor.restore_window_configuration(99).is_err());
}

#[test]
fn test_generate_new_buffer_name_and_rename() {
    let mut editor = Editor::new();
    // 使われていない名前はそのまま. 使われていれば <2>, <3>
    assert_eq!(editor.generate_new_buffer_name("a", None), "a");
    editor.get_buffer_create("a");
    editor.get_buffer_create("a<2>");
    assert_eq!(editor.generate_new_buffer_name("a", None), "a<3>");
    // ignore した名前は, 使われていないものとして扱う
    assert_eq!(editor.generate_new_buffer_name("a", Some("a")), "a");
    // 名前を変えると, ウィンドウと, 覚えた設定と, global-mark-ring の名前も変わる
    editor.set_buffer("a").unwrap();
    let second = editor.split_window(Direction::Below);
    editor.set_window_buffer(second, "a").unwrap();
    let saved = editor.save_window_configuration();
    editor.global_mark_ring.push(("a".to_string(), 0));
    editor.global_mark_ring.push(("a<2>".to_string(), 0));
    assert_eq!(editor.rename_buffer("b", false).unwrap(), "b");
    assert_eq!(editor.current_buffer_name(), "b");
    assert_eq!(editor.current_buffer().name(), "b");
    assert!(editor.get_buffer("a").is_none());
    assert_eq!(editor.window_buffer(second), Some("b"));
    assert_eq!(
        editor.global_mark_ring,
        vec![("b".to_string(), 0), ("a<2>".to_string(), 0)]
    );
    editor.restore_window_configuration(saved).unwrap();
    assert_eq!(editor.window_buffer(second), Some("b"));
    editor.set_buffer("b").unwrap();
    // 同じ名前への変更は何もしない. 使われている名前は失敗するが, unique なら <N> を付ける
    assert_eq!(editor.rename_buffer("b", false).unwrap(), "b");
    assert_eq!(
        editor.rename_buffer("a<2>", false).unwrap_err(),
        "Buffer name ‘a<2>’ is in use"
    );
    assert_eq!(editor.rename_buffer("a<2>", true).unwrap(), "a<2><2>");
    assert_eq!(
        editor.rename_buffer("", false).unwrap_err(),
        "Empty string is invalid as a buffer name"
    );
}

#[test]
fn test_split_root_balance_and_resize_windows() {
    let mut editor = Editor::new();
    editor.set_screen_size(25, 80);
    // 画面の全体を分ける. 新しいウィンドウは, 選んでいるウィンドウと同じバッファを出す
    editor.split_window(Direction::Right);
    let root = editor.split_root_window(Direction::Below);
    assert_eq!(root, 3);
    assert_eq!(editor.window_list(), vec![1, 2, 3]);
    assert_eq!(editor.selected_window(), 1);
    assert_eq!(editor.window_buffer(3), Some(SCRATCH));
    // 大きさは, 行と桁で数える (画面の最後の 1 行は, ミニバッファ)
    assert_eq!(editor.window_total_height(1), Some(12));
    assert_eq!(editor.window_total_height(3), Some(12));
    assert_eq!(editor.window_total_width(1), Some(40));
    assert_eq!(editor.window_total_width(3), Some(80));
    assert_eq!(editor.window_total_height(9), None);
    assert_eq!(editor.window_total_width(9), None);
    editor.resize_window(1, 4, false).unwrap();
    assert_eq!(editor.window_total_height(1), Some(16));
    assert_eq!(editor.window_total_height(3), Some(8));
    editor.resize_window(2, -10, true).unwrap();
    assert_eq!(editor.window_total_width(2), Some(30));
    assert_eq!(editor.window_total_width(1), Some(50));
    editor.balance_windows();
    assert_eq!(editor.window_total_width(1), Some(40));
    assert_eq!(editor.window_total_height(1), Some(12));
    assert_eq!(
        editor.resize_window(9, 1, false).unwrap_err(),
        "No such window: 9"
    );
    // その向きに分けていないウィンドウは, 変えられない
    editor.delete_window(2).unwrap();
    assert_eq!(
        editor.resize_window(1, 1, true).unwrap_err(),
        "Cannot resize window 1"
    );
}

#[test]
fn test_window_prev_buffers_and_display_created() {
    let mut editor = Editor::new();
    for name in ["a", "b", "c"] {
        editor.get_buffer_create(name);
    }
    // 出すバッファを変えるたびに, 前のバッファを新しい順に覚える (同じ名前は 1 つ)
    editor.set_window_buffer(1, "a").unwrap();
    editor.set_window_buffer(1, "b").unwrap();
    editor.set_window_buffer(1, "a").unwrap();
    editor.set_window_buffer(1, "a").unwrap();
    assert_eq!(editor.window_prev_buffers(1), vec!["b", SCRATCH]);
    assert!(editor.window_prev_buffers(9).is_empty());
    editor.forget_prev_buffer(1, "b");
    editor.forget_prev_buffer(9, "b");
    assert_eq!(editor.window_prev_buffers(1), vec![SCRATCH]);
    // 分けると履歴も引き継ぐ. 消したバッファは履歴から外れ, 名前を変えれば追う
    editor.set_window_buffer(1, "b").unwrap();
    let new = editor.split_window(Direction::Right);
    assert_eq!(editor.window_prev_buffers(new), vec!["a", SCRATCH]);
    editor.kill_buffer("a").unwrap();
    assert_eq!(editor.window_prev_buffers(new), vec![SCRATCH]);
    editor.select_window(1).unwrap();
    editor.set_buffer("b").unwrap();
    editor.rename_buffer("renamed", false).unwrap();
    editor.set_window_buffer(1, "c").unwrap();
    assert_eq!(editor.window_prev_buffers(1), vec!["renamed", SCRATCH]);
    // `display-buffer` が作ったウィンドウは, そのバッファを出している間だけ
    assert!(!editor.window_display_created(new));
    editor.note_display_created(new, "renamed");
    assert!(editor.window_display_created(new));
    editor.set_window_buffer(new, "c").unwrap();
    assert!(!editor.window_display_created(new));
    editor.note_display_created(new, "c");
    editor.delete_window(new).unwrap();
    assert!(!editor.window_display_created(new));
    assert!(editor.window_prev_buffers(new).is_empty());
    let other = editor.split_window(Direction::Below);
    editor.note_display_created(other, "c");
    editor.delete_other_windows();
    assert!(editor.window_prev_buffers(other).is_empty());
    assert!(!editor.window_display_created(other));
}

#[test]
fn test_buffer_list_is_in_the_order_of_use() {
    let mut editor = Editor::new();
    editor.get_buffer_create("a");
    editor.generate_new_buffer("b");
    assert_eq!(editor.buffer_list(), vec![SCRATCH, "a", "b"]);
    // ウィンドウを選ぶと, そのバッファが先頭に移る. 作った順は変わらない
    let second = editor.split_window(Direction::Below);
    editor.set_window_buffer(second, "b").unwrap();
    editor.select_window(second).unwrap();
    assert_eq!(editor.buffer_list(), vec!["b", SCRATCH, "a"]);
    assert_eq!(editor.buffer_list_by_creation(), vec![SCRATCH, "a", "b"]);
    // 無いバッファを移しても, 何も起きない
    editor.record_buffer("none");
    assert_eq!(editor.buffer_list(), vec!["b", SCRATCH, "a"]);
    // 名前を変えても, 消しても, 作った順に追う
    editor.rename_buffer("c", false).unwrap();
    assert_eq!(editor.buffer_list_by_creation(), vec![SCRATCH, "a", "c"]);
    editor.kill_buffer("a").unwrap();
    assert_eq!(editor.buffer_list_by_creation(), vec![SCRATCH, "c"]);
}

#[test]
fn test_window_hscroll_and_auto_hscroll() {
    let mut editor = Editor::new();
    editor.set_screen_size(24, 40);
    assert_eq!(editor.window_hscroll(1), 0);
    editor.set_window_hscroll(1, 7);
    assert_eq!(editor.window_hscroll(1), 7);
    editor.set_window_hscroll(1, 0);
    assert_eq!(editor.window_hscroll(1), 0);
    // 見えるあいだは動かさない. 右の端から 5 桁より内に入ったら, カーソルを真ん中に置く
    editor.current_buffer_mut().insert(&"a".repeat(30));
    editor.auto_hscroll();
    assert_eq!(editor.window_hscroll(1), 0);
    editor.current_buffer_mut().insert(&"a".repeat(70));
    editor.auto_hscroll();
    assert_eq!(editor.window_hscroll(1), 80);
    // 左の端から 5 桁より内に入っても, 真ん中に置く
    editor.current_buffer_mut().set_point(82);
    editor.auto_hscroll();
    assert_eq!(editor.window_hscroll(1), 62);
    editor.current_buffer_mut().set_point(70);
    editor.auto_hscroll();
    assert_eq!(editor.window_hscroll(1), 62);
    // 分けた窓は 0 から. 窓を消すか, ほかの窓を消すと, ずらした桁は消える
    let new = editor.split_window(Direction::Right);
    assert_eq!(editor.window_hscroll(new), 0);
    editor.set_window_hscroll(new, 3);
    editor.delete_window(new).unwrap();
    assert_eq!(editor.window_hscroll(new), 0);
    let new = editor.split_window(Direction::Right);
    editor.set_window_hscroll(new, 3);
    editor.select_window(1).unwrap();
    editor.delete_other_windows();
    assert_eq!(editor.window_hscroll(new), 0);
    assert_eq!(editor.window_hscroll(1), 62);
}

#[test]
fn test_bury_buffer_moves_the_buffer_to_the_end() {
    let mut editor = Editor::new();
    editor.get_buffer_create("a");
    editor.get_buffer_create("b");
    editor.set_buffer("b").unwrap();
    editor.record_buffer("b");
    editor.bury_buffer("b");
    assert_eq!(editor.buffer_list().last().map(String::as_str), Some("b"));
    editor.bury_buffer("missing");
    assert_eq!(editor.buffer_list().len(), 3);
}

#[test]
fn test_show_history_buffer_moves_between_the_previous_and_next_buffers() {
    let mut editor = Editor::new();
    for name in ["a", "b", "c"] {
        editor.get_buffer_create(name);
        editor.set_window_buffer(1, name).unwrap();
    }
    assert!(editor.show_history_buffer(1, "missing", false).is_err());
    assert!(editor.show_history_buffer(9, "a", false).is_err());
    // 戻ると, 今のバッファが次の履歴に入る. 進むと, 前の履歴に戻る. 使った順は変わらない
    let order = editor.buffer_list();
    editor.show_history_buffer(1, "b", false).unwrap();
    assert_eq!(editor.window_next_buffers(1), vec!["c"]);
    assert_eq!(editor.window_prev_buffers(1), vec!["a", SCRATCH]);
    editor.show_history_buffer(1, "c", true).unwrap();
    assert!(editor.window_next_buffers(1).is_empty());
    assert_eq!(editor.window_prev_buffers(1), vec!["b", "a", SCRATCH]);
    assert_eq!(editor.buffer_list(), order);
    // 別のバッファを出すと, 次の履歴は消える. 窓と名前の変更, 削除に従う
    editor.show_history_buffer(1, "b", false).unwrap();
    editor.rename_buffer("renamed", false).unwrap();
    editor.set_window_buffer(1, "a").unwrap();
    assert!(editor.window_next_buffers(1).is_empty());
    editor.show_history_buffer(1, "b", false).unwrap();
    editor.kill_buffer("a").unwrap();
    assert!(!editor.window_next_buffers(1).contains(&"a".to_string()));
    let new = editor.split_window(Direction::Right);
    editor.show_history_buffer(new, "c", false).unwrap();
    editor.delete_window(new).unwrap();
    assert!(editor.window_next_buffers(new).is_empty());
    editor.show_history_buffer(1, "c", false).unwrap();
    let new = editor.split_window(Direction::Right);
    editor.show_history_buffer(new, "b", false).unwrap();
    editor.select_window(1).unwrap();
    editor.delete_other_windows();
    assert!(editor.window_next_buffers(new).is_empty());
}

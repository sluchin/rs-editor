//! `scheme::env` のテスト.

use std::sync::Arc;

use rseditor_core::scheme::env::*;
use rseditor_core::scheme::value::{Lambda, Value};
#[test]
fn looks_up_the_outer_environments() {
    let global = Env::new();
    global.define("a", Value::Number(1.0));
    let inner = global.child();
    inner.define("b", Value::Number(2.0));
    assert_eq!(inner.get("a"), Some(Value::Number(1.0)));
    assert_eq!(inner.get("b"), Some(Value::Number(2.0)));
    assert_eq!(global.get("b"), None);
}

#[test]
fn set_changes_the_nearest_variable() {
    let global = Env::new();
    global.define("a", Value::Number(1.0));
    let inner = global.child();
    assert!(inner.set("a", Value::Number(3.0)));
    assert_eq!(global.get("a"), Some(Value::Number(3.0)));
    assert!(!inner.set("none", Value::Nil));
}

#[test]
fn collect_breaks_the_cycles_that_cannot_be_reached() {
    let global = Env::new();
    let lambda = |env: &Env| {
        Value::Lambda(Arc::new(Lambda {
            name: None,
            params: Vec::new(),
            rest: None,
            body: Vec::new(),
            env: env.capture(),
        }))
    };
    // 環境と手続きの輪 (一番外側からたどれない)
    let lost = global.child();
    lost.define("f", lambda(&lost));
    let lost_alive = lost.alive_probe();
    drop(lost);
    // 一番外側から, リストの中の手続きでたどれる輪
    let kept = global.child();
    kept.define("g", lambda(&kept));
    global.define("h", Value::List(vec![lambda(&kept), Value::Nil].into()));
    drop(kept);
    assert_eq!(global.live_frames(), 2);

    global.collect();
    assert!(!lost_alive());
    assert_eq!(global.live_frames(), 1);
    // 前に残した環境は, たどれなくなっても, 次に捕まえた環境が残るまで, そのまま (増えはしない)
    global.define("h", Value::Nil);
    global.collect();
    assert_eq!(global.live_frames(), 1);
    let next = global.child();
    next.define("f", lambda(&next));
    drop(next);
    assert_eq!(global.live_frames(), 2);
    global.collect();
    assert_eq!(global.live_frames(), 0);
}

#[test]
fn capture_forgets_the_released_frames() {
    let global = Env::new();
    for _ in 0..PRUNE_AT * 3 {
        global.child().capture();
    }
    assert!(global.registered_frames() <= PRUNE_AT + 1);
    assert_eq!(global.live_frames(), 0);
}

#[test]
fn only_the_captured_frames_are_registered() {
    // 手続きが捕まえない環境は, 輪を作らないので, 覚えない
    let global = Env::new();
    let outer = global.child();
    let inner = outer.child();
    assert_eq!(global.registered_frames(), 0);
    // 捕まえた環境は, 外側の環境と共に, 1 度だけ覚える
    inner.capture();
    inner.capture();
    outer.capture();
    assert_eq!(global.registered_frames(), 2);
    assert_eq!(inner.registered_frames(), 2);
    // 一番外側の環境は, 覚えない
    global.capture();
    assert_eq!(global.registered_frames(), 2);
}

#[test]
fn collect_keeps_the_settled_frames_when_nothing_is_captured() {
    let global = Env::new();
    let kept = global.child();
    global.define(
        "f",
        Value::Lambda(Arc::new(Lambda {
            name: None,
            params: Vec::new(),
            rest: None,
            body: Vec::new(),
            env: kept.capture(),
        })),
    );
    drop(kept);
    global.collect();
    assert_eq!(global.registered_frames(), 1);
    // 新しく捕まえた環境が, もう放されていれば, 記録だけを除く
    global.child().capture();
    assert_eq!(global.registered_frames(), 2);
    global.collect();
    assert_eq!(global.registered_frames(), 1);
    assert_eq!(global.live_frames(), 1);
}

#[test]
fn many_variables_are_found_and_replaced() {
    // 変数が増えると, 並びから表に変わる
    let env = Env::new();
    let name = |i: usize| format!("v{i:03}");
    for i in 0..FEW_VARS * 3 {
        env.define(&name(i), Value::Number(i as f64));
        for j in 0..=i {
            assert_eq!(env.get(&name(j)), Some(Value::Number(j as f64)));
        }
        assert_eq!(env.get(&name(i + 1)), None);
    }
    env.define(&name(2), Value::Nil);
    assert!(env.set(&name(20), Value::Nil));
    assert_eq!(env.get(&name(2)), Some(Value::Nil));
    assert_eq!(env.get(&name(20)), Some(Value::Nil));
    let names: Vec<String> = (0..FEW_VARS * 3).map(name).collect();
    assert_eq!(env.names(), names);
}

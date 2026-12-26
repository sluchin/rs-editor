//! `suspend-frame` (`C-z`) の試験.

mod common;

use common::Fixture;

#[test]
fn test_suspend() {
    let mut fx = Fixture::new();
    fx.press("C-z");
    fx.press("C-x C-z");
    assert_eq!(*fx.suspends.lock().unwrap(), 2);
}

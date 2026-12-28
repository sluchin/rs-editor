//! ターミナルのエディタの起動.

#[cfg(not(tarpaulin_include))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(rseditor_tui::run::run("rseditor-tui", &args));
}

#[cfg(tarpaulin_include)]
fn main() {}

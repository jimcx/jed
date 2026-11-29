//! The `jed` terminal editor: everything lives in the library (`lib.rs`).

fn main() -> std::process::ExitCode {
    jed::run_tui()
}

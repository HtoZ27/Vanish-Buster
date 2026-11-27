//! Command line front end.
//!
//! The graphical interface is the primary way to use the program; this binary
//! is the companion for scripting and for systems without a display.

use std::process::ExitCode;

use vanish_buster_core::cli;

/// Let a closed pipe end the program the way it ends every Unix tool.
///
/// Rust ignores `SIGPIPE`, so a write to a pipe whose reader has gone away
/// (`vanish-buster list | head`) returns an error instead, and `println!`
/// panics on it. Restoring the default action makes the program stop quietly.
#[cfg(unix)]
fn restore_sigpipe() {
    // SAFETY: `signal` is called once, before any thread is started, with the
    // constant action `SIG_DFL`; the handler is never called.
    unsafe {
        extern "C" {
            fn signal(signum: i32, handler: usize) -> usize;
        }
        const SIGPIPE: i32 = 13;
        const SIG_DFL: usize = 0;
        signal(SIGPIPE, SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_sigpipe() {}

fn main() -> ExitCode {
    restore_sigpipe();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match cli::run(&argv) {
        Ok(code) => ExitCode::from(code as u8),
        Err(message) => {
            vanish_buster_core::ui::err(&message);
            ExitCode::from(1)
        }
    }
}

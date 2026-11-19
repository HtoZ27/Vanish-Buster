//! Command line front end.
//!
//! The graphical interface is the primary way to use the program; this binary
//! is the companion for scripting and for systems without a display.

use std::process::ExitCode;

use vanish_buster_core::cli;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match cli::run(&argv) {
        Ok(code) => ExitCode::from(code as u8),
        Err(message) => {
            vanish_buster_core::ui::err(&message);
            ExitCode::from(1)
        }
    }
}

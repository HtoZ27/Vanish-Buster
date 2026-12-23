//! vanish-buster-core — the engine behind the graphical uninstaller.
//!
//! The crate is deliberately free of any user interface dependency: it only
//! knows how to discover package managers, read the inventory they keep and
//! remove packages through their native tools. The GUI and the command line
//! are thin layers on top of it.

pub mod backends;
pub mod cancel;
pub mod cli;
pub mod dependencies;
pub mod disk;
pub mod errors;
pub mod history;
pub mod json;
pub mod kernels;
pub mod leftovers;
pub mod lock;
pub mod orphans;
pub mod ownership;
pub mod picker;
pub mod pkg;
pub mod proc;
mod proc_capture;
pub mod proc_text;
pub mod report;
pub mod safety;
pub mod term;
pub mod trash;
pub mod ui;

/// Version of the program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

//! Preparing the folders that a cleanup moves to the trash.

use std::path::PathBuf;

use vanish_buster_core::proc::Cmd;

/// The exact commands that move the chosen folders to the trash.
///
/// The batch is marked where the commands run, not where they are shown: a
/// cleanup that is cancelled must leave no mark behind.
pub fn commands(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| Cmd::to_trash(&path.to_string_lossy()).display_full())
        .collect()
}

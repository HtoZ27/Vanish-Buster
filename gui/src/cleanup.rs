//! Preparing the folders that a cleanup moves to the trash.

use std::path::PathBuf;

use vanish_buster_core::proc::Cmd;
use vanish_buster_core::trash;

/// The exact commands that move the chosen folders to the trash.
pub fn commands(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| Cmd::to_trash(&path.to_string_lossy()).display_full())
        .collect()
}

/// Mark the batch before the commands are shown, so every path of this
/// cleanup carries the same mark and the undo restores this cleanup only.
pub fn prepare(paths: &[PathBuf]) -> Vec<String> {
    trash::begin_cleanup();
    commands(paths)
}

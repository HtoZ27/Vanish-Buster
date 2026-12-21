//! Where the removal lock lives and whose user id it belongs to.
//!
//! A terminal under sudo or pkexec must meet the window of the invoking
//! account on the same file, and the user id of the process is never guessed
//! as root when `/proc/self` cannot be read.

use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The lock paths in the order they are tried.
///
/// The session runtime folder named by the environment comes first, then
/// the standard runtime folder of the account, then the private folder of
/// the temporary directory. The standard folder makes a terminal under sudo
/// and the window of the user meet on the same file.
pub(super) fn lock_paths(
    runtime: Option<&OsStr>,
    uid: u32,
    temp: &Path,
    standard: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(3);
    if let Some(dir) = runtime.filter(|value| !value.is_empty()) {
        paths.push(
            PathBuf::from(dir)
                .join("vanish-buster")
                .join("removal.lock"),
        );
    }
    if let Some(dir) = standard {
        let path = dir.join("vanish-buster").join("removal.lock");
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let fallback = fallback_path_for(uid, temp);
    if !paths.contains(&fallback) {
        paths.push(fallback);
    }
    paths
}

/// The session directory of this user, or a private folder of the temporary
/// directory. An empty runtime variable is the same as no variable at all.
#[cfg(test)]
pub(super) fn preferred_path(runtime: Option<&OsStr>, uid: u32, temp: &Path) -> PathBuf {
    match runtime.filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir)
            .join("vanish-buster")
            .join("removal.lock"),
        None => fallback_path_for(uid, temp),
    }
}

pub(super) fn fallback_path_for(uid: u32, temp: &Path) -> PathBuf {
    temp.join(format!("vanish-buster-{uid}"))
        .join("removal.lock")
}

#[cfg(test)]
pub(super) fn fallback_path() -> PathBuf {
    fallback_path_for(
        current_uid().expect("the user id of the test process"),
        &std::env::temp_dir(),
    )
}

/// The standard runtime folder of an account, when the session made one.
pub(super) fn standard_runtime(uid: u32) -> Option<PathBuf> {
    let dir = PathBuf::from("/run/user").join(uid.to_string());
    std::fs::symlink_metadata(&dir)
        .map(|meta| meta.is_dir())
        .unwrap_or(false)
        .then_some(dir)
}

pub(super) fn invoking_uid() -> Result<u32, String> {
    let current = current_uid()?;
    invoking_uid_from(
        current,
        std::env::var("SUDO_UID").ok().as_deref(),
        std::env::var("PKEXEC_UID").ok().as_deref(),
    )
}

/// The account the lock belongs to.
///
/// A normal process uses its own user id. Root through sudo or pkexec uses
/// the id of the account that asked, read only when the process is root.
pub(super) fn invoking_uid_from(
    current: u32,
    sudo_uid: Option<&str>,
    pkexec_uid: Option<&str>,
) -> Result<u32, String> {
    if current != 0 {
        return Ok(current);
    }
    for value in [sudo_uid, pkexec_uid].into_iter().flatten() {
        let value = value.trim();
        if !value.is_empty() {
            if let Ok(uid) = value.parse::<u32>() {
                return Ok(uid);
            }
        }
    }
    Ok(current)
}

pub(super) fn current_uid() -> Result<u32, String> {
    std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .map_err(|error| format!("could not read the user id of the process: {error}"))
}

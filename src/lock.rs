//! One removal at a time across the window and the command line.
//!
//! The graphical interface already refuses a second window, but a terminal
//! `vanish-buster remove` can still run while the window removes something.
//! Both take this lock for the whole transaction. The kernel releases it when
//! the process exits, so a crash never leaves a stale lock behind.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

/// The lock held while a removal or a cleanup runs.
///
/// The file descriptor stays open for the life of the value; closing it, or
/// the end of the process, releases the lock.
#[derive(Debug)]
pub struct RemovalLock {
    _file: File,
}

impl RemovalLock {
    /// Take the lock, or say which process already has it.
    pub fn acquire() -> Result<RemovalLock, String> {
        Self::acquire_at(&lock_path())
    }

    /// The path both interfaces use. It is public so a test can show it.
    pub fn path() -> PathBuf {
        lock_path()
    }

    fn acquire_at(path: &Path) -> Result<RemovalLock, String> {
        if let Some(parent) = path.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
            // The directory may have been made by an older version with
            // broader permissions.
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("could not open {}: {e}", path.display()))?;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));

        // SAFETY: `file` owns a valid descriptor for the duration of the
        // call. `flock` only reads the descriptor and the operation flags.
        let taken = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if taken != 0 {
            let who = read_holder(&mut file)
                .map(|pid| format!(" (process {pid})"))
                .unwrap_or_default();
            return Err(format!(
                "another removal is already running{who}; wait for it to finish and try again"
            ));
        }

        let _ = file.set_len(0);
        let _ = file.seek(SeekFrom::Start(0));
        let _ = writeln!(file, "{}", std::process::id());
        let _ = file.flush();
        Ok(RemovalLock { _file: file })
    }
}

/// Read the pid the holder wrote, for the message of the refused process.
fn read_holder(file: &mut File) -> Option<u32> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_to_string(&mut text).ok()?;
    text.trim().parse().ok()
}

/// The runtime directory of the session, or a private folder in the
/// temporary directory when the session has none.
fn lock_path() -> PathBuf {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(runtime)
            .join("vanish-buster")
            .join("removal.lock");
    }
    let uid = std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(0);
    std::env::temp_dir()
        .join(format!("vanish-buster-{uid}"))
        .join("removal.lock")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_removal_is_refused_until_the_first_is_done() {
        let dir = std::env::temp_dir().join(format!("vb-lock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("removal.lock");

        let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
        let second = RemovalLock::acquire_at(&path);
        assert!(second.is_err(), "a second removal took the lock");

        drop(first);
        let third = RemovalLock::acquire_at(&path).expect("the lock was not released");
        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_says_which_process_holds_it() {
        let dir = std::env::temp_dir().join(format!("vb-lock-pid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("removal.lock");

        let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
        let error = RemovalLock::acquire_at(&path).expect_err("the second removal must fail");
        assert!(
            error.contains(&std::process::id().to_string()),
            "the message does not name the holder: {error}"
        );

        drop(first);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

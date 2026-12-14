//! One removal at a time across the window and the command line.
//!
//! The graphical interface already refuses a second window, but a terminal
//! `vanish-buster remove` can still run while the window removes something.
//! Both take this lock for the whole transaction. The kernel releases it when
//! the process exits, so a crash never leaves a stale lock behind.

use std::ffi::OsStr;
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

/// Why a lock could not be taken.
#[derive(Debug)]
enum Failure {
    /// Another process holds it. Trying another path would let two removals
    /// run at once, so this is never a reason to fall back.
    Held(String),
    /// The path itself is unusable. Another path can be tried.
    Path(String),
}

impl Failure {
    #[cfg(test)]
    fn message(&self) -> &str {
        match self {
            Failure::Held(message) | Failure::Path(message) => message,
        }
    }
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
    /// Take the lock in the session runtime directory, or in a private
    /// folder of the temporary directory when that path cannot be used.
    ///
    /// An empty `XDG_RUNTIME_DIR` is treated as absent, the way the window's
    /// single-instance socket treats it. A path that is held by another
    /// process is never replaced by the fallback.
    pub fn acquire() -> Result<RemovalLock, String> {
        let uid = current_uid();
        let temp = std::env::temp_dir();
        let mut paths = Vec::with_capacity(2);
        if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
            paths.push(preferred_path(Some(&runtime), uid, &temp));
        }
        paths.push(fallback_path());
        Self::acquire_from(&paths)
    }

    /// The path both interfaces prefer. It is public so a test can show it.
    pub fn path() -> PathBuf {
        let uid = current_uid();
        let temp = std::env::temp_dir();
        preferred_path(std::env::var_os("XDG_RUNTIME_DIR").as_deref(), uid, &temp)
    }

    /// Try each path in order. A lock held elsewhere ends the search.
    fn acquire_from(paths: &[PathBuf]) -> Result<RemovalLock, String> {
        let mut first_path_error = None;
        for path in paths {
            match Self::acquire_at(path) {
                Ok(lock) => return Ok(lock),
                Err(Failure::Held(message)) => return Err(message),
                Err(Failure::Path(error)) => {
                    if first_path_error.is_none() {
                        first_path_error = Some(error);
                    }
                }
            }
        }
        Err(first_path_error.unwrap_or_else(|| "no usable removal lock path".to_string()))
    }

    /// Take the lock at one exact path, with the failure as text.
    ///
    /// For tests in other modules, which need a lock file of their own
    /// instead of the shared session file.
    #[cfg(test)]
    pub(crate) fn acquire_at_path(path: &Path) -> Result<RemovalLock, String> {
        Self::acquire_at(path).map_err(|failure| match failure {
            Failure::Held(message) | Failure::Path(message) => message,
        })
    }

    fn acquire_at(path: &Path) -> Result<RemovalLock, Failure> {
        if let Some(parent) = path.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| {
                    Failure::Path(format!("could not create {}: {e}", parent.display()))
                })?;
            // The directory may have been made by an older version with
            // broader permissions.
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|e| Failure::Path(format!("could not open {}: {e}", path.display())))?;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));

        // SAFETY: `file` owns a valid descriptor for the duration of the
        // call. `flock` only reads the descriptor and the operation flags.
        let taken = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if taken != 0 {
            let who = read_holder(&mut file)
                .map(|pid| format!(" (process {pid})"))
                .unwrap_or_default();
            return Err(Failure::Held(format!(
                "another removal is already running{who}; wait for it to finish and try again"
            )));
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

/// The session directory of this user, or a private folder of the temporary
/// directory. An empty runtime variable is the same as no variable at all.
fn preferred_path(runtime: Option<&OsStr>, uid: u32, temp: &Path) -> PathBuf {
    match runtime.filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir)
            .join("vanish-buster")
            .join("removal.lock"),
        None => temp
            .join(format!("vanish-buster-{uid}"))
            .join("removal.lock"),
    }
}

fn fallback_path() -> PathBuf {
    preferred_path(None, current_uid(), &std::env::temp_dir())
}

fn current_uid() -> u32 {
    std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vb-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder of the test");
        dir
    }

    #[test]
    fn an_empty_runtime_variable_is_not_a_relative_path() {
        assert_eq!(
            preferred_path(Some(OsStr::new("")), 1000, Path::new("/tmp")),
            PathBuf::from("/tmp/vanish-buster-1000/removal.lock")
        );
        assert!(fallback_path().is_absolute());
    }

    #[test]
    fn a_runtime_directory_is_used_when_it_is_set() {
        assert_eq!(
            preferred_path(Some(OsStr::new("/run/user/1000")), 1000, Path::new("/tmp")),
            PathBuf::from("/run/user/1000/vanish-buster/removal.lock")
        );
    }

    #[test]
    fn a_second_removal_is_refused_until_the_first_is_done() {
        let dir = test_dir("second");
        let path = dir.join("removal.lock");

        let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
        let second = RemovalLock::acquire_at(&path);
        assert!(second.is_err(), "a second removal took the lock");

        drop(first);
        // A child forked by a parallel test can briefly hold the dropped
        // description open until it execs, so the release can lag a moment.
        let mut third = None;
        for _ in 0..50 {
            match RemovalLock::acquire_at(&path) {
                Ok(lock) => {
                    third = Some(lock);
                    break;
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        let third = third.expect("the lock was not released");
        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_says_which_process_holds_it() {
        let dir = test_dir("pid");
        let path = dir.join("removal.lock");

        let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
        let error = RemovalLock::acquire_at(&path).expect_err("the second removal must fail");
        assert!(
            error.message().contains(&std::process::id().to_string()),
            "the message does not name the holder: {}",
            error.message()
        );

        drop(first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stale runtime directory must not stop a removal or a cleanup.
    #[test]
    fn an_unusable_runtime_path_falls_back_to_the_private_folder() {
        let dir = test_dir("fallback");
        let good = dir.join("removal.lock");
        let bad = PathBuf::from("/proc/no-such-vanish-buster/vanish-buster/removal.lock");

        let lock = RemovalLock::acquire_from(&[bad, good]).expect("the second path is usable");
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A held lock is a refusal, not an invitation to use a different file.
    #[test]
    fn a_held_lock_is_not_fallen_back() {
        let first_dir = test_dir("held-first");
        let second_dir = test_dir("held-second");
        let first = first_dir.join("removal.lock");
        let second = second_dir.join("removal.lock");

        let held = RemovalLock::acquire_at(&first).expect("the first path is usable");
        let error = RemovalLock::acquire_from(&[first.clone(), second])
            .expect_err("a held lock must not be bypassed");
        assert!(
            error.contains("another removal is already running"),
            "{error}"
        );

        drop(held);
        let _ = std::fs::remove_dir_all(&first_dir);
        let _ = std::fs::remove_dir_all(&second_dir);
    }
}

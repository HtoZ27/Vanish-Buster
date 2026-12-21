//! One removal at a time across the window and the command line.
//!
//! The graphical interface already refuses a second window, but a terminal
//! `vanish-buster remove` can still run while the window removes something.
//! Both take this lock for the whole transaction. The kernel releases it when
//! the process exits, so a crash never leaves a stale lock behind.
//!
//! The lock job is resolved for the account that asked, not for root when
//! the program runs through sudo or pkexec, and both interfaces agree on the
//! session runtime directory. The folder and the file must be real, private
//! and owned by that account: a symbolic link or a path of another user is
//! refused rather than followed.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

mod paths;
use paths::*;

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;
// Linux values for the two open flags the standard library does not name.
const O_NOFOLLOW: i32 = 0o400000;
const O_DIRECTORY: i32 = 0o200000;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn fchown(fd: i32, owner: u32, group: u32) -> i32;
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
    /// single-instance socket treats it. Under sudo or pkexec the lock
    /// belongs to the account that asked, and the session runtime folder of
    /// that account is found even when sudo scrubbed the variable. A path
    /// that is held by another process is never replaced by the fallback.
    pub fn acquire() -> Result<RemovalLock, String> {
        let uid = invoking_uid()?;
        let temp = std::env::temp_dir();
        let standard = standard_runtime(uid);
        let paths = lock_paths(
            std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
            uid,
            &temp,
            standard.as_deref(),
        );
        Self::acquire_from_for(&paths, uid)
    }

    /// The path both interfaces prefer. It is public so a test can show it.
    ///
    /// # Panics
    ///
    /// Panics when the user id of the process cannot be read at all; taking
    /// the lock itself reports that failure as an error instead.
    pub fn path() -> PathBuf {
        let uid = invoking_uid().expect("the user id of the process");
        let temp = std::env::temp_dir();
        let standard = standard_runtime(uid);
        lock_paths(
            std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
            uid,
            &temp,
            standard.as_deref(),
        )
        .remove(0)
    }

    /// Try each path in order. A lock held elsewhere ends the search.
    #[cfg(test)]
    fn acquire_from(paths: &[PathBuf]) -> Result<RemovalLock, String> {
        let uid = current_uid()?;
        Self::acquire_from_for(paths, uid)
    }

    fn acquire_from_for(paths: &[PathBuf], uid: u32) -> Result<RemovalLock, String> {
        let mut first_path_error = None;
        for path in paths {
            match Self::acquire_at_for(path, uid) {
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

    #[cfg(test)]
    fn acquire_at(path: &Path) -> Result<RemovalLock, Failure> {
        let uid = current_uid().map_err(Failure::Path)?;
        Self::acquire_at_for(path, uid)
    }

    fn acquire_at_for(path: &Path, uid: u32) -> Result<RemovalLock, Failure> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| {
                Failure::Path(format!("the lock path {} has no folder", path.display()))
            })?;
        open_private_dir(parent, uid)?;
        let mut file = open_lock_file(path, uid)?;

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

/// Open the folder of the lock, making it when missing.
///
/// It must be a real directory owned by `uid`; group and other permissions
/// are removed through the descriptor and the final mode is verified.
fn open_private_dir(path: &Path, uid: u32) -> Result<File, Failure> {
    let open = || {
        OpenOptions::new()
            .read(true)
            .custom_flags(O_DIRECTORY | O_NOFOLLOW)
            .open(path)
    };
    let mut created = false;
    let dir = match open() {
        Ok(dir) => dir,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            match std::fs::DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => created = true,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(Failure::Path(format!(
                        "could not create {}: {error}",
                        path.display()
                    )))
                }
            }
            open().map_err(|error| {
                Failure::Path(format!("could not open {}: {error}", path.display()))
            })?
        }
        Err(error) => {
            return Err(Failure::Path(format!(
                "could not open {}: {error}",
                path.display()
            )))
        }
    };
    let meta = dir
        .metadata()
        .map_err(|error| Failure::Path(format!("could not read {}: {error}", path.display())))?;
    if !meta.is_dir() {
        return Err(Failure::Path(format!("{} is not a folder", path.display())));
    }
    verify_owner(&dir, &meta, uid, created, "folder", path)?;
    dir.set_permissions(std::fs::Permissions::from_mode(0o700))
        .map_err(|error| Failure::Path(format!("could not protect {}: {error}", path.display())))?;
    let meta = dir
        .metadata()
        .map_err(|error| Failure::Path(format!("could not read {}: {error}", path.display())))?;
    if meta.permissions().mode() & 0o777 != 0o700 {
        return Err(Failure::Path(format!(
            "{} does not have the private mode 0700",
            path.display()
        )));
    }
    Ok(dir)
}

/// Open the lock file without following a symbolic link and make sure it is
/// a private regular file owned by `uid`.
fn open_lock_file(path: &Path, uid: u32) -> Result<File, Failure> {
    let created = match OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(path)
    {
        Ok(file) => Some(file),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => None,
        Err(error) => {
            return Err(Failure::Path(format!(
                "could not create {}: {error}",
                path.display()
            )))
        }
    };
    let (file, created) = match created {
        Some(file) => (file, true),
        None => {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(O_NOFOLLOW)
                .open(path)
                .map_err(|error| {
                    Failure::Path(format!("could not open {}: {error}", path.display()))
                })?;
            (file, false)
        }
    };
    let meta = file
        .metadata()
        .map_err(|error| Failure::Path(format!("could not read {}: {error}", path.display())))?;
    if !meta.is_file() {
        return Err(Failure::Path(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    verify_owner(&file, &meta, uid, created, "lock file", path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
        .map_err(|error| Failure::Path(format!("could not protect {}: {error}", path.display())))?;
    let meta = file
        .metadata()
        .map_err(|error| Failure::Path(format!("could not read {}: {error}", path.display())))?;
    if meta.permissions().mode() & 0o777 != 0o600 {
        return Err(Failure::Path(format!(
            "{} does not have the private mode 0600",
            path.display()
        )));
    }
    Ok(file)
}

/// The opened node must belong to `uid`. A node created by root under sudo
/// or pkexec is given to the invoking account; an existing node of another
/// owner is refused.
fn verify_owner(
    file: &File,
    meta: &std::fs::Metadata,
    uid: u32,
    created: bool,
    what: &str,
    path: &Path,
) -> Result<(), Failure> {
    if meta.uid() == uid {
        return Ok(());
    }
    if !created {
        return Err(Failure::Path(format!(
            "{} {} is owned by {}, not by {uid}",
            what,
            path.display(),
            meta.uid()
        )));
    }
    // SAFETY: `file` owns the descriptor; `fchown` changes only its owner
    // and leaves the group untouched with `-1`.
    let changed = unsafe { fchown(file.as_raw_fd(), uid, u32::MAX) };
    if changed != 0 {
        return Err(Failure::Path(format!(
            "{} {} could not be given to {uid}: {}",
            what,
            path.display(),
            std::io::Error::last_os_error()
        )));
    }
    let meta = file
        .metadata()
        .map_err(|error| Failure::Path(format!("could not read {}: {error}", path.display())))?;
    if meta.uid() != uid {
        return Err(Failure::Path(format!(
            "{} {} is owned by {}, not by {uid}",
            what,
            path.display(),
            meta.uid()
        )));
    }
    Ok(())
}

/// Read the pid the holder wrote, for the message of the refused process.
fn read_holder(file: &mut File) -> Option<u32> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_to_string(&mut text).ok()?;
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests;

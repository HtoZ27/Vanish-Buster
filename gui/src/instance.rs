//! One window at a time.
//!
//! Two windows that list and remove packages can race: one reloads the list
//! while the other removes, and a package that vanished between the click and
//! the command is reported as a failure of the package manager. The window
//! holds a socket for as long as it lives; a second window that finds the
//! socket taken leaves a message and exits.
//!
//! The socket lives in the runtime directory of the session, which is private
//! to the user. When the session provides none, a directory in the temporary
//! folder named after the user is used instead.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// The socket held by the running window.
pub struct Guard {
    listener: UnixListener,
    path: PathBuf,
}

impl Drop for Guard {
    fn drop(&mut self) {
        // The listener is closed first, or the removal of the name fails on
        // a socket that is still in use.
        let _ = self.listener.set_nonblocking(true);
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Take the socket of the user, or say that another window has it.
pub fn acquire() -> Result<Guard, String> {
    let dir = runtime_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        return Err(format!(
            "the directory {} could not be made: {error}",
            dir.display()
        ));
    }
    // The directory holds a name of this user only.
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let path = dir.join("window.sock");

    if path.exists() {
        // A socket that answers belongs to a window that is still open. One
        // that does not is the remains of a window that crashed: it is
        // removed and the name is taken again.
        if UnixStream::connect(&path).is_ok() {
            return Err(format!(
                "another window of VanishBuster is already open ({})",
                path.display()
            ));
        }
        let _ = std::fs::remove_file(&path);
    }

    match UnixListener::bind(&path) {
        Ok(listener) => Ok(Guard { listener, path }),
        Err(error) => Err(format!(
            "another window of VanishBuster is already open, or its socket {} cannot be used: {error}",
            path.display()
        )),
    }
}

/// The private directory of the session.
fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("vanish-buster");
        }
    }
    let uid = std::fs::metadata("/proc/self")
        .map(|meta| {
            use std::os::unix::fs::MetadataExt;
            meta.uid()
        })
        .unwrap_or(0);
    std::env::temp_dir().join(format!("vanish-buster-{uid}"))
}

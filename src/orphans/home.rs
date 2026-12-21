//! The home of the user, and the folders of the scan inside it.
//!
//! The home is read without privilege. When the program runs through sudo
//! or pkexec, the home of the account that asked is read from the account
//! instead of the environment of root, and the XDG folders follow it.

use std::fs;
use std::path::PathBuf;

use super::sources;

pub fn home() -> Option<PathBuf> {
    // Reading the folders of the home needs no privilege, and the program is
    // meant to run as the person who uses it: only the removal of a package
    // asks for a password, and only when it runs. When the program was
    // started through sudo or pkexec anyway, `HOME` points at the root
    // account and the scan would find nothing; the home of the account that
    // asked is read instead.
    home_from(invoking_home(), std::env::var_os("HOME"))
}

/// The home to use: the invoking account wins over the environment of root.
fn home_from(invoking: Option<PathBuf>, env_home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(home) = invoking {
        return Some(home);
    }
    let home = env_home?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home))
}

/// The home of the account that started the program, when it runs as root.
///
/// `sudo` keeps `SUDO_USER` and `pkexec` sets `PKEXEC_UID`; both name the
/// person who asked. The home is read from `/etc/passwd`, never from the
/// environment of the root account.
fn invoking_home() -> Option<PathBuf> {
    if !crate::proc::is_root() {
        return None;
    }
    let passwd = fs::read_to_string("/etc/passwd").ok()?;
    if let Ok(user) = std::env::var("SUDO_USER") {
        if !user.is_empty() && user != "root" {
            if let Some(home) = home_in_passwd(&passwd, &user) {
                return Some(home);
            }
        }
    }
    if let Ok(uid) = std::env::var("PKEXEC_UID") {
        if !uid.is_empty() {
            if let Some(home) = home_in_passwd(&passwd, &uid) {
                return Some(home);
            }
        }
    }
    None
}

/// The home field of one account in a passwd file, by name or by uid.
fn home_in_passwd(passwd: &str, user: &str) -> Option<PathBuf> {
    for line in passwd.lines() {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let _password = fields.next()?;
        let uid = fields.next()?;
        let _gid = fields.next()?;
        let _gecos = fields.next()?;
        let home = fields.next()?;
        if (name == user || uid == user) && !home.is_empty() {
            return Some(PathBuf::from(home));
        }
    }
    None
}

/// The folders of the user that are scanned.
pub(super) fn roots() -> Vec<PathBuf> {
    let Some(home) = home() else {
        return Vec::new();
    };
    sources::roots(&home, xdg_root)
}

/// The folder of the data of the user, whether it exists or not.
pub(super) fn data_root() -> Option<PathBuf> {
    let home = home()?;
    Some(xdg_root("XDG_DATA_HOME", home.join(".local/share")))
}

/// The folder of the cache, whether it exists or not.
pub(super) fn cache_root() -> Option<PathBuf> {
    let home = home()?;
    Some(xdg_root("XDG_CACHE_HOME", home.join(".cache")))
}

/// The folder a variable of the desktop convention names, when the program
/// runs as the user; `fallback` otherwise.
pub fn xdg_root(key: &str, fallback: PathBuf) -> PathBuf {
    // Under sudo or pkexec the environment still carries the XDG folders of
    // the root account. The scan follows the home of the person who asked,
    // so those variables would point at the wrong place.
    xdg_with(key, fallback, invoking_home().is_some())
}

fn xdg_with(key: &str, fallback: PathBuf, invoking: bool) -> PathBuf {
    if invoking {
        return fallback;
    }
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The home of the person who started the program is read from the
    /// account, by name or by uid, so a scan started through sudo still
    /// finds the folders of that person instead of the folders of root.
    #[test]
    fn the_home_of_the_invoking_account_is_found() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                      htoz:x:1000:1000::/home/htoz:/bin/bash\n";
        assert_eq!(
            home_in_passwd(passwd, "htoz"),
            Some(PathBuf::from("/home/htoz"))
        );
        assert_eq!(
            home_in_passwd(passwd, "1000"),
            Some(PathBuf::from("/home/htoz"))
        );
        assert_eq!(home_in_passwd(passwd, "missing"), None);
        assert_eq!(home_in_passwd(passwd, "root"), Some(PathBuf::from("/root")));
    }

    /// Under sudo or pkexec the home of the invoking account wins over the
    /// HOME of root and the XDG variables of root are ignored.
    #[test]
    fn the_invoking_account_wins_over_the_root_environment() {
        assert_eq!(
            home_from(
                Some(PathBuf::from("/home/htoz")),
                Some(std::ffi::OsString::from("/root"))
            ),
            Some(PathBuf::from("/home/htoz"))
        );
        assert_eq!(
            home_from(None, Some(std::ffi::OsString::from("/home/htoz"))),
            Some(PathBuf::from("/home/htoz"))
        );
        assert_eq!(home_from(None, Some(std::ffi::OsString::new())), None);
        assert_eq!(home_from(None, None), None);
        let fallback = PathBuf::from("/home/htoz/.config");
        assert_eq!(
            xdg_with("PATH", fallback.clone(), true),
            fallback,
            "the XDG variable of root was read"
        );
        let expected = std::env::var_os("PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| fallback.clone());
        assert_eq!(xdg_with("PATH", fallback, false), expected);
    }
}

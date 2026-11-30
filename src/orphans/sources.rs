//! The folders of the home that the orphan scan reads.
//!
//! Split from the scan so the list of roots can grow without lengthening the
//! module that classifies what is left behind. A root is only a real folder:
//! a link would lead the cleanup to a place that is not the home of the user.

use std::path::{Path, PathBuf};

/// The roots of the scan, oldest convention first.
///
/// `xdg` resolves a variable to its fallback. The caller decides which
/// variables to ignore under elevated rights, where they belong to another
/// user.
pub fn roots(home: &Path, xdg: impl Fn(&str, PathBuf) -> PathBuf) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (key, fallback) in [
        ("XDG_CONFIG_HOME", home.join(".config")),
        ("XDG_DATA_HOME", home.join(".local/share")),
        ("XDG_CACHE_HOME", home.join(".cache")),
        // The state of an application is neither its configuration nor its
        // data: a program that is gone leaves those folders behind as well.
        ("XDG_STATE_HOME", home.join(".local/state")),
    ] {
        let path = xdg(key, fallback);
        if real_dir(&path) && !roots.contains(&path) {
            roots.push(path);
        }
    }
    // The private home of a Flatpak application has the application ID as
    // its name, and Snap keeps the data of every snap under `~/snap`. Both
    // are left behind by a removal without a purge.
    for path in [home.join(".var/app"), home.join("snap")] {
        if real_dir(&path) && !roots.contains(&path) {
            roots.push(path);
        }
    }
    roots
}

/// True when the path is a directory and not a link to one.
pub fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_dir())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("vanish-sources-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn the_state_folder_is_scanned_like_the_other_conventions() {
        let home = temp("state");
        for folder in [".config", ".local/share", ".cache", ".local/state"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let found = roots(&home, |_, fallback| fallback);
        assert!(found.contains(&home.join(".local/state")));
        assert_eq!(found.len(), 4);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_link_is_never_a_root() {
        let home = temp("link");
        let other = temp("elsewhere");
        std::os::unix::fs::symlink(&other, home.join(".config")).unwrap();
        let found = roots(&home, |_, fallback| fallback);
        assert!(!found.contains(&home.join(".config")));
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }
}

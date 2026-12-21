//! The folders an AppImage keeps beside its file.
//!
//! The runtime of an AppImage can use a private home or a private
//! configuration folder next to the file: `Name.AppImage.home` and
//! `Name.AppImage.config`. They live outside the XDG folders, so the scan of
//! the home never saw them. A folder is only offered when the AppImage file
//! itself is gone: while the file is there, the folder belongs to an
//! application that is still installed.
//!
//! Only direct children of the usual portable folders are read, never the
//! whole home, and a link is skipped like everywhere else in the scan.

use std::path::{Path, PathBuf};

/// The home folders where a portable application is usually kept.
const DIRS: &[&str] = &[
    "Applications",
    "AppImages",
    "apps",
    ".local/bin",
    "bin",
    "Downloads",
    "Desktop",
    "Games",
    "GOG Games",
    "opt",
];

/// The portable folders of `home`, whether they exist or not.
pub(super) fn dirs(home: &Path) -> Vec<PathBuf> {
    DIRS.iter().map(|name| home.join(name)).collect()
}

/// The data folders of the home whose AppImage is gone.
pub fn leftovers() -> Vec<(PathBuf, String)> {
    // The same home as the rest of the scan: under sudo or pkexec the
    // environment of root is not the home of the person who asked.
    let Some(home) = super::home::home() else {
        return Vec::new();
    };
    leftovers_in(&dirs(&home))
}

/// The same over known portable folders, so a test uses its own home.
fn leftovers_in(dirs: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut found: Vec<(PathBuf, String)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(base) = portable_base(name) else {
                continue;
            };
            // The AppImage is still there: the folder is its data, not a
            // leftover of an application that is gone.
            if dir.join(&base).exists() {
                continue;
            }
            if !found.iter().any(|(seen, _)| seen == &path) {
                found.push((path, base));
            }
        }
    }
    found
}

/// The AppImage file name behind `name.home` or `name.config`, when the name
/// is one of the two portable folders of the AppImage runtime.
pub(super) fn portable_base(name: &str) -> Option<String> {
    let base = name
        .strip_suffix(".home")
        .or_else(|| name.strip_suffix(".config"))?;
    if base.is_empty() {
        return None;
    }
    if !base.to_ascii_lowercase().ends_with(".appimage") {
        return None;
    }
    Some(base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let path =
                std::env::temp_dir().join(format!("vanish-portable-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Temp(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_the_house_of_a_missing_appimage_is_offered() {
        let temp = Temp::new("missing");
        std::fs::create_dir_all(temp.0.join("Gone.AppImage.home")).unwrap();
        std::fs::create_dir_all(temp.0.join("Gone.AppImage.config")).unwrap();
        std::fs::create_dir_all(temp.0.join("Here.AppImage.home")).unwrap();
        std::fs::write(temp.0.join("Here.AppImage"), b"app").unwrap();
        // A folder that belongs to no AppImage, and a file with a name that
        // looks like one, are never offered.
        std::fs::create_dir_all(temp.0.join("notes.home")).unwrap();
        std::fs::write(temp.0.join("Other.AppImage.home"), b"not a folder").unwrap();

        let found = leftovers_in(std::slice::from_ref(&temp.0));
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found
            .iter()
            .any(|(path, base)| base == "Gone.AppImage" && path.ends_with("Gone.AppImage.home")));
        assert!(found
            .iter()
            .any(|(path, base)| base == "Gone.AppImage" && path.ends_with("Gone.AppImage.config")));
    }

    #[test]
    fn the_portable_folders_of_a_home_find_the_leftover_beside_its_appimage() {
        let temp = Temp::new("home");
        let apps = temp.0.join("Applications");
        std::fs::create_dir_all(apps.join("Gone.AppImage.home")).unwrap();
        let found = leftovers_in(&dirs(&temp.0));
        assert_eq!(
            found,
            vec![(apps.join("Gone.AppImage.home"), "Gone.AppImage".to_string())]
        );
    }

    #[test]
    fn a_link_is_not_a_folder_to_move() {
        let temp = Temp::new("link");
        std::fs::create_dir_all(temp.0.join("Real.Home")).unwrap();
        std::os::unix::fs::symlink(temp.0.join("Real"), temp.0.join("Gone.AppImage.home")).unwrap();
        assert!(leftovers_in(std::slice::from_ref(&temp.0)).is_empty());
    }

    #[test]
    fn a_name_without_the_appimage_extension_is_not_a_portable_folder() {
        assert_eq!(
            portable_base("Foo.AppImage.home"),
            Some("Foo.AppImage".into())
        );
        assert_eq!(
            portable_base("Foo.appimage.config"),
            Some("Foo.appimage".into())
        );
        assert_eq!(portable_base("Foo.home"), None);
        assert_eq!(portable_base("Foo.AppImage"), None);
        assert_eq!(portable_base(".home"), None);
    }
}

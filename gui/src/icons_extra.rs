//! The icons of the file-based backends: snaps, and the programs whose
//! only record is a launcher on the desktop (AppImages and programs
//! installed by hand).
//!
//! These backends have no package manager to list their files, so the icon
//! is read where the desktop keeps it: in the folder it is installed in
//! for a snap, and in the `Icon=` of the desktop entry that starts the
//! program for the others.

use std::path::{Path, PathBuf};

use vanish_buster_core::pkg::Package;

use crate::icons::{home_file, icon_name, is_picture, resolve_icon, theme_icon};

/// The icon of a snap, in the folder it is installed in.
pub(crate) fn icon_from_snap(name: &str) -> Option<String> {
    let root = format!("/snap/{name}/current");
    if let Some(path) = theme_icon(&root, name) {
        return Some(path);
    }
    let user = format!("{}/snap/{}/current", home_file(".local"), name);
    if let Some(path) = theme_icon(&user, name) {
        return Some(path);
    }
    // The icons snap puts on the desktop: `<name>_<version>.png`.
    let folder = "/var/lib/snapd/desktop/icons";
    if let Ok(entries) = std::fs::read_dir(folder) {
        let prefix = format!("{name}_");
        for entry in entries.flatten() {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            if !file.starts_with(&prefix) || !is_picture(&file) {
                continue;
            }
            let path = entry.path();
            if path.is_file() {
                return Some(path.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// The icon of an AppImage or a manually installed program, from the
/// desktop entry that starts it.
pub(crate) fn icon_from_desktop(package: &Package) -> Option<String> {
    icon_from_desktop_in(package, &application_dirs())
}

/// The same over known folders of desktop entries, so a test uses its own.
fn icon_from_desktop_in(package: &Package, dirs: &[PathBuf]) -> Option<String> {
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if !starts_this_program(&text, &path, package) {
                continue;
            }
            if let Some(icon) = icon_name(&text) {
                if let Some(found) = resolve_icon(&icon) {
                    return Some(found);
                }
            }
        }
    }
    resolve_icon(&package.name)
}

/// The folders where a launcher of the user lives.
fn application_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from(home_file(".local/share/applications")),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ]
}

/// True when the desktop entry starts this program: its `Exec=` is the
/// program file (or has its file name), or, for a program installed by
/// hand, the entry itself is the program's record and carries its name.
fn starts_this_program(text: &str, desktop: &Path, package: &Package) -> bool {
    if package.backend == "manual" {
        if let Some(stem) = desktop.file_stem().and_then(|stem| stem.to_str()) {
            if stem == package.name || stem == package.display {
                return true;
            }
        }
    }
    let Some(target) = package.path.as_deref() else {
        return false;
    };
    let Some(exec) = exec_program(text) else {
        return false;
    };
    exec == target || file_name(&exec) == file_name(target)
}

fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// The program of a desktop entry: the first word of `Exec=`, skipping the
/// `env VAR=value` prefix an entry may carry.
fn exec_program(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some(value) = line.trim().strip_prefix("Exec=") else {
            continue;
        };
        for token in value.split_whitespace() {
            let token = token.trim_matches('"');
            if token.contains('=') && !token.starts_with('/') {
                continue;
            }
            return Some(token.to_string());
        }
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use vanish_buster_core::pkg::Package;

    fn setup(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vanish-desktop-icons-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let apps = dir.join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        let picture = dir.join("program.png");
        std::fs::write(&picture, b"png").unwrap();
        (dir, picture)
    }

    #[test]
    fn the_launcher_of_an_appimage_names_its_icon() {
        let (dir, picture) = setup("appimage");
        std::fs::write(
            dir.join("applications/demo.desktop"),
            format!(
                "[Desktop Entry]\nExec=/opt/Demo.AppImage %U\nIcon={}\n",
                picture.display()
            ),
        )
        .unwrap();
        let mut package = Package::new("appimage", "Demo");
        package.path = Some("/opt/Demo.AppImage".to_string());
        let found = icon_from_desktop_in(&package, std::slice::from_ref(&dir.join("applications")));
        assert_eq!(found.as_deref(), Some(picture.to_string_lossy().as_ref()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_launcher_of_another_program_is_not_this_icon() {
        let (dir, picture) = setup("other");
        std::fs::write(
            dir.join("applications/other.desktop"),
            format!(
                "[Desktop Entry]\nExec=/opt/Other %U\nIcon={}\n",
                picture.display()
            ),
        )
        .unwrap();
        let mut package = Package::new("manual", "vanish-nonexistent-xyz");
        package.path = Some("/opt/Demo".to_string());
        let found = icon_from_desktop_in(&package, std::slice::from_ref(&dir.join("applications")));
        assert_ne!(found.as_deref(), Some(picture.to_string_lossy().as_ref()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A file in the home follows the home the scan resolves for the user.
    #[test]
    fn a_file_of_the_user_follows_the_resolved_home() {
        if let Some(home) = vanish_buster_core::orphans::home() {
            let home = home.to_string_lossy();
            let expected = format!("{}/.local/share", home.trim_end_matches('/'));
            assert_eq!(home_file(".local/share"), expected);
        }
    }
}

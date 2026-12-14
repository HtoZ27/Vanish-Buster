//! The desktop entries that can claim a folder: where they live, and
//! whether the program they start is still on the machine.
//!
//! An entry whose program is gone is not proof that its application is
//! installed, so it must not keep a leftover folder from the scan.

use std::fs;
use std::path::{Path, PathBuf};

use super::{home::home, names::shell_words};

/// The places a desktop entry can live.
pub(super) fn desktop_dirs() -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = Vec::new();
    if let Some(home) = home() {
        directories.push(home.join(".local/share/applications"));
    }
    if let Some(data) = std::env::var_os("XDG_DATA_DIRS") {
        for directory in std::env::split_paths(&data) {
            directories.push(directory.join("applications"));
        }
    } else {
        directories.push(PathBuf::from("/usr/local/share/applications"));
        directories.push(PathBuf::from("/usr/share/applications"));
    }
    // Flatpak and Snap keep their exported entries apart from the data
    // directories of the system.
    directories.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    directories.push(PathBuf::from("/var/lib/snapd/desktop/applications"));
    if let Some(home) = home() {
        directories.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    directories
}

/// True when the file is a desktop entry, whatever the case of its extension.
pub(super) fn is_desktop_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("desktop"))
}

/// True when a desktop entry names a program that is still on the machine.
///
/// The entry of an AppImage points into `/tmp/.mount_...`, which is gone
/// after the program closes. Such an entry is not proof that the application
/// is installed, and the folder it names may be a leftover. A hidden entry
/// is still an entry of an installed application: `Hidden=true` only takes
/// the icon out of the menu.
pub(super) fn desktop_entry_is_alive(text: &str) -> bool {
    let mut exec: Option<&str> = None;
    let mut try_exec: Option<&str> = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Exec" => exec = Some(value),
            "TryExec" => try_exec = Some(value),
            _ => {}
        }
    }
    if let Some(program) = try_exec.map(str::trim).filter(|value| !value.is_empty()) {
        if program_exists(program) {
            return true;
        }
    }
    exec.and_then(exec_program)
        .map(|program| program_exists(&program))
        .unwrap_or(false)
}

/// The program of an `Exec` line, with `env` and its assignments taken away.
fn exec_program(value: &str) -> Option<String> {
    for word in shell_words(value) {
        if word == "env" || word.starts_with('%') {
            continue;
        }
        if word.contains('=') && !word.starts_with('/') {
            continue;
        }
        if word.starts_with('-') {
            continue;
        }
        return Some(word);
    }
    None
}

/// True when the program is a path that exists or a name on the path.
fn program_exists(program: &str) -> bool {
    let program = program.trim();
    if program.is_empty() {
        return false;
    }
    // A desktop entry may name the program with the home of the user in
    // front. `Path::exists` does not expand either form, and treating a live
    // entry as stale would offer the folder of an installed program.
    if let Some(rest) = program
        .strip_prefix("~/")
        .or_else(|| program.strip_prefix("$HOME/"))
    {
        return home().is_some_and(|home| home.join(rest).exists());
    }
    if program == "~" || program == "$HOME" {
        return home().is_some();
    }
    if program.contains('/') {
        return Path::new(program).exists();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|directory| directory.join(program).exists())
}

/// True when the file can be run by its owner, its group or anyone.
pub(super) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

/// True when the file is an AppImage, whatever the case of its extension.
pub(super) fn is_appimage(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("appimage"))
        .unwrap_or(false)
}

/// The snap name in a file such as `firefox_4500.snap`.
///
/// Snap keeps one file per installed revision; the number after the last
/// underscore is the revision, not part of the name.
pub(super) fn snap_name_from_file(file: &str) -> Option<&str> {
    let stem = file.strip_suffix(".snap")?;
    let (name, revision) = stem.rsplit_once('_')?;
    if name.is_empty()
        || revision.is_empty()
        || !revision.chars().all(|character| character.is_ascii_digit())
    {
        return None;
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hidden entry with a program that still exists belongs to an
    /// installed application; only an entry whose program is gone is stale.
    #[test]
    fn a_hidden_entry_with_a_program_is_not_stale() {
        let program = std::env::current_exe().expect("a test binary has a path");
        let text = format!("[Desktop Entry]\nHidden=true\nExec={}\n", program.display());
        assert!(desktop_entry_is_alive(&text));
        assert!(!desktop_entry_is_alive(
            "[Desktop Entry]\nExec=/nonexistent/vanish-buster-test\n"
        ));
    }

    /// The file of a snap carries its revision after the last underscore.
    #[test]
    fn the_snap_file_names_the_installed_snap() {
        assert_eq!(snap_name_from_file("firefox_4500.snap"), Some("firefox"));
        assert_eq!(snap_name_from_file("my-snap_12.snap"), Some("my-snap"));
        assert_eq!(snap_name_from_file("firefox.snap"), None);
        assert_eq!(snap_name_from_file("firefox_latest.snap"), None);
    }

    /// The extension of a desktop entry is not case sensitive, as in the
    /// reference script. An entry written `Foo.DESKTOP` is still an entry.
    #[test]
    fn the_extension_of_a_desktop_entry_is_not_case_sensitive() {
        assert!(is_desktop_file(Path::new("/tmp/Foo.desktop")));
        assert!(is_desktop_file(Path::new("/tmp/Foo.DESKTOP")));
        assert!(!is_desktop_file(Path::new("/tmp/Foo.desktop.bak")));
    }
}

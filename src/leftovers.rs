//! The files an application leaves in the home of the user.
//!
//! A package manager removes the files it owns. The settings, the cache and
//! the data that a program writes in the home of the user belong to no
//! package, so no package manager removes them: `apt purge` removes the
//! configuration files under `/etc`, not `~/.config`. The same is true for an
//! AppImage or for a program built by hand.
//!
//! This module finds the folders that carry the name of the program. It never
//! guesses a shared folder: only the places of the desktop conventions are
//! looked at, a folder must exist, and it must be a real folder and not a
//! link. The caller decides whether to delete them; the removal is only
//! offered with an explicit confirmation.

use std::path::PathBuf;

use crate::pkg::Package;

/// The folders of the user that belong to the application.
///
/// The list is empty when the application has no folder of its own. A folder
/// that is not named after the application is never returned: the settings of
/// a program are not guessed from what another program may use.
pub fn user_data_dirs(package: &Package) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let Some(home) = std::env::var_os("HOME") else {
        return dirs;
    };
    let home = PathBuf::from(home);
    if home.as_os_str().is_empty() {
        return dirs;
    }

    // The places of the desktop conventions. `~/.var/app` holds the data of
    // a Flatpak application and `~/snap` the data of a Snap.
    let roots = [
        home.join(".config"),
        home.join(".local/share"),
        home.join(".local/state"),
        home.join(".cache"),
        home.join(".var/app"),
        home.join("snap"),
    ];

    for id in ids(package) {
        for root in &roots {
            let path = root.join(&id);
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            // A link is left alone: deleting it would either leave the data
            // or, worse, reach a folder that is not the one of the program.
            if !meta.file_type().is_dir() {
                continue;
            }
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        }
    }
    dirs
}

/// The names the folder of the application may carry.
fn ids(package: &Package) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut base = package.name.trim().to_string();
    if base.is_empty() {
        return names;
    }
    // An AppImage is named after its file, with the extension of the format.
    for suffix in [".AppImage", ".appimage"] {
        if let Some(stripped) = base.strip_suffix(suffix) {
            base = stripped.to_string();
            break;
        }
    }

    // An AppImage file often carries the version and the architecture of the
    // release: `Obsidian-1.5.12-x86_64.AppImage` keeps its settings in
    // `~/.config/obsidian`. Only the end of the name is taken apart, and the
    // remaining name is used only when it is still a name of its own.
    let mut forms: Vec<String> = vec![base.clone()];
    let mut parts: Vec<&str> = base.split('-').collect();
    while parts.len() > 1 {
        let last = parts[parts.len() - 1];
        if looks_like_version(last) || looks_like_arch(last) {
            parts.pop();
        } else {
            break;
        }
    }
    let stripped = parts.join("-");
    if !stripped.is_empty() && stripped != base {
        forms.push(stripped);
    }

    for form in forms {
        add(&mut names, &form);
        let lower = form.to_ascii_lowercase();
        add(&mut names, &lower);
        add(&mut names, &lower.replace(' ', "-"));
    }
    names
}

/// Add a name when it can be a folder of its own.
fn add(names: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if !safe_name(name) {
        return;
    }
    if !names.iter().any(|existing| existing == name) {
        names.push(name.to_string());
    }
}

/// True when the name is a folder name and not a path.
fn safe_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 128 || name == "." || name == ".." {
        return false;
    }
    if name.starts_with('.') || name.contains('/') || name.contains('\\') || name.contains('\0') {
        return false;
    }
    // A program called after one of these would name a folder that belongs to
    // every program, not to it.
    const SHARED: &[&str] = &[
        "app",
        "applications",
        "bin",
        "cache",
        "config",
        "data",
        "desktop",
        "documents",
        "downloads",
        "home",
        "lib",
        "local",
        "opt",
        "share",
        "snap",
        "state",
        "tmp",
        "var",
    ];
    !SHARED.contains(&name.to_ascii_lowercase().as_str())
}

/// True when the last part of a file name looks like a version.
fn looks_like_version(part: &str) -> bool {
    let part = part.trim_start_matches('v');
    if part.is_empty() {
        return false;
    }
    let mut digits = 0usize;
    let mut separators = 0usize;
    for c in part.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if matches!(c, '.' | '_' | '-') {
            separators += 1;
        } else {
            return false;
        }
    }
    digits > 0 && (separators > 0 || part.len() <= 4)
}

/// True when the last part of a file name names an architecture.
fn looks_like_arch(part: &str) -> bool {
    matches!(
        part.to_ascii_lowercase().as_str(),
        "x86_64"
            | "x86-64"
            | "amd64"
            | "aarch64"
            | "arm64"
            | "i386"
            | "i686"
            | "armhf"
            | "armv7l"
            | "noarch"
            | "universal"
            | "linux"
            | "appimage"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_an_appimage_gives_the_name_of_its_folder() {
        let package = Package::new("appimage", "Obsidian-1.5.12-x86_64.AppImage");
        let names = ids(&package);
        assert!(names.contains(&"Obsidian".to_string()), "{names:?}");
        assert!(names.contains(&"obsidian".to_string()), "{names:?}");
    }

    #[test]
    fn a_name_that_belongs_to_every_program_is_not_a_folder() {
        for name in ["cache", ".config", "share", "../home", "a/b"] {
            let package = Package::new("manual", name);
            assert!(ids(&package).is_empty(), "{name} gave {:?}", ids(&package));
        }
    }

    #[test]
    fn a_desktop_name_with_spaces_has_the_two_forms() {
        let package = Package::new("manual", "Brave Browser");
        let names = ids(&package);
        assert!(names.contains(&"Brave Browser".to_string()));
        assert!(names.contains(&"brave-browser".to_string()));
    }
}

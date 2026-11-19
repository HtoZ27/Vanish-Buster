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
        // The browsers keep their profiles apart from the configuration
        // directory, under the name of the browser.
        home.join(".mozilla"),
        home.join(".thunderbird"),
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

/// The process of the application that is running, if there is one.
///
/// A settings folder is deleted only when the program that writes it is
/// closed: a running program would recreate the folder, or crash on the
/// files that vanished under it. The answer names the process so that the
/// window can say what to close.
pub fn running_process(package: &Package) -> Option<String> {
    let ids = ids(package);
    if ids.is_empty() && package.path.is_none() {
        return None;
    }
    let entries = std::fs::read_dir("/proc").ok()?;
    let own = std::process::id();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == own {
            continue;
        }
        if let Ok(exe) = std::fs::read_link(entry.path().join("exe")) {
            let exe_text = exe.to_string_lossy();
            if let Some(target) = &package.path {
                if exe_text == target.as_str() || exe_text.starts_with(&format!("{target}/")) {
                    return Some(format!("{} (pid {pid})", process_name(&exe)));
                }
            }
            if let Some(name) = exe.file_name().and_then(|n| n.to_str()) {
                if ids.iter().any(|id| id.eq_ignore_ascii_case(name)) {
                    return Some(format!("{name} (pid {pid})"));
                }
            }
        }
        // An AppImage runs from a temporary mount: its executable is not the
        // file the user sees. The command line still names the file, so it
        // is read too, and only the exact path of the package is accepted.
        if let Some(target) = &package.path {
            if let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) {
                let mut parts = cmdline.split(|b| *b == 0);
                if let Some(first) = parts.next() {
                    if first == target.as_bytes() {
                        let name = std::path::Path::new(target)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(target);
                        return Some(format!("{name} (pid {pid})"));
                    }
                }
            }
        }
    }
    None
}

/// Refuse to delete the data of an application that is running, or a folder
/// that the system mounts from somewhere else.
///
/// Called just before the trash commands run, not only when the question is
/// drawn: a program can be started while the confirmation is open.
pub fn check_user_data(package: &Package) -> Result<(), String> {
    let dirs = user_data_dirs(package);
    if dirs.is_empty() {
        return Ok(());
    }
    if let Some(process) = running_process(package) {
        return Err(format!(
            "'{}' is running ({process}); close it before removing its data",
            package.display
        ));
    }
    for dir in dirs {
        if is_mount_point(&dir) {
            return Err(format!(
                "{} is a mount point of another filesystem; its contents are not removed",
                dir.display()
            ));
        }
        if !under_home(&dir) {
            return Err(format!(
                "{} is outside the home of the user; it is not removed",
                dir.display()
            ));
        }
    }
    Ok(())
}

/// True when the path is the place another filesystem is mounted.
///
/// The table of mounts is the authority: a bind mount keeps the device of
/// its parent, so comparing device numbers alone would delete the contents
/// of a filesystem mounted there. The device comparison stays as a fallback
/// for a system whose table cannot be read.
fn is_mount_point(path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wanted = canonical.as_os_str().as_bytes();
    if let Ok(mountinfo) = std::fs::read("/proc/self/mountinfo") {
        for line in mountinfo.split(|byte| *byte == b'\n') {
            let fields: Vec<&[u8]> = line
                .split(|byte| *byte == b' ')
                .filter(|field| !field.is_empty())
                .collect();
            if let Some(field) = fields.get(4) {
                if decode_mount_field(field) == wanted {
                    return true;
                }
            }
        }
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    match std::fs::metadata(parent) {
        Ok(parent) => meta.dev() != parent.dev(),
        Err(_) => false,
    }
}

/// Decode the octal escapes of a field of `/proc/self/mountinfo`.
///
/// The kernel writes a space, a tab, a newline and a backslash as `\040`,
/// `\011`, `\012` and `\134`; every other byte is written as it is.
fn decode_mount_field(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut i = 0;
    while i < field.len() {
        if field[i] == b'\\' && i + 3 < field.len() {
            let digits = &field[i + 1..i + 4];
            if digits.iter().all(|byte| (b'0'..=b'7').contains(byte)) {
                let value = (digits[0] - b'0') * 64 + (digits[1] - b'0') * 8 + (digits[2] - b'0');
                out.push(value);
                i += 4;
                continue;
            }
        }
        out.push(field[i]);
        i += 1;
    }
    out
}

/// True when the path is inside the home of the user.
fn under_home(path: &std::path::Path) -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return false;
    };
    let home = PathBuf::from(home);
    !home.as_os_str().is_empty() && path.starts_with(&home)
}

/// The name of a process from the path of its executable.
fn process_name(exe: &std::path::Path) -> String {
    exe.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("process")
        .to_string()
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

    // A flatpak names its application with the vendor in front:
    // `org.gnome.Nautilus` keeps its data in `~/.config/nautilus`. The last
    // part is the application, unless it is a word that only says what kind
    // of application it is; then the part before it is the name. The vendor
    // itself is never tried: `~/.config/gnome` is not the folder of one
    // application.
    if base.contains('.') {
        let parts: Vec<&str> = base.split('.').filter(|part| !part.is_empty()).collect();
        if parts.len() >= 2 {
            let last = parts[parts.len() - 1];
            let before = parts[parts.len() - 2];
            if !generic_part(last) {
                forms.push(last.to_string());
            } else if !generic_part(before) {
                forms.push(before.to_string());
            }
        }
    }

    for form in forms {
        add(&mut names, &form);
        let lower = form.to_ascii_lowercase();
        add(&mut names, &lower);
        add(&mut names, &lower.replace(' ', "-"));
        add(&mut names, &lower.replace(' ', ""));
        // The data folder of some programs starts with a capital: `Code`
        // for the editor, `Signal` for the messenger.
        let mut title = form.chars();
        if let Some(first) = title.next() {
            let mut capital = first.to_uppercase().collect::<String>();
            capital.push_str(title.as_str());
            add(&mut names, &capital);
        }
    }
    names
}

/// True when the last part of a dotted name says only what kind of thing the
/// application is, and the name is the part before it.
fn generic_part(part: &str) -> bool {
    matches!(
        part.to_ascii_lowercase().as_str(),
        "app"
            | "application"
            | "client"
            | "desktop"
            | "electron"
            | "launcher"
            | "stable"
            | "beta"
            | "nightly"
            | "bin"
    )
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

    #[test]
    fn a_flatpak_name_gives_the_name_behind_the_vendor() {
        let package = Package::new("flatpak", "org.gnome.Nautilus");
        let names = ids(&package);
        assert!(names.contains(&"Nautilus".to_string()), "{names:?}");
        assert!(names.contains(&"nautilus".to_string()), "{names:?}");
        // The vendor is not a folder of this application.
        assert!(!names.contains(&"gnome".to_string()), "{names:?}");

        let package = Package::new("flatpak", "com.spotify.Client");
        let names = ids(&package);
        assert!(names.contains(&"spotify".to_string()), "{names:?}");
        assert!(!names.contains(&"client".to_string()), "{names:?}");
    }

    #[test]
    fn the_folder_that_starts_with_a_capital_is_found() {
        let package = Package::new("manual", "code");
        let names = ids(&package);
        assert!(names.contains(&"Code".to_string()), "{names:?}");
    }

    #[test]
    fn a_mount_field_is_decoded_the_way_the_kernel_writes_it() {
        assert_eq!(decode_mount_field(b"/home/a\\040b"), b"/home/a b");
        assert_eq!(decode_mount_field(b"/a\\134b"), b"/a\\b");
        assert_eq!(decode_mount_field(b"/plain"), b"/plain");
    }

    #[test]
    fn the_table_of_mounts_names_the_real_mount_points() {
        assert!(is_mount_point(std::path::Path::new("/")));
        assert!(is_mount_point(std::path::Path::new("/proc")));
    }
}

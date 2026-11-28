//! AppImage backend: applications installed outside any package manager.

use std::path::{Path, PathBuf};

use crate::pkg::{Package, RemoveOpts};
use crate::proc::Cmd;

use super::Backend;

/// AppImage backend.
pub struct AppImageBackend;

/// True when the path belongs to the files of the user.
///
/// The home of the user is asked at the moment of the call: a path that is
/// not under it belongs to the system, and only its package manager or an
/// explicit root removal may take it.
fn in_home(path: &str) -> bool {
    match std::env::var("HOME") {
        // Compared by path components, not by text: a home `/home/user`
        // must not claim `/home/user2` with it.
        Ok(home) if !home.is_empty() => Path::new(path).starts_with(Path::new(&home)),
        _ => false,
    }
}

/// Directories that commonly hold AppImages.
fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for sub in [
            "Applications",
            "AppImages",
            "apps",
            "bin",
            ".local/bin",
            "Desktop",
        ] {
            dirs.push(home.join(sub));
        }
    }
    for p in ["/opt", "/usr/local/bin", "/usr/local/games"] {
        dirs.push(PathBuf::from(p));
    }
    dirs
}

/// Directories that hold desktop entries.
fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_DIRS") {
        for p in std::env::split_paths(&xdg) {
            dirs.push(p.join("applications"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/share/applications"));
    }
    dirs
}

impl Backend for AppImageBackend {
    fn id(&self) -> &'static str {
        "appimage"
    }

    fn label(&self) -> &'static str {
        "APPIMAGE (self-contained applications)"
    }

    fn available(&self) -> bool {
        true
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        let mut packages: Vec<Package> = Vec::new();
        let mut seen: Vec<String> = Vec::new();

        // 1. AppImage files sitting in the usual directories.
        for dir in candidate_dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !is_appimage(&path) {
                    continue;
                }
                let abs = path.to_string_lossy().to_string();
                if seen.contains(&abs) {
                    continue;
                }
                seen.push(abs.clone());

                let mut pkg = Package::new("appimage", file_name(&path));
                pkg.version = "-".to_string();
                pkg.description = "AppImage (standalone application)".to_string();
                pkg.path = Some(abs);
                pkg.size_kb = file_size_kb(&path);
                pkg.origin = dir.to_string_lossy().to_string();
                packages.push(pkg);
            }
        }

        // 2. Desktop entries that launch an AppImage.
        for dir in desktop_dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let content = match std::fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let Some(target) = appimage_in_desktop(&content) else {
                    continue;
                };
                let target_path = PathBuf::from(&target);
                if !target_path.is_absolute() {
                    continue;
                }
                let abs = target_path.to_string_lossy().to_string();
                // A desktop entry often points at an AppImage that the file
                // scan has already found. Keep one row for the application
                // and remember the launcher there, so removing it removes
                // both the binary and the entry.
                let desktop = path.to_string_lossy().to_string();
                if attach_launcher(&mut packages, &abs, &desktop) {
                    continue;
                }
                if seen.contains(&abs) {
                    continue;
                }
                seen.push(abs.clone());

                let mut pkg = Package::new("appimage", desktop_name(&content, &path));
                pkg.version = "-".to_string();
                pkg.description = desktop_comment(&content);
                pkg.path = Some(abs);
                pkg.origin = desktop.clone();
                pkg.meta = Some(desktop);
                pkg.size_kb = file_size_kb(&target_path);
                packages.push(pkg);
            }
        }

        packages.sort_by(|a, b| a.name.cmp(&b.name));

        // A file that a package manager owns belongs to that package, even
        // when its name ends in `.AppImage`. Reporting it here would let this
        // backend delete a file the package manager still lists.
        let asked: Vec<String> = packages
            .iter()
            .flat_map(|package| [package.path.clone(), package.meta.clone()])
            .flatten()
            .collect();
        let owned = crate::ownership::owned_by_packages(&asked);
        packages.retain(|package| {
            !package
                .path
                .as_ref()
                .is_some_and(|path| owned.contains(path))
        });
        for package in &mut packages {
            if package
                .meta
                .as_ref()
                .is_some_and(|launcher| owned.contains(launcher))
            {
                // The launcher belongs to a package: the file of the
                // application is removed, the entry of the package is kept.
                package.meta = None;
            }
        }
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let path = match &pkg.path {
            Some(p) => p.clone(),
            None => return cmds,
        };
        let is_dir = Path::new(&path).is_dir();

        // An AppImage in the home is a file of the user: it goes to the
        // trash, where the desktop can bring it back. One that sits in /opt
        // or /usr/local belongs to the system and is removed with the
        // privilege of its folder.
        if in_home(&path) {
            cmds.push(Cmd::to_trash(&path));
        } else if is_dir {
            cmds.push(Cmd::new("rm", &["-rf", "--", path.as_str()], true));
        } else {
            cmds.push(Cmd::new("rm", &["-f", "--", path.as_str()], true));
        }

        // Remove the desktop entry that launched it, with the privilege of
        // the directory that holds the entry rather than of the binary: a
        // launcher in the home must not require root just because the
        // AppImage itself sits in /opt.
        let mut launcher_dir: Option<String> = None;
        if let Some(desktop) = &pkg.meta {
            // The icons the launcher named are part of the application: a
            // removal that leaves them behind leaves a ghost in the menu of
            // the next application that takes the same name.
            for icon in icons_for(desktop) {
                if in_home(&icon) {
                    cmds.push(Cmd::to_trash(&icon));
                } else if !crate::ownership::is_owned(&icon) {
                    cmds.push(Cmd::new("rm", &["-f", "--", icon.as_str()], true));
                }
            }
            if in_home(desktop) {
                cmds.push(Cmd::to_trash(desktop));
            } else {
                cmds.push(Cmd::new("rm", &["-f", "--", desktop.as_str()], true));
            }
            if let Some(parent) = Path::new(desktop).parent() {
                launcher_dir = Some(parent.to_string_lossy().to_string());
            }
        }

        // Refresh the desktop database of the directory that held the
        // launcher so it disappears from the menu at once. A package found
        // only as a file has no launcher and needs no refresh.
        if let Some(dir) = launcher_dir {
            if std::fs::metadata("/usr/bin/update-desktop-database").is_ok() {
                let dir_root = !in_home(&dir);
                cmds.push(Cmd::new(
                    "update-desktop-database",
                    &[dir.as_str()],
                    dir_root,
                ));
            }
        }

        // The data of the user is moved to the trash by the caller, once the
        // program is known to be closed.
        cmds
    }

    fn supports_clean_deps(&self) -> bool {
        false
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Home
    }

    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        let mut lines: Vec<String> = Vec::new();
        if let Some(path) = &pkg.path {
            lines.push(path.clone());
        }
        if let Some(desktop) = &pkg.meta {
            lines.push(format!("the launcher {desktop}"));
        }
        if opts.purge {
            for dir in crate::leftovers::user_data_dirs(pkg) {
                lines.push(dir.to_string_lossy().to_string());
            }
        }
        if lines.is_empty() {
            lines.push("unknown".to_string());
        }
        Ok(lines)
    }
}

/// Remember the launcher of an AppImage that is already in the list.
///
/// The file scan and the desktop scan can find the same application. One row
/// remains, and the launcher is kept on it so that a removal deletes both.
fn attach_launcher(packages: &mut [Package], target: &str, desktop: &str) -> bool {
    let Some(existing) = packages
        .iter_mut()
        .find(|p| p.path.as_deref() == Some(target))
    else {
        return false;
    };
    if existing.meta.is_none() {
        existing.meta = Some(desktop.to_string());
    }
    true
}

/// True when the path points at an AppImage file.
fn is_appimage(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase().ends_with(".appimage"))
        .unwrap_or(false)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("appimage")
        .to_string()
}

fn file_size_kb(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len() / 1024).unwrap_or(0)
}

/// Extract the AppImage path from a desktop entry.
pub fn appimage_in_desktop(content: &str) -> Option<String> {
    for line in content.lines() {
        let line = line.trim();
        let rest = match line
            .strip_prefix("Exec=")
            .or_else(|| line.strip_prefix("TryExec="))
        {
            Some(rest) => rest,
            None => continue,
        };
        for part in desktop_words(rest) {
            if part.to_ascii_lowercase().ends_with(".appimage") {
                return Some(part);
            }
        }
    }
    None
}

/// The words of a desktop-entry command line, with the quoting of the
/// specification.
///
/// A path with a space is written between double quotes; splitting on spaces
/// would cut it in two and lose the application.
fn desktop_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The icon files a desktop entry names.
///
/// An icon is either an absolute path or a name the icon theme resolves. The
/// usual theme folders are looked at, and only the files that exist are
/// returned: the caller deletes them.
fn icons_for(desktop: &str) -> Vec<String> {
    let content = match std::fs::read_to_string(desktop) {
        Ok(content) => content,
        Err(_) => return Vec::new(),
    };
    let Some(icon) = field(&content, "Icon") else {
        return Vec::new();
    };
    let icon = icon.trim();
    if icon.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<String> = Vec::new();
    if icon.starts_with('/') {
        if Path::new(icon).exists() {
            found.push(icon.to_string());
        }
        return found;
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join(".local/share/icons"));
        roots.push(home.join(".icons"));
    }
    roots.push(PathBuf::from("/usr/share/icons"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));

    let extensions = ["png", "svg", "xpm"];
    for root in roots {
        if root.ends_with("pixmaps") || root.ends_with(".icons") {
            for extension in extensions {
                let path = root.join(format!("{icon}.{extension}"));
                if path.exists() {
                    push_unique(&mut found, path);
                }
            }
            continue;
        }
        // `<theme>/<size>/apps/<name>.<extension>`
        let Ok(themes) = std::fs::read_dir(&root) else {
            continue;
        };
        for theme in themes.flatten() {
            let Ok(sizes) = std::fs::read_dir(theme.path()) else {
                continue;
            };
            for size in sizes.flatten() {
                let apps = size.path().join("apps");
                if !apps.is_dir() {
                    continue;
                }
                for extension in extensions {
                    let path = apps.join(format!("{icon}.{extension}"));
                    if path.exists() {
                        push_unique(&mut found, path);
                    }
                }
            }
        }
    }
    found
}

/// Add a path once.
fn push_unique(list: &mut Vec<String>, path: PathBuf) {
    let text = path.to_string_lossy().to_string();
    if !list.contains(&text) {
        list.push(text);
    }
}

/// A field of the desktop entry.
fn field(content: &str, key: &str) -> Option<String> {
    let wanted = format!("{key}=");
    for line in content.lines() {
        if let Some(rest) = line.trim().strip_prefix(wanted.as_str()) {
            let value = rest.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// The `Name=` field of a desktop entry.
pub fn desktop_name(content: &str, path: &Path) -> String {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Name=") {
            return rest.trim().to_string();
        }
    }
    path.file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("appimage")
        .to_string()
}

/// The `Comment=` field of a desktop entry.
pub fn desktop_comment(content: &str) -> String {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Comment=") {
            let c = rest.trim();
            if !c.is_empty() {
                return c.to_string();
            }
        }
    }
    "AppImage (standalone application)".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_only_shares_the_name_of_the_home_is_not_the_home() {
        let home = std::env::var("HOME").expect("the home of the test");
        assert!(in_home(&format!("{home}/Applications/TestNote.AppImage")));
        assert!(!in_home(&format!("{home}2/Applications/TestNote.AppImage")));
    }

    #[test]
    fn an_appimage_in_the_home_is_moved_to_the_trash() {
        let home = std::env::var("HOME").expect("the home of the test");
        let mut package = Package::new("appimage", "TestNote-1.0.AppImage");
        package.path = Some(format!("{home}/Applications/TestNote-1.0.AppImage"));

        let cmds = AppImageBackend.remove_cmds(&package, RemoveOpts::default());

        assert_eq!(cmds.len(), 1);
        assert!(cmds[0].trash, "a file of the user must go to the trash");
        assert_eq!(
            cmds[0].args[0],
            format!("{home}/Applications/TestNote-1.0.AppImage")
        );
    }

    #[test]
    fn a_desktop_entry_attaches_to_the_file_found_first() {
        let mut packages = vec![Package::new("appimage", "TestNote-1.0.AppImage")];
        packages[0].path = Some("/home/user/Applications/TestNote-1.0.AppImage".to_string());

        let attached = attach_launcher(
            &mut packages,
            "/home/user/Applications/TestNote-1.0.AppImage",
            "/home/user/.local/share/applications/testnote.desktop",
        );

        assert!(attached);
        assert_eq!(packages.len(), 1);
        assert_eq!(
            packages[0].meta.as_deref(),
            Some("/home/user/.local/share/applications/testnote.desktop")
        );
    }

    #[test]
    fn a_second_launcher_keeps_the_first() {
        let mut packages = vec![Package::new("appimage", "TestNote-1.0.AppImage")];
        packages[0].path = Some("/home/user/Applications/TestNote-1.0.AppImage".to_string());
        let first = "/home/user/.local/share/applications/testnote.desktop";
        let second = "/home/user/Desktop/testnote.desktop";
        let target = packages[0].path.clone().unwrap();

        assert!(attach_launcher(&mut packages, &target, first));
        assert!(attach_launcher(&mut packages, &target, second));

        assert_eq!(packages[0].meta.as_deref(), Some(first));
    }

    #[test]
    fn an_unknown_target_is_not_attached() {
        let mut packages = Vec::new();
        assert!(!attach_launcher(
            &mut packages,
            "/tmp/Missing.AppImage",
            "/tmp/missing.desktop"
        ));
    }

    /// The file scan and the desktop-entry scan meet in one row, and that one
    /// row removes both the file and its launcher.
    #[test]
    fn a_file_and_its_desktop_entry_are_one_removal() {
        let home = std::env::var("HOME").expect("the home of the test");
        let target = format!("{home}/Applications/TestNote-1.0.AppImage");
        let launcher = format!("{home}/.local/share/applications/testnote.desktop");
        let mut packages = vec![Package::new("appimage", "TestNote-1.0.AppImage")];
        packages[0].path = Some(target.clone());

        assert!(attach_launcher(&mut packages, &target, &launcher));
        assert_eq!(packages.len(), 1);

        let commands = AppImageBackend.remove_cmds(&packages[0], RemoveOpts::default());
        assert!(commands[0].trash);
        assert_eq!(commands[0].args[0], target);
        assert!(
            commands
                .iter()
                .any(|cmd| cmd.args.iter().any(|arg| arg == launcher.as_str())),
            "the launcher of the one row must be removed too"
        );
    }

    /// The same file name in two folders names two installations. Both stay
    /// in the list and each removal names only its own path.
    #[test]
    fn two_files_with_the_same_name_are_two_installations() {
        let mut first = Package::new("appimage", "Tool-1.0.AppImage");
        first.path = Some("/home/user/Applications/Tool-1.0.AppImage".to_string());
        let mut second = Package::new("appimage", "Tool-1.0.AppImage");
        second.path = Some("/opt/Tool-1.0.AppImage".to_string());

        assert_eq!(first.name, second.name);
        assert_ne!(first.identity(), second.identity());
        assert!(!first.same_installation(&second));

        let first_cmds = AppImageBackend.remove_cmds(&first, RemoveOpts::default());
        let second_cmds = AppImageBackend.remove_cmds(&second, RemoveOpts::default());
        let first_path = first.path.as_deref().unwrap();
        let second_path = second.path.as_deref().unwrap();
        assert!(first_cmds
            .iter()
            .any(|cmd| cmd.args.iter().any(|arg| arg == first_path)));
        assert!(second_cmds
            .iter()
            .any(|cmd| cmd.args.iter().any(|arg| arg == second_path)));
        assert!(!first_cmds
            .iter()
            .any(|cmd| cmd.args.iter().any(|arg| arg == second_path)));
    }
}

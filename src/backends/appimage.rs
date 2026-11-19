//! AppImage backend: applications installed outside any package manager.

use std::path::{Path, PathBuf};

use crate::pkg::{Package, RemoveOpts};
use crate::proc::Cmd;

use super::Backend;

/// AppImage backend.
pub struct AppImageBackend;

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
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let path = match &pkg.path {
            Some(p) => p.clone(),
            None => return cmds,
        };
        let home = std::env::var("HOME").unwrap_or_default();
        let needs_root = !path.starts_with(home.as_str());
        let is_dir = Path::new(&path).is_dir();

        if is_dir {
            cmds.push(Cmd::new("rm", &["-rf", "--", path.as_str()], needs_root));
        } else {
            cmds.push(Cmd::new("rm", &["-f", "--", path.as_str()], needs_root));
        }

        // Remove the desktop entry that launched it, with the privilege of
        // the directory that holds the entry rather than of the binary: a
        // launcher in the home must not require root just because the
        // AppImage itself sits in /opt.
        let mut launcher_dir: Option<String> = None;
        if let Some(desktop) = &pkg.meta {
            let desktop_root = !desktop.starts_with(home.as_str());
            cmds.push(Cmd::new(
                "rm",
                &["-f", "--", desktop.as_str()],
                desktop_root,
            ));
            if let Some(parent) = Path::new(desktop).parent() {
                launcher_dir = Some(parent.to_string_lossy().to_string());
            }
        }

        // Refresh the desktop database of the directory that held the
        // launcher so it disappears from the menu at once. A package found
        // only as a file has no launcher and needs no refresh.
        if let Some(dir) = launcher_dir {
            if std::fs::metadata("/usr/bin/update-desktop-database").is_ok() {
                let dir_root = !dir.starts_with(home.as_str());
                cmds.push(Cmd::new(
                    "update-desktop-database",
                    &[dir.as_str()],
                    dir_root,
                ));
            }
        }

        // An AppImage is a file and nothing else; the settings and the cache
        // it writes in the home belong to no package manager. They are
        // removed only when the user asked for the settings to go as well.
        if opts.purge {
            for dir in crate::leftovers::user_data_dirs(pkg) {
                let path = dir.to_string_lossy().to_string();
                cmds.push(Cmd::new("rm", &["-rf", "--", path.as_str()], false));
            }
        }
        cmds
    }

    fn supports_clean_deps(&self) -> bool {
        false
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
        if let Some(rest) = line.strip_prefix("Exec=") {
            for part in rest.split_whitespace() {
                if part.to_ascii_lowercase().ends_with(".appimage") {
                    return Some(part.trim_matches('"').to_string());
                }
            }
        } else if let Some(rest) = line.strip_prefix("TryExec=") {
            if rest.to_ascii_lowercase().ends_with(".appimage") {
                return Some(rest.trim_matches('"').to_string());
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
}

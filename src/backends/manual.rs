//! Manual / source backend: programs installed outside every package manager.
//!
//! What this finds: a program built from a tarball and installed with
//! `make install`, a binary taken from a release on GitHub, something pip or
//! npm put in place by hand, an application dropped into `/opt`. None of them
//! is known to any package manager, so nothing but this backend can remove
//! them.
//!
//! The rule is to report a program only when nothing in the system knows it:
//! a file owned by a package (`dpkg -S` / `rpm -qf`) belongs to that package
//! and is left to its own backend. What is found here is shown in the
//! interface with the exact path of every file that the removal will delete.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::pkg::{Package, RemoveOpts};
use crate::proc::Cmd;

use super::Backend;

/// Manual / source backend.
pub struct ManualBackend;

/// Turn the found files into rows, leaving what another manager owns to it.
///
/// One question asks about all the paths, so the answer is a set rather than
/// a query per file. Keeping this apart makes it possible to test the rule
/// with a fixture instead of a package database.
fn packages_from_candidates(candidates: Vec<Candidate>, owned: &HashSet<String>) -> Vec<Package> {
    let mut packages: Vec<Package> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    for candidate in candidates {
        if owned.contains(&candidate.target) || taken.contains(&candidate.target) {
            continue;
        }
        taken.push(candidate.target.clone());
        let target = PathBuf::from(&candidate.target);
        let mut pkg = Package::new("manual", candidate.name);
        pkg.version = "-".to_string();
        pkg.description = candidate.description;
        pkg.path = Some(candidate.target);
        pkg.origin = candidate.origin;
        // The desktop entry goes with the program.
        pkg.meta = candidate.launcher;
        pkg.size_kb = size_kb(&target);
        packages.push(pkg);
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    // Two programs with the same name in two folders are two programs: the
    // path tells them apart, and dropping one of them would hide an
    // installation that no other backend can remove.
    packages
}

/// The paths, among the ones given, that a package manager of this machine
/// owns.
///
/// The work is done by [`crate::ownership`], which knows dpkg, rpm, pacman
/// and apk: a file owned by the package manager of Arch or Alpine is as much
/// owned as one of Debian, and reporting it as a program installed by hand
/// would let this backend delete it behind the package manager's back.
fn owned_by_packages(paths: &[String]) -> HashSet<String> {
    crate::ownership::owned_by_packages(paths)
}

/// Paths that are never touched, whatever the situation.
fn forbidden(path: &Path) -> bool {
    let keep = [
        "/usr/bin",
        "/bin",
        "/sbin",
        "/usr/sbin",
        "/usr/lib",
        "/lib",
        "/usr/lib64",
        "/lib64",
        "/usr/share",
        "/etc",
        "/var/lib",
        "/boot",
        "/usr/src",
        "/proc",
        "/sys",
        "/dev",
    ];
    for prefix in keep {
        if path == Path::new(prefix) || path.starts_with(prefix) {
            return true;
        }
    }
    false
}

/// True when the path is in the home of the user, where no root is needed.
fn in_home(path: &str) -> bool {
    match std::env::var("HOME") {
        // Compared by path components, not by text: a home `/home/user`
        // must not claim `/home/user2` with it.
        Ok(home) if !home.is_empty() => Path::new(path).starts_with(Path::new(&home)),
        _ => false,
    }
}

/// Directories that hold desktop entries.
///
/// The one of the system is left out on purpose: what a package installs
/// belongs to that package, and asking about a hundred entries that are all
/// owned costs seconds, while the entries of the programs installed by hand
/// are in the other two.
fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs
}

/// Directories where a program installed by hand ends up.
fn program_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/bin"));
    }
    dirs.push(PathBuf::from("/opt"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.push(PathBuf::from("/usr/local/games"));
    dirs
}

/// Folders of the desktop that hold no program of their own.
const NOT_PROGRAMS: &[&str] = &[
    "applications",
    "mime",
    "fonts",
    "trash",
    "dbus-1",
    "gvfs-metadata",
    "xorg",
    "colour",
    "icc",
    "info",
    "locale",
    "man",
    "pixmaps",
    "sounds",
    "themes",
    "flatpak",
    "snap",
];

/// True when the name is a folder of the desktop and not a program.
fn is_desktop_folder(name: &str) -> bool {
    if name.starts_with("__") || name.starts_with('.') {
        return true;
    }
    NOT_PROGRAMS.contains(&name.to_ascii_lowercase().as_str())
}

/// The first word of the `Exec=` line, without the fields of the desktop
/// entry (`%U`, `%f`...).
fn exec_program(content: &str) -> Option<String> {
    for line in content.lines() {
        let line = line.trim();
        let rest = match line.strip_prefix("Exec=") {
            Some(rest) => rest,
            None => continue,
        };
        let program = rest
            .split_whitespace()
            .find(|part| !part.starts_with('%') && !part.contains('='))?;
        let program = program.trim_matches('"').to_string();
        if !program.is_empty() {
            return Some(program);
        }
    }
    None
}

/// Something installed by hand that the program found: a program, and where
/// it came from.
struct Candidate {
    /// The path of the program itself.
    target: String,
    /// The name it is shown by.
    name: String,
    /// What it is.
    description: String,
    /// The desktop entry that launches it, when there is one.
    launcher: Option<String>,
    /// The folder it was found in.
    origin: String,
}

/// A field of the desktop entry: `Name=` by default.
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

/// Size of a file or of a whole folder, in KiB.
fn size_kb(path: &Path) -> u64 {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(_) => return 0,
    };
    if !meta.is_dir() {
        return meta.len() / 1024;
    }
    // A folder: what it takes, without following the links out of it.
    let mut total = meta.len();
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            total += size_kb(&entry.path());
        }
    }
    total / 1024
}

impl Backend for ManualBackend {
    fn id(&self) -> &'static str {
        "manual"
    }

    fn label(&self) -> &'static str {
        "SOURCE / MANUAL (built or downloaded by hand)"
    }

    fn available(&self) -> bool {
        true
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        // Every candidate is gathered first, then one single question tells
        // which of them a package manager already owns. Asking as the files
        // are found would mean a process per file.
        let mut candidates: Vec<Candidate> = Vec::new();

        // 1. Desktop entries whose program no package manager knows.
        for dir in desktop_dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let content = match std::fs::read_to_string(&path) {
                    Ok(content) => content,
                    Err(_) => continue,
                };
                let Some(program) = exec_program(&content) else {
                    continue;
                };
                // What another backend already reports.
                if program.to_ascii_lowercase().ends_with(".appimage") {
                    continue;
                }
                if program.starts_with("/var/lib/flatpak") || program.starts_with("/snap") {
                    continue;
                }
                let target = PathBuf::from(&program);
                if forbidden(&target) || !target.exists() {
                    continue;
                }
                candidates.push(Candidate {
                    target: program,
                    name: field(&content, "Name").unwrap_or_else(|| {
                        path.file_stem()
                            .and_then(|n| n.to_str())
                            .unwrap_or("program")
                            .to_string()
                    }),
                    description: field(&content, "Comment")
                        .unwrap_or_else(|| "program installed by hand".to_string()),
                    launcher: Some(path.to_string_lossy().to_string()),
                    origin: path.to_string_lossy().to_string(),
                });
            }
        }

        // 2. The programs put in the local folders by a build or by a
        //    download, and 3. a folder per application under /opt.
        for dir in program_dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(name) => name.to_string(),
                    None => continue,
                };
                if name.starts_with('.') || is_desktop_folder(&name) {
                    continue;
                }
                if forbidden(&path) {
                    continue;
                }
                // Only what can be run: a file with an extension that is not
                // executable is data, not a program.
                if !is_binary(&path) && path.extension().is_some() {
                    continue;
                }
                // A binary of its own: what a build or a download from GitHub
                // leaves. The scripts of pip or npm are left out: the tool
                // that put them there is the one that takes them away.
                if !path.is_dir() && !is_binary(&path) {
                    continue;
                }
                candidates.push(Candidate {
                    target: path.to_string_lossy().to_string(),
                    name,
                    description: if path.is_dir() {
                        "application installed by hand".to_string()
                    } else {
                        "program installed by hand".to_string()
                    },
                    launcher: None,
                    origin: dir.to_string_lossy().to_string(),
                });
            }
        }

        // One question for all the paths.
        let asked: Vec<String> = candidates.iter().map(|c| c.target.clone()).collect();
        let owned = owned_by_packages(&asked);
        Ok(packages_from_candidates(candidates, &owned))
    }

    fn remove_cmds(&self, pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let Some(path) = pkg.path.clone() else {
            return cmds;
        };
        // A program in the home is a file of the user: it goes to the
        // trash, where the desktop can bring it back. One outside the home
        // belongs to the system and is removed with the privilege of its
        // folder.
        let is_dir = Path::new(&path).is_dir();
        if in_home(&path) {
            cmds.push(Cmd::to_trash(&path));
        } else if is_dir {
            cmds.push(Cmd::new("rm", &["-rf", "--", path.as_str()], true));
        } else {
            cmds.push(Cmd::new("rm", &["-f", "--", path.as_str()], true));
        }

        // The desktop entry that launched it, with the privilege of the
        // folder that holds it rather than of the program: a launcher in the
        // home must not require root just because the program sits in /opt.
        let mut launcher_dir: Option<String> = None;
        if let Some(desktop) = &pkg.meta {
            if in_home(desktop) {
                cmds.push(Cmd::to_trash(desktop));
            } else {
                cmds.push(Cmd::new("rm", &["-f", "--", desktop.as_str()], true));
            }
            if let Some(parent) = Path::new(desktop).parent() {
                launcher_dir = Some(parent.to_string_lossy().to_string());
            }
        }

        // The menu forgets it at once. The database of the folder that held
        // the launcher is refreshed, not the one of the system: refreshing a
        // folder nobody changed is a write to `/usr/share` for nothing.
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

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Home
    }

    /// What the removal will delete, for the screen that asks to confirm.
    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        if let Some(path) = &pkg.path {
            lines.push(path.clone());
            if Path::new(path).is_dir() {
                lines.push(format!("everything inside {path}"));
            }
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

/// True when the file is a compiled program.
///
/// What `make install` and a release downloaded from GitHub leave is a binary
/// of its own; what pip or npm leaves is a script. Both are installed by hand,
/// but only the first is a program of its own, and reporting the scripts as
/// programs would bury the real thing.
fn is_binary(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    use std::io::Read;
    let mut magic = [0u8; 4];
    match std::fs::File::open(path) {
        Ok(mut file) => file.read_exact(&mut magic).is_ok() && &magic == b"\x7fELF",
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A temporary folder, deleted at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let path = std::env::temp_dir().join(format!("vanish-buster-test-{name}"));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("the folder of the test");
            Temp(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_folder_that_only_shares_the_name_of_the_home_is_not_the_home() {
        let home = std::env::var("HOME").expect("the home of the test");
        assert!(in_home(&format!("{home}/.local/bin/tool")));
        assert!(!in_home(&format!("{home}2/.local/bin/tool")));
    }

    #[test]
    fn a_program_in_the_home_is_moved_to_the_trash() {
        let home = std::env::var("HOME").expect("the home of the test");
        let mut package = Package::new("manual", "tool");
        package.path = Some(format!("{home}/.local/bin/tool"));

        let cmds = ManualBackend.remove_cmds(&package, RemoveOpts::default());

        assert_eq!(cmds.len(), 1);
        assert!(cmds[0].trash, "a file of the user must go to the trash");
        assert_eq!(cmds[0].args[0], format!("{home}/.local/bin/tool"));
    }

    #[test]
    fn a_path_the_system_needs_is_never_touched() {
        assert!(forbidden(Path::new("/usr/bin")));
        assert!(forbidden(Path::new("/usr/bin/apt")));
        assert!(forbidden(Path::new("/usr/lib/x86_64-linux-gnu/libc.so")));
        assert!(forbidden(Path::new("/etc/passwd")));
        // Where a program installed by hand lives.
        assert!(!forbidden(Path::new("/opt/app")));
        assert!(!forbidden(Path::new("/usr/local/bin/app")));
    }

    #[test]
    fn a_compiled_program_and_a_script_are_told_apart() {
        let temp = Temp::new("binary");
        let binary = temp.path().join("tool");
        let script = temp.path().join("tool.sh");
        // The magic of a program of its own, and a script that says what runs it.
        std::fs::write(&binary, b"\x7fELF\x02\x01\x01\x00rest").unwrap();
        std::fs::write(&script, b"#!/bin/sh\necho hello\n").unwrap();

        assert!(is_binary(&binary));
        assert!(!is_binary(&script));
        assert!(!is_binary(temp.path()));
    }

    #[test]
    fn the_folders_of_the_desktop_are_not_programs() {
        assert!(is_desktop_folder("applications"));
        assert!(is_desktop_folder("__pycache__"));
        assert!(is_desktop_folder(".hidden"));
        assert!(!is_desktop_folder("tuxpaint"));
        assert!(!is_desktop_folder("bin"));
    }

    #[test]
    #[ignore = "host integration: asks the real package managers of this machine"]
    fn a_path_a_package_owns_is_reported_as_owned() {
        // A path that does not exist belongs to nothing.
        assert!(owned_by_packages(&["/no/such/path/here".to_string()]).is_empty());
        assert!(owned_by_packages(&[]).is_empty());

        // The paths differ between distributions: Alpine has no /usr/bin/ls,
        // only /bin/ls, and its tools are links to BusyBox. Ask about several
        // families at once and require the package manager to know at least
        // one of them.
        let probes = [
            "/usr/bin/ls",
            "/bin/ls",
            "/usr/bin/cat",
            "/bin/cat",
            "/bin/busybox",
            "/sbin/apk",
        ];
        let asked: Vec<String> = probes.iter().map(|path| path.to_string()).collect();
        let owned = owned_by_packages(&asked);
        assert!(
            !owned.is_empty(),
            "none of {probes:?} was recognized by a package manager"
        );
        // Asking for many paths at once is the same as asking one by one.
        for path in &owned {
            assert!(owned_by_packages(std::slice::from_ref(path)).contains(path));
        }
    }

    fn candidate(name: &str, target: &str) -> Candidate {
        Candidate {
            target: target.to_string(),
            name: name.to_string(),
            description: "program installed by hand".to_string(),
            launcher: None,
            origin: "/opt".to_string(),
        }
    }

    /// A file that a package owns belongs to that package. Reporting it here
    /// would give the user two ways to delete the same file.
    #[test]
    fn a_path_a_package_owns_is_not_a_manual_program() {
        let owned: HashSet<String> = ["/usr/bin/ls".to_string()].into_iter().collect();
        let packages = packages_from_candidates(
            vec![
                candidate("ls", "/usr/bin/ls"),
                candidate("tool", "/opt/tool"),
            ],
            &owned,
        );

        let paths: Vec<&str> = packages
            .iter()
            .map(|pkg| pkg.path.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(paths, vec!["/opt/tool"]);
    }

    /// Two programs with the same name in two folders are two rows. The
    /// folder is part of the identity, so removing one never hides the other.
    #[test]
    fn two_programs_with_the_same_name_are_two_rows() {
        let packages = packages_from_candidates(
            vec![
                candidate("Tool", "/opt/one/Tool"),
                candidate("Tool", "/opt/two/Tool"),
            ],
            &HashSet::new(),
        );

        assert_eq!(packages.len(), 2);
        assert_ne!(packages[0].identity(), packages[1].identity());
        assert!(!packages[0].same_installation(&packages[1]));
    }
}

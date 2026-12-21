//! The folders that an application left in the home of the user.
//!
//! A package manager removes the files it owns, and a Flatpak removes the
//! sandbox it made. What stays is the configuration, the data and the cache
//! that the program wrote in the home of the user: `~/.config/name`,
//! `~/.local/share/name`, `~/.local/state/name`, `~/.cache/name`, a Flatpak
//! application in `~/.var/app/id`, and the data of a snap in `~/snap/name`.
//! When the program is gone those folders stay for ever, because no package
//! owns them.
//!
//! The scan is deliberately conservative. It names a folder only when **no
//! installed application claims the name**: the names of the packages, of the
//! Flatpak and Snap applications, of the desktop entries, of the programs on
//! the path and of the portable applications of the user are all taken into
//! account. A name that any one of them owns is never offered, even when
//! several applications share the folder: a shared folder is not an orphan.
//!
//! Nothing here deletes anything. The scan only names the folders and their
//! size; the interface asks, and the removal moves the chosen folders to the
//! trash of the desktop.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::pkg::Package;

mod cache;
mod desktop;
mod home;
mod names;
mod portable;
mod shared;
mod sources;

use desktop::{
    desktop_dirs, desktop_entry_is_alive, is_appimage, is_desktop_file, is_executable,
    snap_name_from_file,
};
use home::{cache_root, data_root};
pub use home::{home, xdg_root};
use names::{fold, generic, normalize, shell_words, trim_known_suffix, words};
use shared::{
    looks_like_architecture, looks_like_file, pretty_name, shared_name, umbrella, vendor,
};

/// Why a folder is only a guess, and not a proven leftover.
///
/// The distinction matters to the user: a bare `?` says that the folder is
/// uncertain, but not why. The graphical interface writes the matching
/// sentence beside the folder, so every mark has a reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// The private home of a Flatpak application that is not installed.
    Flatpak,
    /// The data folder of a snap that is not installed.
    Snap,
    /// A cache folder with no configuration or data folder of the same name.
    Cache,
}

impl Doubt {
    /// The translation key of the sentence that explains the mark.
    pub fn key(self) -> &'static str {
        match self {
            Doubt::Flatpak => "orphans.reason.flatpak",
            Doubt::Snap => "orphans.reason.snap",
            Doubt::Cache => "orphans.reason.cache",
        }
    }
}

/// One folder of the home that no installed application claims.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leftover {
    /// The name shown to the user, taken from the folder.
    pub app: String,
    /// The folder itself.
    pub path: PathBuf,
    /// The size on disk in KiB, filled in after the folder is shown.
    pub size_kb: u64,
    /// False until the size is measured; the window shows a waiting mark.
    pub size_known: bool,
    /// The reason the folder is only a guess, or nothing when it is a proven
    /// leftover.
    ///
    /// A folder of the cache that has no folder of the same name among the
    /// configuration and the data of the applications is only a guess: a
    /// work folder and a cache of an application look the same there. The
    /// same is true of a Flatpak sandbox and of the data of a snap, which may
    /// hold saves or sign-ins. Such a folder is shown with its reason, and it
    /// is never ticked by itself.
    pub possible: Option<Doubt>,
}

/// What one scan found.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// The folders, largest first.
    pub leftovers: Vec<Leftover>,
    /// The folders that could not be read, with the reason.
    pub errors: Vec<String>,
}

/// The names of the installed applications, as one set.
///
/// Built once for a scan, and again before a removal: an application that was
/// installed while the question was open must keep its folder.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    names: HashSet<String>,
    /// The same names with their separators kept, lower case. They are used
    /// for the boundary-aware prefix match: `libreoffice-writer` and the
    /// folder `libreoffice` share a name at a separator, while `code` and
    /// the folder `codeblocks` do not.
    folded: HashSet<String>,
}

impl Installed {
    /// Read every name an installed application may own.
    pub fn new(packages: &[Package]) -> Self {
        let mut installed = Installed::default();
        for package in packages {
            installed.add_package(package);
        }
        installed.add_flatpak_installations();
        installed.add_snap_installations();
        installed.add_desktop_entries();
        installed.add_programs();
        installed.add_portable_apps();
        installed
    }

    /// True when an installed application owns the name of the folder.
    ///
    /// The comparison is on the name alone, never on the content: a folder
    /// named `Vita3K` belongs to Vita3K, whatever it holds. A name shorter
    /// than four letters is only accepted when it matches exactly, so that a
    /// folder called `ice` is not hidden by a program called `service`. A
    /// longer name is also accepted when one name begins the other at a
    /// separator: `libreoffice` keeps `libreoffice-writer`, and the other way
    /// round, while `code` never keeps `codeblocks`.
    pub fn claims(&self, name: &str) -> bool {
        self.owner(name).is_some()
    }

    /// The installed name that keeps a folder, or nothing when it is free.
    ///
    /// The name is returned for the diagnostics of the scan: a folder that
    /// was not offered can say which installed application kept it.
    pub fn owner(&self, name: &str) -> Option<String> {
        let candidate = normalize(name);
        if candidate.is_empty() || shared_name(&candidate) {
            return Some("the desktop".to_string());
        }
        if self.names.contains(&candidate) {
            return Some(candidate);
        }
        if self.alias_claims(&candidate) {
            return Some("an application that shares the folder".to_string());
        }
        // A colon in a folder name is the architecture of a package, not a
        // word boundary: `libkf5activities5:amd64` must not keep the folder
        // of `libkf5activities5:i386`. Exact matching above handles the same
        // package; a prefix would hide another architecture.
        if name.contains(':') {
            return None;
        }
        self.prefix_owner(&fold(name))
    }

    /// The installed name that begins the folder name, or that the folder
    /// name begins, at a separator.
    ///
    /// The shorter name must have at least four letters, as in the reference
    /// script; the character after it must be a separator or the end of the
    /// name. This keeps the useful matches (`firefox` / `firefox-esr`,
    /// `libreoffice` / `libreoffice-writer`) and rejects the accidental ones
    /// (`code` / `codeblocks`). An umbrella name such as `gnome` or `google`
    /// never keeps every folder that starts with it: the meta package may be
    /// installed while the application itself is gone.
    fn prefix_owner(&self, candidate: &str) -> Option<String> {
        if candidate.chars().count() < 4 {
            return None;
        }
        for known in &self.folded {
            let known_len = known.chars().count();
            if known_len < 4 {
                continue;
            }
            if let Some(rest) = candidate.strip_prefix(known.as_str()) {
                if (rest.is_empty() || rest.starts_with('-')) && !umbrella(known) {
                    return Some(known.clone());
                }
            }
            if let Some(rest) = known.strip_prefix(candidate) {
                if rest.is_empty() || rest.starts_with('-') {
                    return Some(known.clone());
                }
            }
        }
        None
    }

    /// Folders whose name is not the name of the application that owns them.
    ///
    /// Brave keeps its profile in `BraveSoftware`, Microsoft Edge and Visual
    /// Studio Code share `Microsoft`, and the JetBrains tools share
    /// `JetBrains`. The folder is kept when any one of the owners is
    /// installed, and offered only when none of them is.
    fn alias_claims(&self, name: &str) -> bool {
        const ALIASES: &[(&str, &[&str])] = &[
            ("bravesoftware", &["brave"]),
            (
                "microsoft",
                &[
                    "code",
                    "vscode",
                    "microsoftedge",
                    "msedge",
                    "teams",
                    "msteams",
                    "skype",
                ],
            ),
            (
                "jetbrains",
                &[
                    "jetbrains",
                    "intellij",
                    "pycharm",
                    "webstorm",
                    "clion",
                    "goland",
                    "rider",
                    "phpstorm",
                    "rubymine",
                    "datagrip",
                    "androidstudio",
                ],
            ),
            ("qterminalorg", &["qterminal"]),
        ];
        for (folder, owners) in ALIASES {
            if *folder != name {
                continue;
            }
            for owner in *owners {
                if self
                    .names
                    .iter()
                    .any(|known| known == owner || known.starts_with(owner))
                {
                    return true;
                }
            }
        }
        false
    }

    fn add_package(&mut self, package: &Package) {
        self.add_name(&package.name);
        self.add_name(&package.display);
        self.add_name(&package.native_id);
        if let Some(path) = &package.path {
            self.add_path(path);
        }
    }

    fn add_name(&mut self, raw: &str) {
        let raw = raw.trim();
        if raw.is_empty() {
            return;
        }
        // Both the whole name and the name without its build suffix are
        // kept: the package `google-chrome-stable` owns the folder
        // `google-chrome`, and the folder `google-chrome-stable` too.
        self.insert(raw);
        if let Some(name) = trim_known_suffix(raw) {
            self.insert(&name);
        }
        // A package named with its architecture keeps the folder of its
        // plain name: `libkf5activities5:amd64` owns `libkf5activities5`.
        if let Some((name, architecture)) = raw.rsplit_once(':') {
            if looks_like_architecture(architecture) {
                self.insert(name);
            }
        }
        // A Flatpak names its application with the vendor in front:
        // `org.gnome.Nautilus` keeps its data in `~/.config/nautilus`, and
        // `org.azahar_emu.Azahar` in `~/.config/azahar-emu`. Every part is
        // taken except the vendor and the words that say what kind of
        // application it is; the vendor is never used, because `gnome` is
        // not the folder of one program. The parts without the vendor are
        // also joined, because `org.telegram.desktop` keeps its data in
        // `TelegramDesktop` and `com.google.Chrome` in `google-chrome`.
        if raw.contains('.') {
            let mut joined = String::new();
            for (position, part) in raw.split('.').enumerate() {
                if part.is_empty() {
                    continue;
                }
                // Only the first part is the vendor of the identifier; a
                // later `desktop` belongs to the name of the application.
                if position > 0 || !vendor(part) {
                    joined.push_str(part);
                }
                if position == 0 || part.contains('-') || vendor(part) || generic(part) {
                    continue;
                }
                self.insert(part);
            }
            if !joined.is_empty() {
                self.insert(&joined);
            }
        }
    }

    fn add_path(&mut self, path: &str) {
        let path = Path::new(path);
        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            self.add_name(name);
        }
        if let Some(name) = path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
        {
            self.add_name(name);
        }
    }

    /// The Flatpak applications that are installed on disk.
    ///
    /// The command of Flatpak may be missing while its applications stay,
    /// and its list can fail; the folders of the installations are the
    /// ground truth of which application ID is installed, so the private
    /// home of a Flatpak in `~/.var/app` is never offered while its
    /// application is still there.
    fn add_flatpak_installations(&mut self) {
        let mut directories = vec![PathBuf::from("/var/lib/flatpak/app")];
        if let Some(data) = data_root() {
            directories.push(data.join("flatpak/app"));
        }
        for directory in directories {
            let Ok(entries) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                if name.starts_with('.') || !entry.path().is_dir() {
                    continue;
                }
                self.add_name(&name);
            }
        }
    }

    /// The Snap applications that are installed on disk.
    ///
    /// The `snap` command may be missing while its applications stay, and its
    /// list can fail. The snap files and the mounted snap folders are the
    /// ground truth, so the data of a snap in `~/snap` is never offered while
    /// its application is still there.
    fn add_snap_installations(&mut self) {
        if let Ok(entries) = fs::read_dir("/var/lib/snapd/snaps") {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Some(snap) = snap_name_from_file(name) {
                        self.add_name(snap);
                    }
                }
            }
        }
        if let Ok(entries) = fs::read_dir("/snap") {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                if name.starts_with('.') || !path.is_dir() {
                    continue;
                }
                // A mounted snap has a `current` link to its revision. The
                // `bin` directory and the empty mount points do not.
                if path.join("current").exists() {
                    self.add_name(&name);
                }
            }
        }
    }

    /// The desktop entries of the machine, installed and user made.
    ///
    /// A desktop entry is the proof that an application is installed even
    /// when no package manager knows it: an AppImage, a program built by
    /// hand, a game. The name of the entry, the name of its program and the
    /// name of its icon are all taken.
    fn add_desktop_entries(&mut self) {
        for directory in desktop_dirs() {
            let Ok(entries) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !is_desktop_file(&path) {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                // An entry whose program is gone is a stale entry: it is not
                // proof that the application is installed, and the folder it
                // names may be a leftover. The AppImage mounts under `/tmp`
                // are the usual case.
                if !desktop_entry_is_alive(&text) {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                    self.add_name(stem);
                }
                for line in text.lines() {
                    let line = line.trim();
                    let Some((key, value)) = line.split_once('=') else {
                        continue;
                    };
                    match key {
                        "Name" | "Name[en]" | "TryExec" | "StartupWMClass" | "Icon" => {
                            self.add_name(value);
                        }
                        "Exec" => self.add_exec(value),
                        _ => {}
                    }
                }
            }
        }
    }

    /// The programs of the path, and the places a portable program lives.
    fn add_programs(&mut self) {
        if let Some(path) = std::env::var_os("PATH") {
            for directory in std::env::split_paths(&path) {
                self.add_directory_names(&directory, 1, false);
            }
        }
        if let Some(home) = home() {
            self.add_directory_names(&home.join(".local/bin"), 1, false);
            self.add_directory_names(&home.join("bin"), 1, false);
        }
        self.add_directory_names(Path::new("/snap/bin"), 1, false);
    }

    /// The portable applications of the user: AppImages, unpacked programs
    /// and games. Their folder carries the name of the program, and that name
    /// must keep its data.
    fn add_portable_apps(&mut self) {
        let Some(home) = home() else {
            return;
        };
        for directory in [
            home.join("Applications"),
            home.join("Downloads"),
            home.join("Desktop"),
            home.join("Games"),
            home.join("GOG Games"),
            home.join("opt"),
            PathBuf::from("/opt"),
        ] {
            self.add_directory_names(&directory, 3, true);
        }
        for directory in [
            home.join(".steam/steam/steamapps/common"),
            home.join(".local/share/Steam/steamapps/common"),
        ] {
            self.add_directory_names(&directory, 2, true);
        }
    }

    fn add_directory_names(&mut self, directory: &Path, depth: usize, portable: bool) {
        if depth == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            // The private home or configuration of an AppImage is data of
            // the program, not a program of its own: its name must not claim
            // the application while the AppImage file itself is gone.
            if portable && portable::portable_base(name).is_some() {
                continue;
            }
            let is_dir = path.is_dir();
            // A download is not an application. Only a folder, an executable
            // and an AppImage can keep a folder of the home; a torrent, a
            // picture or an archive in `Downloads` must not claim one.
            if !is_dir && !is_executable(&path) && !is_appimage(&path) {
                continue;
            }
            self.add_name(name);
            // The words of a bundle name carry the application:
            // `hydra-1.2.0-linux-amd64` is Hydra. Only the portable places
            // are split this way; a system package is never split into
            // words, or `node-chrome-trace-event` would hide Chrome.
            if portable {
                for word in words(name) {
                    self.insert(&word);
                }
            }
            if is_dir {
                self.add_directory_names(&path, depth - 1, portable);
            }
        }
    }

    fn add_exec(&mut self, value: &str) {
        for part in shell_words(value) {
            if part.starts_with('-') || part.contains('=') || part.starts_with('%') {
                continue;
            }
            self.add_path(&part);
        }
    }

    fn insert(&mut self, raw: &str) {
        let name = normalize(raw);
        let count = name.chars().count();
        // Three letters keep the accidental matches away. A name in a script
        // that does not separate words (Arabic, Chinese) has no length to
        // spare: one character there is a whole word, so every such name is
        // kept and compared exactly.
        if count >= 3 || !name.is_ascii() {
            self.folded.insert(fold(raw));
            self.names.insert(name);
        }
    }
}

/// The folders of the user that are scanned.
pub fn roots() -> Vec<PathBuf> {
    home::roots()
}

/// One entry found in a root before the folders are measured.
struct Candidate {
    path: PathBuf,
    name: String,
    cache: bool,
    /// A private home of a Flatpak application (`~/.var/app/<id>`) or the
    /// data folder of a snap (`~/snap/<name>`).
    guarded: Option<Guarded>,
}

/// The kind of guarded root a candidate came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Guarded {
    Flatpak,
    Snap,
}

/// Scan the folders of the home that no package manager owns.
pub fn scan(packages: &[Package]) -> Scan {
    let installed = Installed::new(packages);
    let cache = cache_root();
    let sandboxes = home().map(|home| home.join(".var/app"));
    let snap = home().map(|home| home.join("snap"));
    let mut scan = Scan::default();
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut data_names: HashSet<String> = HashSet::new();

    for root in roots() {
        let is_cache = cache.as_deref() == Some(root.as_path());
        let guarded = if sandboxes.as_deref() == Some(root.as_path()) {
            Some(Guarded::Flatpak)
        } else if snap.as_deref() == Some(root.as_path()) {
            Some(Guarded::Snap)
        } else {
            None
        };
        let entries = match fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) => {
                scan.errors.push(format!("{}: {error}", root.display()));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with('.') || looks_like_file(name) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            // A link is left alone: moving it would either leave the data or
            // reach a folder that is not the one of the application.
            if !meta.file_type().is_dir() {
                continue;
            }
            let name = name.to_string();
            // Only the configuration and the data prove that a cache folder
            // belongs to an application. A leftover sandbox or snap folder
            // proves nothing while its application is gone.
            if !is_cache && guarded.is_none() {
                data_names.insert(normalize(&name));
            }
            candidates.push(Candidate {
                path,
                name,
                cache: is_cache,
                guarded,
            });
        }
    }

    // The private home and configuration of an AppImage live beside its
    // file, outside the XDG folders: read them too, but only when the
    // AppImage itself is gone.
    for (path, name) in portable::leftovers() {
        candidates.push(Candidate {
            path,
            name,
            cache: false,
            guarded: None,
        });
    }

    for candidate in candidates {
        if installed.claims(&candidate.name) || is_mount_point(&candidate.path) {
            continue;
        }
        // A cache folder with a folder of the same name among the
        // configuration or the data is a folder of an application; a cache
        // folder alone can be a work folder, and is only a guess. The private
        // home of a Flatpak and the data of a snap can hold the saves and the
        // profile of an application: they are shown, but never ticked by
        // themselves, so a second look is needed before they go to the trash.
        // The reason is kept with the folder, and the interface writes it
        // beside the row: a bare `?` does not tell the user what is uncertain.
        let possible = match candidate.guarded {
            Some(Guarded::Flatpak) => Some(Doubt::Flatpak),
            Some(Guarded::Snap) => Some(Doubt::Snap),
            None if candidate.cache
                && !data_names.contains(&normalize(&candidate.name))
                && !known_cache_app(&candidate.name) =>
            {
                Some(Doubt::Cache)
            }
            None => None,
        };
        // Measuring a folder walks all of its files and can take seconds on
        // a large cache. The list is shown first, with the size still
        // unknown; a background worker fills it in when it has an answer.
        scan.leftovers.push(Leftover {
            app: pretty_name(&candidate.name),
            path: candidate.path,
            size_kb: 0,
            size_known: false,
            possible,
        });
    }
    scan.leftovers.sort_by(|left, right| {
        left.possible
            .is_some()
            .cmp(&right.possible.is_some())
            .then_with(|| right.size_kb.cmp(&left.size_kb))
            .then_with(|| left.path.cmp(&right.path))
    });
    scan
}

/// The cache folder of a known application: see [`cache::known_cache_app`].
fn known_cache_app(name: &str) -> bool {
    cache::known_cache_app(name)
}

/// True when the folder is still a folder of the scan, and still unclaimed.
///
/// Called just before the move to the trash, not only when the dialog is
/// drawn: an application can be installed while the question is open.
pub fn still_leftover(path: &Path, installed: &Installed) -> Result<(), String> {
    let portable = home().map(|home| portable::dirs(&home)).unwrap_or_default();
    still_leftover_in(path, installed, &roots(), &portable)
}

/// The same check against known folders, so a test uses its own home.
///
/// A folder of a portable place is only a leftover when its name says it is
/// the house or the configuration of an AppImage: those folders also hold
/// the downloads and the files of the user, which the scan never offered.
fn still_leftover_in(
    path: &Path,
    installed: &Installed,
    roots: &[PathBuf],
    portable_roots: &[PathBuf],
) -> Result<(), String> {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return Err(format!("{}: not a folder name", path.display()));
    };
    let Some(parent) = path.parent() else {
        return Err(format!("{}: not inside a scanned folder", path.display()));
    };
    let in_roots = roots
        .iter()
        .any(|root| root == parent && sources::real_dir(root));
    let in_portable = portable_roots
        .iter()
        .any(|root| root == parent && sources::real_dir(root));
    let base = if in_portable {
        portable::portable_base(name)
    } else {
        None
    };
    if !in_roots && base.is_none() {
        return Err(format!(
            "{}: not one of the folders of the scan",
            path.display()
        ));
    }
    let meta =
        fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !meta.file_type().is_dir() {
        return Err(format!("{}: not a folder", path.display()));
    }
    // The path was checked at the scan; check it again now. A link that
    // replaced a folder, or a root that became a link, must stop the move.
    let canonical_root =
        fs::canonicalize(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let canonical_path =
        fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if canonical_path.parent() != Some(canonical_root.as_path()) {
        return Err(format!(
            "{}: the path is no longer directly inside {}",
            path.display(),
            parent.display()
        ));
    }
    // The scan checks the name of the application, not the name of the
    // portable folder: `Name.AppImage.home` belongs to `Name.AppImage`.
    let owner = match base {
        Some(base) => {
            let appimage = parent.join(&base);
            if appimage.exists() {
                return Err(format!(
                    "{}: the application is there now",
                    appimage.display()
                ));
            }
            base
        }
        None => name.to_string(),
    };
    if installed.claims(&owner) {
        return Err(format!(
            "{}: an installed application claims it now",
            path.display()
        ));
    }
    if is_mount_point(path) {
        return Err(format!("{}: another disk is mounted there", path.display()));
    }
    Ok(())
}

/// True when the path is directly inside one of the scanned folders.
pub fn is_scan_root(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    roots()
        .iter()
        .any(|root| root == parent && sources::real_dir(root))
}

/// The size of a folder in KiB.
/// Measure one folder, in KiB. Called from a worker after the list is shown.
pub fn folder_size_kb(path: &Path) -> u64 {
    dir_size_kb(path)
}

fn dir_size_kb(path: &Path) -> u64 {
    // `du` walks the tree in C and stays on the disk of the folder: a home
    // can hold tens of gigabytes, and a walk in the interpreter would take
    // longer than the user waits.
    if let Ok(output) = Command::new("du").arg("-skx").arg("--").arg(path).output() {
        if output.status.success() {
            if let Some(size) = String::from_utf8_lossy(&output.stdout)
                .split_whitespace()
                .next()
                .and_then(|size| size.parse::<u64>().ok())
            {
                return size;
            }
        }
    }
    walk_size_kb(path)
}

fn walk_size_kb(path: &Path) -> u64 {
    let mut bytes: u64 = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_dir() {
                stack.push(path);
            } else if meta.file_type().is_file() {
                bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    bytes / 1024
}

/// True when another disk is mounted at the path.
fn is_mount_point(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string("/proc/self/mountinfo") else {
        return false;
    };
    let target = path.to_string_lossy();
    for line in text.lines() {
        // id parent major:minor root mount_point ...
        let mut fields = line.split(' ');
        let _id = fields.next();
        let _parent = fields.next();
        let _device = fields.next();
        let _root = fields.next();
        let Some(mount) = fields.next() else {
            continue;
        };
        if decode_mount(mount) == target {
            return true;
        }
    }
    false
}

fn decode_mount(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            if let Ok(octal) = u8::from_str_radix(&field[index + 1..index + 4], 8) {
                out.push(octal as char);
                index += 4;
                continue;
            }
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(names: &[&str]) -> Installed {
        let mut installed = Installed::default();
        for name in names {
            installed.add_name(name);
        }
        installed
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let path =
                std::env::temp_dir().join(format!("vanish-orphans-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A portable AppImage folder passes the final check under the name the
    /// scan used, and is refused once the AppImage claims that name again or
    /// its file is back beside the folder.
    #[test]
    fn a_portable_folder_is_checked_by_the_appimage_name() {
        let temp = TempDir::new("portable");
        let apps = temp.0.join("Applications");
        let folder = apps.join("Gone.AppImage.home");
        fs::create_dir_all(&folder).unwrap();
        let portable = vec![apps.clone()];
        assert!(still_leftover_in(&folder, &installed(&[]), &[], &portable).is_ok());
        assert!(
            still_leftover_in(&folder, &installed(&["Gone.AppImage"]), &[], &portable).is_err()
        );
        fs::write(apps.join("Gone.AppImage"), b"app").unwrap();
        assert!(still_leftover_in(&folder, &installed(&[]), &[], &portable).is_err());
    }

    /// The data folder of an AppImage does not claim the application: the
    /// AppImage file itself is what proves the program is installed.
    #[test]
    fn an_appimage_data_folder_does_not_claim_the_application() {
        let temp = TempDir::new("appimage-claim");
        let apps = temp.0.join("Applications");
        fs::create_dir_all(apps.join("Gone.AppImage.home")).unwrap();
        let mut installed = Installed::default();
        installed.add_directory_names(&apps, 3, true);
        assert!(!installed.claims("Gone.AppImage"));
        assert!(!installed.claims("Gone"));
    }

    /// The final check accepts a folder of a scanned root, refuses a folder
    /// outside every root, and refuses an ordinary folder of a portable
    /// place: the scan never offered those.
    #[test]
    fn the_final_check_keeps_to_the_folders_of_the_scan() {
        let temp = TempDir::new("roots");
        let config = temp.0.join(".config");
        let downloads = temp.0.join("Downloads");
        for folder in [&config, &downloads] {
            fs::create_dir_all(folder.join("notes")).unwrap();
        }
        let found = temp.0.join("elsewhere");
        fs::create_dir_all(&found).unwrap();
        assert!(still_leftover_in(
            &config.join("notes"),
            &installed(&[]),
            std::slice::from_ref(&config),
            &[]
        )
        .is_ok());
        assert!(
            still_leftover_in(&downloads.join("notes"), &installed(&[]), &[], &[downloads])
                .is_err()
        );
        assert!(still_leftover_in(&found, &installed(&[]), &[config], &[]).is_err());
    }

    /// A package with a build suffix claims the plain folder.
    #[test]
    fn a_package_with_a_suffix_claims_the_plain_folder() {
        let mut package = Package::new("apt", "google-chrome-stable");
        package.native_id = "google-chrome-stable".to_string();
        let installed = Installed::new(&[]);
        let mut installed = installed;
        installed.add_package(&package);
        assert!(installed.claims("google-chrome"));
        assert!(installed.claims("google-chrome-stable"));
    }

    /// A library that merely carries the word in its name does not claim the
    /// folder of an application with that word.
    #[test]
    fn a_library_does_not_claim_an_application() {
        let installed = installed(&["node-chrome-trace-event"]);
        assert!(!installed.claims("google-chrome"));
        assert!(!installed.claims("chrome"));
    }

    /// A Flatpak names its application with the vendor in front; the folder
    /// carries only the name of the application.
    #[test]
    fn a_flatpak_claims_the_folder_named_after_it() {
        let installed = installed(&["org.azahar_emu.Azahar"]);
        assert!(installed.claims("azahar-emu"));
        assert!(installed.claims("Azahar"));
    }

    /// The folder of an application that is not installed is left alone by
    /// the claims of the others.
    #[test]
    fn an_unknown_application_keeps_its_folder() {
        let installed = installed(&["org.azahar_emu.Azahar", "info.cemu.Cemu"]);
        assert!(!installed.claims("Vita3K"));
        assert!(!installed.claims("nteract-nightly"));
    }

    /// The desktop and the shared folders are never the folder of one app.
    #[test]
    fn the_shared_folders_are_never_offered() {
        let installed = Installed::default();
        for name in [
            "applications",
            "unity3d",
            "Trash",
            "gtk-3.0",
            "qtshadercache-x86_64",
            "dbus",
            "pipewire",
            "pulseaudio",
            "shared-mime-info",
            "ssh",
        ] {
            assert!(installed.claims(name), "{name} must stay");
        }
    }

    /// A short name is only claimed exactly, so that `ice` is not hidden by
    /// every program with `service` in its name.
    #[test]
    fn a_short_name_is_matched_exactly() {
        let installed = installed(&["service"]);
        assert!(!installed.claims("ice"));
        assert!(installed.claims("service"));
    }

    /// The words of a bundle name are found, and the generic ones are left.
    #[test]
    fn the_words_of_a_bundle_are_found() {
        let found = words("hydra-1.2.0-linux-amd64");
        assert!(found.contains(&"hydra".to_string()));
        assert!(!found.contains(&"linux".to_string()));
        assert!(!found.contains(&"amd64".to_string()));
    }

    /// A package named with its architecture keeps the folder of its plain
    /// name, and a colon that is not an architecture changes nothing.
    #[test]
    fn a_package_with_an_architecture_claims_the_plain_folder() {
        let installed = installed(&["libkf5activities5:amd64", "foo:bar"]);
        assert!(installed.claims("libkf5activities5"));
        assert!(installed.claims("libkf5activities5:amd64"));
        assert!(!installed.claims("libkf5activities5:i386"));
        assert!(!installed.claims("foo"));
        assert!(installed.claims("foo:bar"));
    }

    /// A Flatpak whose folder joins the parts of its application ID keeps
    /// that folder as well: `TelegramDesktop`, `google-chrome`.
    #[test]
    fn a_flatpak_claims_the_joined_name_of_its_parts() {
        let installed = installed(&[
            "org.telegram.desktop",
            "com.google.Chrome",
            "com.microsoft.Edge",
        ]);
        assert!(installed.claims("TelegramDesktop"));
        assert!(installed.claims("google-chrome"));
        assert!(installed.claims("microsoft-edge"));
    }

    /// A Flatpak keeps its private home in `~/.var/app`, under its exact
    /// application ID, and keeps the folders named after it as well.
    #[test]
    fn a_flatpak_keeps_its_private_home() {
        let installed = installed(&["net.lutris.Lutris"]);
        assert!(installed.claims("net.lutris.Lutris"));
        assert!(installed.claims("lutris"));
        // A dotted suffix is an older sandbox of the same application. The
        // scan keeps it rather than offering data that the installed
        // application may still use.
        assert!(installed.claims("net.lutris.Lutris.old"));
    }

    /// The folder of the program itself is never offered.
    #[test]
    fn the_folder_of_this_program_is_never_offered() {
        let installed = Installed::default();
        assert!(installed.claims("vanish-buster"));
    }

    /// A longer package name keeps the plain folder, and a longer folder is
    /// kept by the plain package, as long as the names meet at a separator.
    #[test]
    fn a_name_is_matched_in_both_directions_at_a_separator() {
        let installed = installed(&[
            "libreoffice-writer",
            "firefox-esr",
            "slack-desktop",
            "code",
            "virtualbox-7.0",
        ]);
        assert!(installed.claims("libreoffice"));
        assert!(installed.claims("firefox"));
        assert!(installed.claims("slack"));
        assert!(installed.claims("code-insiders"));
        assert!(installed.claims("virtualbox"));
        assert!(!installed.claims("codeblocks"));
    }

    /// A short package name is not a prefix of a longer word.
    #[test]
    fn a_short_name_does_not_keep_a_longer_word() {
        let installed = installed(&["git", "vim", "ice"]);
        assert!(!installed.claims("github-desktop"));
        assert!(!installed.claims("vim-config"));
        assert!(!installed.claims("iceberg"));
        assert!(installed.claims("ice"));
    }

    /// A meta package or a vendor does not keep every application folder
    /// that begins with its name.
    #[test]
    fn an_umbrella_does_not_keep_every_folder() {
        let installed = installed(&["gnome", "google", "microsoft", "mozilla"]);
        assert!(!installed.claims("gnome-software"));
        assert!(!installed.claims("google-chrome"));
        assert!(!installed.claims("microsoft-edge"));
        assert!(!installed.claims("mozilla-thunderbird"));
    }

    /// Names in a script that is not ASCII are compared, not dropped.
    #[test]
    fn a_unicode_name_is_matched() {
        let installed = installed(&["Приложение", "云"]);
        assert!(installed.claims("приложение"));
        assert!(installed.claims("ПРИЛОЖЕНИЕ-НОВОЕ"));
        assert!(!installed.claims("Программа"));
        assert!(installed.claims("云"));
        assert_eq!(normalize("تطبيق"), "تطبيق");
    }
}

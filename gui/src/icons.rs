//! The icon of a package, when it has one.
//!
//! Most packages hold no icon at all: the libraries, the dependencies and
//! the packages the system needs are made of files and no picture. Only the
//! programs a person can start carry one, in a file of the desktop
//! (`/usr/share/applications/...desktop`) or beside it in a theme of icons.
//!
//! The search is done in a thread of its own, because it asks the package
//! manager and reads the disk: the window never waits for it. When an icon
//! is found it is drawn over the card of the details; when there is none,
//! the card keeps the first letter of the name, which always works.

use vanish_buster_core::pkg::Package;

/// The icon of a package, or nothing when it has none.
///
/// The icon is looked for in four places, in this order:
/// 1. the file of the package that ends with `.desktop` (the program says
///    itself which icon it uses);
/// 2. the icon the file of the desktop names, in the themes of icons;
/// 3. the icon of the same name in `/usr/share/pixmaps`;
/// 4. for a flatpak, the icon that comes with it.
pub fn icon_of(package: &Package) -> Option<String> {
    match package.backend {
        "apt" => icon_from_dpkg(&package.name),
        "rpm" | "dnf" | "yum" => icon_from_rpm(&package.name),
        "pacman" => icon_from_pacman(&package.name),
        "flatpak" => icon_from_flatpak(&package.name),
        "snap" => icon_from_snap(&package.name),
        _ => None,
    }
}

/// The icon of a package of dpkg, read in the files it installed.
///
/// `dpkg -L` gives the list of the files: when one of them is a file of the
/// desktop, its `Icon=` is read, and the icon is looked for where the themes
/// of icons keep it.
fn icon_from_dpkg(name: &str) -> Option<String> {
    let files = vanish_buster_core::proc::capture("dpkg", &["-L", name]).ok()?;
    for line in files.lines() {
        let line = line.trim();
        if !line.ends_with(".desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(line) else {
            continue;
        };
        if let Some(icon) = icon_name(&text) {
            if let Some(path) = resolve_icon(&icon) {
                return Some(path);
            }
        }
    }
    None
}

/// The icon of a package of rpm, read in the list of its files.
fn icon_from_rpm(name: &str) -> Option<String> {
    if vanish_buster_core::proc::which("rpm").is_none() {
        return None;
    }
    let files = vanish_buster_core::proc::capture("rpm", &["-ql", name]).ok()?;
    for line in files.lines() {
        let line = line.trim();
        if !line.ends_with(".desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(line) else {
            continue;
        };
        if let Some(icon) = icon_name(&text) {
            if let Some(path) = resolve_icon(&icon) {
                return Some(path);
            }
        }
    }
    None
}

/// The icon of a package of pacman, read in the files it holds.
///
/// The desktop files of Arch live in the package and carry the icon of the
/// theme that will draw it, in the name of the application.
fn icon_from_pacman(name: &str) -> Option<String> {
    if vanish_buster_core::proc::which("pacman").is_none() {
        return None;
    }
    if let Ok(files) = vanish_buster_core::proc::capture("pacman", &["-Ql", name]) {
        for line in files.lines() {
            let line = line.trim();
            if !line.ends_with(".desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(line) else {
                continue;
            };
            if let Some(icon) = icon_name(&text) {
                if let Some(path) = resolve_icon(&icon) {
                    return Some(path);
                }
            }
        }
    }
    resolve_icon(name)
}

/// The icon of a flatpak, in the folder it is installed in.
fn icon_from_flatpak(app: &str) -> Option<String> {
    for base in [
        "/var/lib/flatpak/app",
        &home_file(".local/share/flatpak/app"),
    ] {
        let root = format!("{base}/{app}/current/active/files");
        if let Some(path) = theme_icon(&root, app) {
            return Some(path);
        }
        // the icons of the older installations
        let older = format!("{base}/{app}/files");
        if let Some(path) = theme_icon(&older, app) {
            return Some(path);
        }
    }
    // The icons flatpak exports for the applications of the machine.
    for root in [
        "/var/lib/flatpak/exports",
        &home_file(".local/share/flatpak/exports"),
    ] {
        if let Some(path) = theme_icon(root, app) {
            return Some(path);
        }
    }
    None
}

/// The icon of a snap, in the folder it is installed in.
fn icon_from_snap(name: &str) -> Option<String> {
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

/// The name of the icon in a file of the desktop.
fn icon_name(desktop: &str) -> Option<String> {
    for line in desktop.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Icon=") {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// True when the name ends in an extension of a picture.
fn is_picture(name: &str) -> bool {
    name.rsplit_once('.')
        .map(|(_, extension)| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "svg" | "xpm" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .unwrap_or(false)
}

/// The file of an icon, from the name a file of the desktop gives.
///
/// The name may be a path: it is used as it is. It may carry an extension,
/// as many files of the desktop do (`Icon=foo.png`). Otherwise it is looked
/// for in the folders of the pixmaps, then in every theme of icons, from the
/// biggest size to the smallest, so that the icon is drawn well on the card.
fn resolve_icon(name: &str) -> Option<String> {
    resolve_icon_in(name, "/usr/share/pixmaps", theme_folders())
}

/// The same search, with the folders given, so that it can be tested without
/// depending on the icons a machine happens to have.
fn resolve_icon_in(name: &str, pixmaps: &str, themes: &[String]) -> Option<String> {
    if name.contains('/') {
        // a path is only used when it is a picture
        if is_picture(name) && std::path::Path::new(name).is_file() {
            return Some(name.to_string());
        }
        return None;
    }
    // The name may carry the extension of a picture: the file is looked for
    // as it is, then without the extension, because a theme may keep another
    // form of the same picture.
    let bare = if is_picture(name) {
        if let Some(path) = look_for_picture_in(name, pixmaps, themes) {
            return Some(path);
        }
        name.rsplit_once('.').map(|(bare, _)| bare).unwrap_or(name)
    } else {
        name
    };
    look_for_picture_in(bare, pixmaps, themes)
}

/// The search for a picture, in the folders given.
fn look_for_picture_in(name: &str, pixmaps: &str, themes: &[String]) -> Option<String> {
    for extension in ["png", "svg", "xpm"] {
        let path = format!("{pixmaps}/{name}.{extension}");
        if std::path::Path::new(&path).is_file() {
            return Some(path);
        }
    }
    for theme in themes {
        for size in [
            "512x512", "256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "24x24",
        ] {
            for path in [
                format!("{theme}/{size}/apps/{name}.png"),
                format!("{theme}/apps/{size}/{name}.png"),
                format!("{theme}/{size}/apps/{name}.svg"),
                format!("{theme}/apps/{size}/{name}.svg"),
            ] {
                if std::path::Path::new(&path).is_file() {
                    return Some(path);
                }
            }
        }
        for path in [
            format!("{theme}/scalable/apps/{name}.svg"),
            format!("{theme}/apps/scalable/{name}.svg"),
        ] {
            if std::path::Path::new(&path).is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// The folders of the themes of icons, the neutral one first.
fn theme_folders() -> &'static [String] {
    static FOLDERS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FOLDERS.get_or_init(|| {
        let mut folders: Vec<String> = Vec::new();
        let roots = [
            "/usr/share/icons".to_string(),
            home_file(".local/share/icons"),
        ];
        for root in roots {
            let Ok(entries) = std::fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                if !entry.path().is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                let path = entry.path().to_string_lossy().to_string();
                if name == "hicolor" {
                    folders.insert(0, path);
                } else {
                    folders.push(path);
                }
            }
        }
        folders
    })
}

/// The icon called `name` in a theme installed under `root`.
fn theme_icon(root: &str, name: &str) -> Option<String> {
    let sizes = [
        "512x512", "256x256", "128x128", "96x96", "64x64", "48x48", "32x32",
    ];
    for size in sizes {
        let path = format!("{root}/share/icons/hicolor/{size}/apps/{name}.png");
        if std::path::Path::new(&path).is_file() {
            return Some(path);
        }
    }
    let direct = format!("{root}/share/icons/hicolor/scalable/apps/{name}.svg");
    if std::path::Path::new(&direct).is_file() {
        return Some(direct);
    }
    None
}

/// A file in the folder of the user.
fn home_file(rest: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
    let home = home.trim_end_matches('/');
    format!("{home}/{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name of the icon is read in a file of the desktop.
    #[test]
    fn the_name_of_the_icon_is_read_in_the_file_of_the_desktop() {
        assert_eq!(
            icon_name("[Desktop Entry]\nName=Firefox\nIcon=firefox\n").as_deref(),
            Some("firefox")
        );
        // the icon of the real file of firefox
        assert_eq!(
            icon_name("[Desktop Entry]\nIcon=/usr/lib/firefox/browser/chrome/icons/default/default128.png\n").as_deref(),
            Some("/usr/lib/firefox/browser/chrome/icons/default/default128.png")
        );
        // a file with no icon says nothing
        assert_eq!(icon_name("[Desktop Entry]\nName=Firefox\n"), None);
    }

    /// A folder of its own for a test, removed when the test ends.
    fn temp_folder(name: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("vanish-buster-icons-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a temporary folder");
        folder
    }

    /// A name that is a path is only used when the file is there and is a
    /// picture.
    #[test]
    fn a_name_that_is_a_path_is_used_only_when_the_file_exists() {
        let folder = temp_folder("path");
        let picture = folder.join("program.png");
        std::fs::write(&picture, b"png").expect("a temporary picture");
        let picture = picture.to_string_lossy().to_string();
        assert_eq!(resolve_icon(&picture).as_deref(), Some(picture.as_str()));
        // the hostname of the machine is not a picture
        assert_eq!(resolve_icon("/etc/hostname"), None);
        std::fs::remove_dir_all(&folder).ok();
    }

    /// A name that is not an icon is not a file.
    #[test]
    fn a_name_that_is_nothing_gives_nothing() {
        assert_eq!(
            resolve_icon_in(
                "a-name-that-is-not-an-icon-anywhere",
                "/nonexistent/pixmaps",
                &[]
            ),
            None
        );
    }

    /// A name that carries an extension of a picture is looked for as it is,
    /// and then without the extension.
    #[test]
    fn a_name_with_an_extension_finds_the_picture() {
        assert_eq!(is_picture("debian-logo.png"), true);
        assert_eq!(is_picture("libreoffice-writer"), false);
        let folder = temp_folder("extension");
        let pixmaps = folder.join("pixmaps");
        std::fs::create_dir_all(&pixmaps).expect("a folder of pixmaps");
        let picture = pixmaps.join("debian-logo.png");
        std::fs::write(&picture, b"png").expect("a temporary picture");
        let pixmaps = pixmaps.to_string_lossy().to_string();
        let picture = picture.to_string_lossy().to_string();
        assert_eq!(
            resolve_icon_in("debian-logo.png", &pixmaps, &[]).as_deref(),
            Some(picture.as_str())
        );
        assert_eq!(
            resolve_icon_in("debian-logo", &pixmaps, &[]).as_deref(),
            Some(picture.as_str())
        );
        std::fs::remove_dir_all(&folder).ok();
    }

    /// A picture is also looked for in a theme of icons, the biggest size
    /// first.
    #[test]
    fn a_theme_of_icons_is_searched() {
        let folder = temp_folder("theme");
        let theme = folder.join("hicolor");
        let small = theme.join("32x32").join("apps");
        let big = theme.join("256x256").join("apps");
        std::fs::create_dir_all(&small).expect("a small folder");
        std::fs::create_dir_all(&big).expect("a big folder");
        std::fs::write(small.join("editor.svg"), b"svg").expect("a small picture");
        std::fs::write(big.join("editor.png"), b"png").expect("a big picture");
        let themes = vec![theme.to_string_lossy().to_string()];
        assert_eq!(
            look_for_picture_in("editor", "/nonexistent/pixmaps", &themes).as_deref(),
            Some(big.join("editor.png").to_string_lossy().as_ref())
        );
        std::fs::remove_dir_all(&folder).ok();
    }
}

//! The names that are never the folder of one application: the shared
//! folders of the desktop, vendor umbrellas, file-looking names and
//! the display name of a folder.
//!
//! A name in this module keeps its folder from the scan: offering it
//! would offer data that an installed application may still use.

use super::names::normalize;

/// The name of the folder as the user knows the application.
pub(super) fn pretty_name(name: &str) -> String {
    let normalized = normalize(name);
    match normalized.as_str() {
        "googlechrome" => "Google Chrome".to_string(),
        "googlechromefortesting" => "Chrome for Testing".to_string(),
        "googlechromefortestingheadless" => "Chrome for Testing (headless)".to_string(),
        "microsoftedge" => "Microsoft Edge".to_string(),
        "qbittorrent" => "qBittorrent".to_string(),
        "vita3k" => "Vita3K".to_string(),
        "wiiudownloader" => "WiiUDownloader".to_string(),
        "nteractnightly" => "nteract (nightly)".to_string(),
        "jadx" => "JADX".to_string(),
        "unity3d" => "Unity".to_string(),
        _ => name.to_string(),
    }
}

/// The names that belong to the desktop itself, to a library, or to several
/// applications at once, and that are never the folder of one program.
///
/// The names are written as `normalize` leaves them: lower case letters and
/// digits only, so `gtk-3.0` is `gtk30` here.
pub(super) fn shared_name(name: &str) -> bool {
    const SHARED: &[&str] = &[
        "applications",
        "appinfo",
        "apps",
        "autostart",
        "autoupdatespolicy",
        "backgrounds",
        "baloo",
        "cinnamon",
        "cinnamonsession",
        "compiz1",
        "configstore",
        "contacts",
        "cosmictext",
        "dconf",
        "dbus",
        "desktopdirectories",
        "discover",
        "electron",
        "enchant",
        "environmentd",
        "evolution",
        "fcitx",
        "flatpak",
        "flutter",
        "fna3d",
        "fontconfig",
        "fonts",
        "glib20",
        "gnomesession",
        "gnomesettingsdaemon",
        "gnomeshell",
        "gnupg",
        "goa10",
        "gobuild",
        "goldbergsteamemusaves",
        "gstreamer10",
        "gtk30",
        "gtk40",
        "gvfsmetadata",
        "huggingface",
        "ibus",
        "icc",
        "icons",
        "incur",
        "kde",
        "kded5",
        "kded6",
        "kdedefaults",
        "kdeorg",
        "kcookiejar",
        "keyrings",
        "kilo",
        "kirocli",
        "klipper",
        "krunner",
        "libaccountsglib",
        "localmail",
        "locale",
        "mail",
        "maliitkeyboard",
        "man",
        "menus",
        "metainfo",
        "mesashadercache",
        "metacity",
        "mime",
        "mintinstall",
        "mozilla",
        "msplaywright",
        "nodegyp",
        "nucleus",
        "nvidia",
        "obexd",
        "opentui",
        "opentunnel",
        "pipewire",
        "pki",
        "pip",
        "plasma",
        "plasmaworkspace",
        "portals",
        "procps",
        "pulse",
        "pulseaudio",
        "rattler",
        "recentdocuments",
        "sessions",
        "sharedmimeinfo",
        "sounds",
        "ssh",
        "steam",
        "systemd",
        "systemsettings",
        "tauri",
        "themes",
        "thumbnails",
        "tracker3",
        "trash",
        "umu",
        "unity3d",
        "uv",
        "vanishbuster",
        "vulkan",
        "wallpaper",
        "wayland",
        "wine",
        "wine64",
        "wireplumber",
        "wohidrun",
        "xdgdesktopportalkde",
        "xfce4",
        "xorg",
        "xsettingsd",
    ];
    const SHARED_PREFIXES: &[&str] = &[
        "akonadi",
        "eventsoundcache",
        "gnomedesktopthumbnailer",
        "gnomeinitialsetup",
        "kactivity",
        "kcrash",
        "kded",
        "kdeinit",
        "kglobalaccel",
        "kio",
        "knewstuff",
        "kscreen",
        "ksmserver",
        "ksplash",
        "ksycoca",
        "kwallet",
        "kwin",
        "opencode",
        "plasma",
        "qtshadercache",
        "sessionmigration",
        "tawassul",
        "tawassyl",
    ];
    if name.contains("save") {
        // `Streets of Rage 4 Save and Config` and `Goldberg SteamEmu Saves`
        // hold the progress of games, not the settings of a program.
        return true;
    }
    SHARED.contains(&name)
        || SHARED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// True when the word after a colon is the architecture of a package.
pub(super) fn looks_like_architecture(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "all"
            | "amd64"
            | "arm64"
            | "armel"
            | "armhf"
            | "aarch64"
            | "i386"
            | "i686"
            | "noarch"
            | "ppc64le"
            | "riscv64"
            | "s390x"
            | "x86_64"
    )
}

/// True when the part of a dotted name is the vendor, not the application.
pub(super) fn vendor(part: &str) -> bool {
    matches!(
        part.to_ascii_lowercase().as_str(),
        "org"
            | "com"
            | "net"
            | "io"
            | "github"
            | "gitlab"
            | "codeberg"
            | "sourceforge"
            | "gnome"
            | "kde"
            | "freedesktop"
            | "mozilla"
            | "videolan"
            | "flatpak"
            | "snap"
            | "app"
            | "apps"
            | "desktop"
            | "linux"
            | "www"
            | "edu"
            | "gov"
            | "de"
            | "uk"
            | "me"
    )
}

/// True when the name is an umbrella, not one application.
///
/// A meta package such as `gnome` or a vendor folder such as `google` must
/// not keep every folder whose name begins with it. The application that is
/// gone still leaves its own folder, and the scan must be able to offer it.
pub(super) fn umbrella(name: &str) -> bool {
    vendor(name)
        || matches!(
            name,
            "google"
                | "microsoft"
                | "brave"
                | "jetbrains"
                | "steam"
                | "wine"
                | "electron"
                | "qt"
                | "gtk"
                | "nvidia"
                | "intel"
                | "amd"
                | "oracle"
                | "apache"
                | "gnu"
        )
}

/// True when the name is not the name of an application folder at all.
///
/// A cache can hold a directory that a command created by mistake, or a
/// folder that carries the name of a script: `~/.cache/dbg.py` is a folder
/// in one home, and moving it would not clean an application.
pub(super) fn looks_like_file(name: &str) -> bool {
    if name.starts_with('-') || name.chars().count() < 3 {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    const EXTENSIONS: &[&str] = &[
        ".7z",
        ".apk",
        ".appimage",
        ".bak",
        ".bash",
        ".bin",
        ".cfg",
        ".conf",
        ".css",
        ".db",
        ".deb",
        ".desktop",
        ".epub",
        ".gz",
        ".htm",
        ".html",
        ".img",
        ".ini",
        ".iso",
        ".jpeg",
        ".jpg",
        ".js",
        ".json",
        ".lock",
        ".log",
        ".md",
        ".mkv",
        ".mp4",
        ".otf",
        ".pdf",
        ".pid",
        ".png",
        ".py",
        ".pyc",
        ".rar",
        ".rpm",
        ".sh",
        ".so",
        ".sqlite",
        ".sqlite3",
        ".svg",
        ".swp",
        ".tar",
        ".tmp",
        ".toml",
        ".torrent",
        ".ts",
        ".ttf",
        ".txt",
        ".webp",
        ".woff",
        ".woff2",
        ".xz",
        ".yaml",
        ".yml",
        ".zsh",
        ".zst",
        ".zip",
    ];
    EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(extension))
}

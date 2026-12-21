//! The settings the window keeps between runs.
//!
//! Three things are remembered: the language, the look and how the window
//! is drawn. The file is a
//! short list of `key = value` lines, under the configuration directory of
//! the desktop conventions. It is written by the program and read by the
//! program; a line that is not understood is ignored, so a file from a
//! newer version never stops an older one from opening.

use std::path::PathBuf;

/// What the window remembers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// A language code of the thirty the window offers, such as `en`, `ar`
    /// or `pt-BR`.
    pub language: Option<String>,
    /// The key of the look in `theme::LOOKS`.
    pub look: Option<String>,
    /// The display renderer: `vulkan` or `gl`. It is read when the window
    /// starts, because a renderer cannot be changed while Raven is running.
    pub backend: Option<String>,
    /// What the glass of a wallpaper theme frosts: `wallpaper` (the field of
    /// the theme, painted inside the window) or `desktop` (the real backdrop,
    /// where the window system can blur it). Only Vulkan can use `desktop`.
    pub backdrop: Option<String>,
    /// Backends whose "clean up unused dependencies" box was ticked at the
    /// last removal. A tick is restored only when the solver still finds no
    /// shared library in the current plan.
    pub deps: Option<String>,
}

/// The file of the settings, if the home of the user can be found.
///
/// The home and the XDG folder follow the account that started the program:
/// under sudo or pkexec the settings of the person who asked are read, not
/// the ones of root.
pub fn path() -> Option<PathBuf> {
    let base = match vanish_buster_core::orphans::home() {
        Some(home) => {
            vanish_buster_core::orphans::xdg_root("XDG_CONFIG_HOME", home.join(".config"))
        }
        None => std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)?,
    };
    Some(base.join("vanish-buster").join("settings.conf"))
}

/// Read the settings. A missing or unreadable file is the default.
pub fn load() -> Settings {
    let settings = Settings::default();
    let Some(path) = path() else {
        return settings;
    };
    load_from(&path)
}

/// Read a settings file at a known path. Kept apart so the rule can be
/// tested without touching the real configuration of the user.
pub fn load_from(path: &std::path::Path) -> Settings {
    #[allow(unused_mut)]
    let mut settings = Settings::default();
    let Ok(text) = std::fs::read_to_string(path) else {
        return settings;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "language" => settings.language = Some(value.to_string()),
            "theme" => settings.look = Some(value.to_string()),
            "backend" => settings.backend = Some(value.to_string()),
            "backdrop" => settings.backdrop = Some(value.to_string()),
            "deps" => settings.deps = Some(value.to_string()),
            _ => {}
        }
    }
    settings
}

/// Write the settings. The file is replaced, never appended to.
pub fn save(settings: &Settings) -> std::io::Result<()> {
    let Some(path) = path() else {
        return Ok(());
    };
    save_to(&path, settings)
}

/// Write a settings file at a known path.
pub fn save_to(path: &std::path::Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = String::from("# VanishBuster settings\n");
    if let Some(language) = &settings.language {
        text.push_str(&format!("language = {}\n", clean(language)));
    }
    if let Some(look) = &settings.look {
        text.push_str(&format!("theme = {}\n", clean(look)));
    }
    if let Some(backend) = &settings.backend {
        text.push_str(&format!("backend = {}\n", clean(backend)));
    }
    if let Some(backdrop) = &settings.backdrop {
        text.push_str(&format!("backdrop = {}\n", clean(backdrop)));
    }
    if let Some(deps) = &settings.deps {
        text.push_str(&format!("deps = {}\n", clean(deps)));
    }
    // Write a neighbour and rename it: a window that closes while writing
    // never leaves half a setting behind.
    let temporary = path.with_extension("conf.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

/// Remember one language, keeping the other setting.
pub fn set_language(code: &str) {
    let mut settings = load();
    settings.language = Some(code.to_string());
    let _ = save(&settings);
}

/// Remember one look, keeping the other setting.
pub fn set_look(key: &str) {
    let mut settings = load();
    settings.look = Some(key.to_string());
    let _ = save(&settings);
}

/// Remember one display renderer, keeping the other settings.
pub fn set_backend(backend: &str) {
    let mut settings = load();
    settings.backend = Some(if backend == "gl" { "gl" } else { "vulkan" }.to_string());
    let _ = save(&settings);
}

/// Remember the cleanup box of one backend, keeping the other settings.
pub fn set_deps(backend: &str, on: bool) {
    let mut settings = load();
    let mut list: Vec<String> = settings
        .deps
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect();
    if on {
        if !list.iter().any(|id| id == backend) {
            list.push(backend.to_string());
        }
    } else {
        list.retain(|id| id != backend);
    }
    settings.deps = if list.is_empty() {
        None
    } else {
        Some(list.join(","))
    };
    let _ = save(&settings);
}

/// Whether the cleanup box of a backend may be restored.
///
/// The box is off by default. A saved tick is honoured only for a backend the
/// user ticked before, and never when the solver now reports a shared
/// library in this plan: restoring that tick would change a decision the
/// manager no longer supports.
pub fn deps_for(backend: &str, shared: &[String]) -> bool {
    if !shared.is_empty() {
        return false;
    }
    let Some(saved) = load().deps else {
        return false;
    };
    saved.split(',').any(|id| id == backend)
}

/// The two values the backdrop can take.
fn backdrop_value(backdrop: &str) -> &'static str {
    if backdrop == "desktop" {
        "desktop"
    } else {
        "wallpaper"
    }
}

/// Remember what the glass frosts, keeping the other settings.
pub fn set_backdrop(backdrop: &str) {
    let mut settings = load();
    settings.backdrop = Some(backdrop_value(backdrop).to_string());
    let _ = save(&settings);
}

/// Remove the characters that would break a line or a setting.
fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '\n' | '\r' | '=' | '#'))
        .take(128)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_never_breaks_the_line_format() {
        assert_eq!(clean("a=b#c\nd"), "abcd");
        assert_eq!(clean("en"), "en");
    }

    #[test]
    fn the_default_remembers_nothing() {
        let settings = Settings::default();
        assert!(settings.language.is_none());
        assert!(settings.look.is_none());
        assert_eq!(
            settings,
            Settings {
                language: None,
                look: None,
                backend: None,
                backdrop: None,
                deps: None,
            }
        );
    }

    #[test]
    fn an_unknown_backdrop_falls_back_to_the_wallpaper() {
        assert_eq!(backdrop_value("desktop"), "desktop");
        assert_eq!(backdrop_value("wallpaper"), "wallpaper");
        assert_eq!(backdrop_value("anything else"), "wallpaper");
    }

    #[test]
    fn a_saved_cleanup_tick_survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("vb-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.conf");
        let settings = Settings {
            deps: Some("apt,dnf".to_string()),
            ..Settings::default()
        };
        save_to(&path, &settings).expect("the file is writable");
        assert_eq!(load_from(&path), settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shared_library_blocks_a_saved_tick() {
        let shared = vec!["libshared".to_string()];
        // No file is needed: the shared library alone refuses the restore.
        assert!(!crate::settings::deps_for("apt", &shared));
    }

    #[test]
    fn the_settings_file_follows_the_home_of_the_user() {
        let Some(home) = vanish_buster_core::orphans::home() else {
            return;
        };
        let path = path().expect("the settings file has a path");
        assert!(path.ends_with("vanish-buster/settings.conf"));
        let invoking = vanish_buster_core::proc::is_root()
            && (std::env::var_os("SUDO_USER").is_some()
                || std::env::var_os("PKEXEC_UID").is_some());
        if invoking {
            // The XDG variable of root is ignored under sudo or pkexec.
            assert_eq!(path, home.join(".config/vanish-buster/settings.conf"));
            return;
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        assert_eq!(path, base.join("vanish-buster/settings.conf"));
    }
}

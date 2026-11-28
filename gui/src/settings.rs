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
}

/// The file of the settings, if the home of the user can be found.
pub fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            let home = std::env::var_os("HOME")?;
            if home.is_empty() {
                return None;
            }
            PathBuf::from(home).join(".config")
        }
    };
    Some(base.join("vanish-buster").join("settings.conf"))
}

/// Read the settings. A missing or unreadable file is the default.
pub fn load() -> Settings {
    let mut settings = Settings::default();
    let Some(path) = path() else {
        return settings;
    };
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
            }
        );
    }

    #[test]
    fn an_unknown_backdrop_falls_back_to_the_wallpaper() {
        assert_eq!(backdrop_value("desktop"), "desktop");
        assert_eq!(backdrop_value("wallpaper"), "wallpaper");
        assert_eq!(backdrop_value("anything else"), "wallpaper");
    }
}

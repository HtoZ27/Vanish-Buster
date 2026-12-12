//! The applications whose cache folder is known to be cache only.
//!
//! A folder in the cache directory with no folder of the same name beside
//! it is normally only a guess, and the dialog marks it `?`. For the
//! applications listed here, years of the same layout say the cache folder
//! holds downloaded, rebuildable data and nothing else, so the folder is
//! offered like a proven leftover. A name that is not listed keeps its `?`.

/// The cache folders that belong to an application even when no folder of
/// the same name is kept beside them.
pub fn known_cache_app(name: &str) -> bool {
    let name = normalize(name);
    const KNOWN: &[&str] = &[
        "bravesoftware",
        "chromium",
        "firefox",
        "googlechrome",
        "googlechromefortesting",
        "googlechromefortestingheadless",
        "microsoft",
        "microsoftedge",
        "mozilla",
        "opera",
        "thunderbird",
        "vivaldi",
        // Electron applications and editors whose folder in the cache
        // directory holds cache only, never the settings or the data that
        // decide whether the folder may be offered without a question.
        "code",
        "discord",
        "element",
        "jetbrains",
        "notion",
        "slack",
        "spotify",
        "telegramdesktop",
        "vscode",
    ];
    KNOWN.contains(&name.as_str()) || name.starts_with("googlechrome")
}

/// The name as the list is written: letters and digits, lower case.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::known_cache_app;

    #[test]
    fn the_known_cache_applications_are_recognised() {
        for name in [
            "google-chrome",
            "Microsoft Edge",
            "Code",
            "Discord",
            "JetBrains",
            "TelegramDesktop",
        ] {
            assert!(known_cache_app(name), "{name} should be known");
        }
    }

    #[test]
    fn an_unknown_application_keeps_its_question_mark() {
        assert!(!known_cache_app("some-editor"));
        assert!(!known_cache_app("my-game"));
        assert!(!known_cache_app(""));
    }
}

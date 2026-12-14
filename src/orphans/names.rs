//! How a name is written for comparison: normalized, folded and split
//! into words, with the generic parts and known suffixes removed.
//!
//! The comparisons must not depend on case, separators or script, so a
//! folder is kept by the application whose name it carries in any form.

/// Lower case letters and digits only, in every script.
///
/// The comparison must not depend on the case of a letter: `Vita3K` and
/// `vita3k` are the same application. It must not drop a name written in
/// Arabic, Chinese or any other script either: such a folder is a folder of
/// an application like any other.
pub(super) fn normalize(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

/// The lower-case name with its separators kept, as one `-`.
///
/// `normalize` joins the words of a name, which is right for an exact match
/// but loses the place where one name ends and the next begins. The folded
/// form keeps that place, so a prefix match can require a separator:
/// `libreoffice-writer` begins `libreoffice-`, while `codeblocks` does not
/// begin `code-`.
pub(super) fn fold(name: &str) -> String {
    let mut folded = String::new();
    let mut separator = false;
    for character in name.chars() {
        if character.is_alphanumeric() {
            if separator && !folded.is_empty() {
                folded.push('-');
            }
            separator = false;
            folded.extend(character.to_lowercase());
        } else {
            separator = true;
        }
    }
    folded
}

/// The words of a bundle name, in the form the matcher uses.
pub(super) fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            if character.is_ascii_uppercase() && previous_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.push(character);
            previous_lower = character.is_ascii_lowercase() || character.is_ascii_digit();
        } else {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            previous_lower = false;
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
        .into_iter()
        .map(|word| normalize(&word))
        .filter(|word| word.len() >= 3 && !generic(word))
        .collect()
}

/// The parts of a name that say what kind of thing it is, not which one.
pub(super) fn generic(part: &str) -> bool {
    matches!(
        part.to_ascii_lowercase().as_str(),
        "app"
            | "apps"
            | "bin"
            | "beta"
            | "client"
            | "common"
            | "config"
            | "core"
            | "data"
            | "desktop"
            | "dev"
            | "editor"
            | "git"
            | "gui"
            | "i386"
            | "linux"
            | "manager"
            | "nightly"
            | "player"
            | "runtime"
            | "server"
            | "stable"
            | "system"
            | "tool"
            | "tools"
            | "viewer"
            | "x86"
            | "x86-64"
            | "amd64"
            | "arm64"
    )
}

/// The package name without the suffix that only says which build it is.
pub(super) fn trim_known_suffix(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    for suffix in [
        "-stable",
        "-beta",
        "-unstable",
        "-nightly",
        "-desktop",
        "-client",
        "-bin",
        "-gui",
        "-app",
        "-linux",
        "-x86_64",
        "-amd64",
    ] {
        if lower.ends_with(suffix) && lower.len() > suffix.len() + 2 {
            return Some(raw[..raw.len() - suffix.len()].to_string());
        }
    }
    Some(raw.to_string())
}

/// The words of a command line, with the quotes taken away.
pub(super) fn shell_words(value: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for character in value.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => current.push(character),
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character.is_whitespace() => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            None => current.push(character),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folded name keeps the place where one word ends.
    #[test]
    fn the_folded_name_keeps_the_word_boundary() {
        assert_eq!(fold("LibreOffice Writer"), "libreoffice-writer");
        assert_eq!(fold("codeblocks"), "codeblocks");
        assert_eq!(fold("--My__App--"), "my-app");
    }
}

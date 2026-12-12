//! Keep a left-to-right run whole inside a right-to-left paragraph.
//!
//! A path or a command is written left to right even when the language of
//! the window is Arabic, Urdu or Persian. Without isolation, the trailing
//! punctuation of the sentence around it and the digits inside it are
//! reordered by the bidi algorithm, and the path the user reads is not the
//! path the program means. The Unicode isolates (U+2066, U+2069) mark the
//! run without changing its characters: the text stays copyable, and the
//! clipboard receives the same bytes.

/// Wrap `text` as one left-to-right isolate. Empty and already-wrapped
/// texts are returned unchanged.
pub fn ltr(text: &str) -> String {
    if text.is_empty() || text.starts_with('\u{2066}') {
        return text.to_string();
    }
    format!("\u{2066}{text}\u{2069}")
}

#[cfg(test)]
mod tests {
    use super::ltr;

    #[test]
    fn a_path_is_wrapped_as_one_isolate() {
        assert_eq!(ltr("/home/u/app"), "\u{2066}/home/u/app\u{2069}");
    }

    #[test]
    fn nothing_is_wrapped_twice_and_empty_stays_empty() {
        let once = ltr("/home/u/app");
        assert_eq!(ltr(&once), once);
        assert_eq!(ltr(""), "");
    }
}

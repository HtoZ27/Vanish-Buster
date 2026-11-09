//! Minimal JSON writer (no dependencies).

/// Escape a string for use inside a JSON document.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// A JSON string value.
pub fn string(s: &str) -> String {
    format!("\"{}\"", escape(s))
}

/// A JSON number value.
pub fn number(n: u64) -> String {
    n.to_string()
}

/// A JSON boolean value.
pub fn boolean(b: bool) -> String {
    if b {
        "true".into()
    } else {
        "false".into()
    }
}

/// A JSON null value.
pub fn null() -> String {
    "null".to_string()
}

/// A JSON array of strings.
pub fn string_array(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|s| string(s)).collect();
    format!("[{}]", parts.join(","))
}

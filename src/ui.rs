//! Terminal presentation helpers: language, colors, widths, tables.

use std::io::IsTerminal;
use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0); // 0 = English, 1 = Arabic
static COLOR: AtomicU8 = AtomicU8::new(255); // 0 = off, 1 = on, 255 = auto-detect

/// Resolve UI language. Explicit code wins, then `UI_LANG`, then locale vars.
pub fn init_lang(code: Option<&str>) {
    let raw = match code {
        Some(c) if !c.is_empty() => c.to_string(),
        _ => std::env::var("UI_LANG")
            .or_else(|_| std::env::var("LC_ALL"))
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default(),
    };
    let low = raw.to_lowercase();
    let arabic = low.starts_with("ar")
        || low.contains("_ar.")
        || low.contains("_ar_")
        || low.contains("-ar.");
    LANG.store(u8::from(arabic), Ordering::Relaxed);
}

/// Pick the right side of a bilingual string pair.
pub fn tr<'a>(en: &'a str, ar: &'a str) -> &'a str {
    if LANG.load(Ordering::Relaxed) == 1 {
        ar
    } else {
        en
    }
}

pub fn is_arabic() -> bool {
    LANG.load(Ordering::Relaxed) == 1
}

/// Format a bilingual message, evaluating only the side that is used.
///
/// ```ignore
/// let msg = t!("removed '{}'", "تمت إزالة '{}'");
/// ```
#[macro_export]
macro_rules! t {
    ($en:expr, $ar:expr $(,)?) => {
        if $crate::ui::is_arabic() {
            format!($ar)
        } else {
            format!($en)
        }
    };
    ($en:expr, $ar:expr, $($rest:tt)*) => {
        if $crate::ui::is_arabic() {
            format!($ar, $($rest)*)
        } else {
            format!($en, $($rest)*)
        }
    };
}

/// Force colors on/off. `None` means auto-detect at call time.
pub fn set_color(choice: Option<bool>) {
    let v = match choice {
        Some(true) => 1,
        Some(false) => 0,
        None => 255,
    };
    COLOR.store(v, Ordering::Relaxed);
}

pub fn color_enabled() -> bool {
    match COLOR.load(Ordering::Relaxed) {
        0 => false,
        1 => true,
        _ => {
            if std::env::var_os("NO_COLOR").is_some() {
                return false;
            }
            if std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false) {
                return false;
            }
            std::io::stdout().is_terminal()
        }
    }
}

fn wrap(code: &str, s: &str) -> String {
    if color_enabled() {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str) -> String {
    wrap("1", s)
}
pub fn dim(s: &str) -> String {
    wrap("2", s)
}
pub fn red(s: &str) -> String {
    wrap("31", s)
}
pub fn green(s: &str) -> String {
    wrap("32", s)
}
pub fn yellow(s: &str) -> String {
    wrap("33", s)
}
pub fn blue(s: &str) -> String {
    wrap("34", s)
}
pub fn magenta(s: &str) -> String {
    wrap("35", s)
}
pub fn cyan(s: &str) -> String {
    wrap("36", s)
}
pub fn bold_red(s: &str) -> String {
    wrap("1;31", s)
}
pub fn bold_cyan(s: &str) -> String {
    wrap("1;36", s)
}

/// Display width of a string in terminal cells (counts chars, not bytes).
/// Combining marks are ignored; CJK/Arabic presentation forms count as one.
pub fn width(s: &str) -> usize {
    s.chars().filter(|c| !is_combining(*c)).count()
}

/// Pad `s` on the right to `w` display columns.
pub fn pad_right(s: &str, w: usize) -> String {
    let cur = width(s);
    if cur >= w {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(w - cur))
    }
}

/// Truncate `s` to at most `w` display columns, appending an ellipsis.
pub fn truncate(s: &str, w: usize) -> String {
    if width(s) <= w {
        return s.to_string();
    }
    if w <= 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for c in s.chars() {
        let cw = if is_combining(c) { 0 } else { 1 };
        if used + cw > w - 1 {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('…');
    out
}

fn is_combining(c: char) -> bool {
    // Common combining marks plus zero-width joiners/spaces.
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{064B}'..='\u{065F}'
            | '\u{0670}'
            | '\u{06D6}'..='\u{06ED}'
    )
}

/// Human readable size from KiB.
pub fn human_size(kb: u64) -> String {
    if kb == 0 {
        return "-".to_string();
    }
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    let mut v = kb as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{kb} {}", UNITS[0])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Print a section header.
pub fn header(title: &str) {
    println!("{}", bold_cyan(title));
}

/// Print a success line to stdout.
pub fn ok(msg: &str) {
    println!("{} {msg}", green("✔"));
}

/// Print a warning line to stdout.
pub fn warn(msg: &str) {
    println!("{} {msg}", yellow("!"));
}

/// Print an error line to stderr.
pub fn err(msg: &str) {
    eprintln!("{} {msg}", bold_red("✘"));
}

/// Print an informational line to stdout.
pub fn info(msg: &str) {
    println!("{msg}");
}

/// A simple aligned text table.
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(headers: &[&str]) -> Self {
        Table {
            headers: headers.iter().map(|h| h.to_string()).collect(),
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Render the table with padded columns.
    pub fn render(&self) -> String {
        let cols = self.headers.len();
        let mut widths: Vec<usize> = self.headers.iter().map(|h| width(h)).collect();
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate().take(cols) {
                widths[i] = widths[i].max(width(cell));
            }
        }

        let mut out = String::new();
        let header: Vec<String> = self
            .headers
            .iter()
            .enumerate()
            .map(|(i, h)| pad_right(h, widths[i]))
            .collect();
        out.push_str(&format!("{}\n", dim(header.join("  ").trim_end())));

        for row in &self.rows {
            let cells: Vec<String> = row
                .iter()
                .enumerate()
                .take(cols)
                .map(|(i, c)| pad_right(c, widths[i]))
                .collect();
            out.push_str(&format!("{}\n", cells.join("  ").trim_end()));
        }
        out
    }
}

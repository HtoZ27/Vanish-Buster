//! The log of what this program did.
//!
//! Every removal and every cleanup is written to a file of the user, under
//! the state directory of the desktop conventions. The log never holds the
//! output of a command; it holds what was asked, what package manager was
//! asked, whether it ran and the first line of the reason when it failed.
//! That is enough to answer "what did I remove last week?" without keeping a
//! copy of the terminal.
//!
//! The file is one entry per line, with tab-separated fields:
//! time, action, backend, packages, result, detail. The packages of one
//! operation are separated by the unit separator, so a name with a comma
//! stays one name.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The log keeps the last thousand operations. Older ones are not needed to
/// answer what happened recently, and the file must not grow for ever.
pub const MAX_ENTRIES: usize = 1000;

/// One operation of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The time of the operation, in UTC.
    pub time: String,
    /// `remove` or `clean`.
    pub action: String,
    /// The package managers that ran, separated by a comma.
    pub backend: String,
    /// The packages that were asked for.
    pub packages: Vec<String>,
    /// `ok` or `failed`.
    pub result: String,
    /// Why it failed, on one line; empty when it succeeded.
    pub detail: String,
}

/// The file of the log, if the home of the user can be found.
pub fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            let home = std::env::var_os("HOME")?;
            if home.is_empty() {
                return None;
            }
            PathBuf::from(home).join(".local/state")
        }
    };
    Some(base.join("vanish-buster").join("history.log"))
}

/// The file used while the log is being shortened.
fn temporary(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

/// Keep the last [`MAX_ENTRIES`] entries, oldest first.
///
/// A log that is written for years must not grow for ever. The new content is
/// written beside the log and then swapped in, so an interrupted rotation
/// leaves the old log intact.
fn rotate(path: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() <= MAX_ENTRIES {
        return Ok(());
    }
    lines.drain(..lines.len() - MAX_ENTRIES);
    let body = format!("{}\n", lines.join("\n"));
    let temp = temporary(path);
    std::fs::write(&temp, &body)?;
    if std::fs::rename(&temp, path).is_err() {
        // A platform that cannot rename over an existing file still gets a
        // bounded log; the temporary file is harmless if this write fails.
        std::fs::write(path, &body)?;
    }
    Ok(())
}

/// Write one operation.
///
/// A log that cannot be written never fails the operation: the packages are
/// the work of the program, the log is a courtesy. The caller ignores the
/// result.
pub fn log(
    action: &str,
    backend: &str,
    packages: &[String],
    result: &str,
    detail: &str,
) -> std::io::Result<()> {
    let Some(path) = path() else {
        return Ok(());
    };
    log_at(&path, action, backend, packages, result, detail)
}

/// Write one operation to a known file. A caller that moves a path to the
/// trash uses this to audit every single path, and the test uses it without
/// touching the log of the person running the tests.
pub fn log_at(
    path: &Path,
    action: &str,
    backend: &str,
    packages: &[String],
    result: &str,
    detail: &str,
) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let packages = packages
        .iter()
        .map(|name| name.replace(['\t', '\n', '\r', '\u{1f}'], " "))
        .collect::<Vec<_>>()
        .join("\u{1f}");
    let detail = one_line(detail);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    writeln!(
        file,
        "{}\t{}\t{}\t{}\t{}\t{}",
        now(),
        one_line(action),
        one_line(backend),
        packages,
        one_line(result),
        detail
    )?;
    drop(file);
    // The log is a courtesy: a failed rotation never fails an operation.
    let _ = rotate(&path);
    Ok(())
}

/// The last `limit` entries, oldest first.
pub fn entries(limit: usize) -> std::io::Result<Vec<Entry>> {
    let Some(path) = path() else {
        return Ok(Vec::new());
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() > limit {
        lines = lines.split_off(lines.len() - limit);
    }
    Ok(lines.iter().filter_map(|line| parse_line(line)).collect())
}

/// Remove every entry.
pub fn clear() -> std::io::Result<()> {
    let Some(path) = path() else {
        return Ok(());
    };
    match std::fs::remove_file(temporary(&path)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Parse one line written by [`log`].
fn parse_line(line: &str) -> Option<Entry> {
    let mut fields = line.splitn(6, '\t');
    let time = fields.next()?.to_string();
    let action = fields.next()?.to_string();
    let backend = fields.next()?.to_string();
    let packages = fields
        .next()?
        .split('\u{1f}')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    let result = fields.next()?.to_string();
    let detail = fields.next().unwrap_or("").to_string();
    Some(Entry {
        time,
        action,
        backend,
        packages,
        result,
        detail,
    })
}

/// Replace every character that would break the line format.
fn one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
        .trim()
        .chars()
        .take(2000)
        .collect()
}

/// The current time, in UTC.
fn now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_time(secs)
}

/// An epoch in seconds as `YYYY-MM-DD HH:MM:SSZ`.
fn format_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// The civil date of a count of days since 1970-01-01.
///
/// The algorithm is the one of Howard Hinnant's `civil_from_days`: it works
/// for every day of the proleptic Gregorian calendar without a table.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + if month <= 2 { 1 } else { 0 },
        month as u32,
        day as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_epoch_is_the_first_day_of_1970() {
        assert_eq!(format_time(0), "1970-01-01 00:00:00Z");
        assert_eq!(format_time(86_399), "1970-01-01 23:59:59Z");
        assert_eq!(format_time(86_400), "1970-01-02 00:00:00Z");
    }

    #[test]
    fn a_known_time_has_the_known_date() {
        assert_eq!(format_time(1_700_000_000), "2023-11-14 22:13:20Z");
        // A leap day.
        assert_eq!(format_time(1_709_164_800), "2024-02-29 00:00:00Z");
    }

    #[test]
    fn a_line_survives_a_round_trip() {
        let entry = Entry {
            time: "2026-01-02 03:04:05Z".to_string(),
            action: "remove".to_string(),
            backend: "apt".to_string(),
            packages: vec!["htop".to_string(), "Brave Browser".to_string()],
            result: "ok".to_string(),
            detail: "nothing to say".to_string(),
        };
        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            entry.time,
            entry.action,
            entry.backend,
            entry.packages.join("\u{1f}"),
            entry.result,
            entry.detail
        );
        assert_eq!(parse_line(&line), Some(entry));
    }

    #[test]
    fn a_detail_with_a_newline_stays_on_one_line() {
        assert_eq!(one_line("a\nb\tc"), "a b c");
    }

    /// A log with a known first line to drop and a known last line to keep.
    fn log_in(dir: &Path, count: usize) -> PathBuf {
        let path = dir.join("vanish-buster/history.log");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines = (0..count)
            .map(|i| format!("2026-01-01 00:00:{:02}Z\tremove\tapt\tpkg{i}\tok\t", i % 60))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, format!("{lines}\n")).unwrap();
        path
    }

    #[test]
    fn a_long_log_keeps_only_the_last_entries() {
        let dir = std::env::temp_dir().join(format!("vanish-rotate-{}", std::process::id()));
        let path = log_in(&dir, MAX_ENTRIES + 25);
        rotate(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), MAX_ENTRIES);
        assert!(lines[0].contains("pkg25"), "the oldest kept entry is wrong");
        assert!(
            lines
                .last()
                .unwrap()
                .contains(&format!("pkg{}", MAX_ENTRIES + 24)),
            "the newest entry was lost"
        );
        assert!(
            !temporary(&path).exists(),
            "the temporary file was left behind"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_short_log_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("vanish-short-{}", std::process::id()));
        let path = log_in(&dir, 5);
        let before = std::fs::read_to_string(&path).unwrap();
        rotate(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_entry_goes_to_the_file_it_is_given() {
        let dir = std::env::temp_dir().join(format!("vanish-log-at-{}", std::process::id()));
        let path = dir.join("vanish-buster/history.log");
        log_at(
            &path,
            "clean",
            "trash",
            &["/home/u/.config/app".to_string()],
            "ok",
            "",
        )
        .unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        assert!(
            text.contains("clean\ttrash\t/home/u/.config/app\tok\t"),
            "{text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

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

/// The most audit lines one operation may keep. The newest paths are kept
/// beside the summary, so a huge cleanup cannot hold the log open for ever.
const MAX_AUDIT_LINES: usize = MAX_ENTRIES;

/// The most lines the file may keep in total, including audits. The current
/// thousand two-audit operations fit below this ceiling.
const MAX_LINES: usize = MAX_ENTRIES * 4;

/// An audit line may grow the file up to this size before a rotation is
/// forced without waiting for the summary that normally follows it.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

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

/// Keep the last [`MAX_ENTRIES`] operations and bound the audit lines.
///
/// An operation is a line that is not the audit of one moved path: the audit
/// lines are written just before the summary of the operation they belong to.
/// Rotation keeps the newest complete operations whole, trims the oldest
/// audit lines of an operation that exceeds [`MAX_AUDIT_LINES`], and drops the
/// oldest whole operations when the file exceeds [`MAX_LINES`]. The new
/// content is written beside the log and then swapped in, so an interrupted
/// rotation leaves the old log intact.
fn rotate(path: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let original_len = lines.len();
    if original_len <= MAX_ENTRIES {
        return Ok(());
    }
    let mut groups: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in lines {
        current.push(line);
        if !is_audit(line) {
            groups.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }

    // An operation with too many paths keeps its summary and newest audits;
    // the oldest audits go first.
    for group in &mut groups {
        let audits = group.iter().filter(|line| is_audit(line)).count();
        if audits > MAX_AUDIT_LINES {
            let drop_count = audits - MAX_AUDIT_LINES;
            let mut seen = 0;
            group.retain(|line| {
                if !is_audit(line) {
                    return true;
                }
                seen += 1;
                seen > drop_count
            });
        }
    }

    // Keep at most MAX_ENTRIES complete operations. A trailing unfinished
    // audit group does not count as an operation yet, but stays attached.
    let completed = groups
        .iter()
        .filter(|group| group.last().map(|line| !is_audit(line)).unwrap_or(false))
        .count();
    let mut drop_completed = completed.saturating_sub(MAX_ENTRIES);
    if drop_completed > 0 {
        groups.retain(|group| {
            let complete = group.last().map(|line| !is_audit(line)).unwrap_or(false);
            if complete && drop_completed > 0 {
                drop_completed -= 1;
                false
            } else {
                true
            }
        });
    }

    // Bound the whole file by dropping the oldest whole groups.
    let mut total: usize = groups.iter().map(Vec::len).sum();
    let mut first = 0;
    while total > MAX_LINES && first + 1 < groups.len() {
        total -= groups[first].len();
        first += 1;
    }
    let kept: Vec<&str> = groups[first..]
        .iter()
        .flat_map(|group| group.iter().copied())
        .collect();
    if kept.len() == original_len {
        // Everything fits under the operation, audit and line caps.
        return Ok(());
    }
    let body = format!("{}\n", kept.join("\n"));
    let temp = temporary(path);
    std::fs::write(&temp, &body)?;
    if std::fs::rename(&temp, path).is_err() {
        // A platform that cannot rename over an existing file still gets a
        // bounded log; the temporary file is harmless if this write fails.
        std::fs::write(path, &body)?;
    }
    Ok(())
}

/// True when an audit append has grown the file past the hard byte ceiling.
fn too_large(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.len() > MAX_BYTES)
        .unwrap_or(false)
}

/// True when the line is the audit of one moved path, written before the
/// summary of the operation that moved it.
fn is_audit(line: &str) -> bool {
    line.split('\t').nth(2) == Some("trash")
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
        .open(path)?;
    let line = format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        now(),
        one_line(action),
        one_line(backend),
        packages,
        one_line(result),
        detail
    );
    let audit = is_audit(&line);
    writeln!(file, "{line}")?;
    drop(file);
    // Audit lines are appended in a burst before the summary of their
    // operation: rotating on each one would read the log over and over.
    // An audit line only rotates when it passes the hard byte ceiling.
    if !audit || too_large(path) {
        // The log is a courtesy: a failed rotation never fails an operation.
        let _ = rotate(path);
    }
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
mod tests;

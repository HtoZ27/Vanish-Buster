//! The freedesktop Trash.
//!
//! A file of the user is never deleted outright: it is moved to the trash,
//! where the desktop can restore it. The module first asks `gio`, the library
//! of the desktop, and falls back to the trash of the specification when
//! `gio` is not installed or refuses the file (a different mount, for
//! example). The fallback writes both the file and its `.trashinfo` entry, so
//! the desktop still lists it and still knows where it came from.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

mod restore;
mod tag;

pub use restore::restore_last;

/// The batch of one cleanup, shared by every path it moves.
static BATCH: OnceLock<Mutex<Option<u64>>> = OnceLock::new();

fn batch() -> &'static Mutex<Option<u64>> {
    BATCH.get_or_init(|| Mutex::new(None))
}

/// Mark the start of a cleanup. Every path moved until [`end_cleanup`] gets
/// the same batch, so the trash can undo that cleanup and nothing else. The
/// mark is the nanosecond clock, so two cleanups of the same second stay
/// two batches.
pub fn begin_cleanup() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos() as u64)
        .unwrap_or(0);
    *batch().lock().unwrap() = Some(nanos);
}

/// Close the batch; a later cleanup gets a new mark.
pub fn end_cleanup() {
    *batch().lock().unwrap() = None;
}

/// Move one path to the trash.
///
/// A path that is already gone is not an error: the caller asked for it to be
/// out of the way, and it is.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    if path == Path::new("/") {
        return Err("refusing to move the root of the filesystem to the trash".to_string());
    }

    // The desktop knows the mount points and the trash of every one of them.
    if let Some(gio) = crate::proc::which("gio") {
        let before = tag::snapshot(path);
        let out = Command::new(gio)
            .arg("trash")
            .arg("--")
            .arg(path)
            .output()
            .map_err(|e| format!("gio: {e}"))?;
        if out.status.success() {
            // gio wrote the entry itself; give it the batch of this cleanup
            // so the undo can find it.
            tag::mark_new(path, &before);
            audit(path);
            return Ok(());
        }
    }

    let root = trash_root().ok_or_else(|| "the home of the user is not known".to_string())?;
    let mark = *batch().lock().unwrap();
    trash_into(&root, path, unix_seconds(SystemTime::now()), mark)?;
    audit(path);
    Ok(())
}

/// Record one path that has just been moved, for the audit of a cleanup.
///
/// The log is a courtesy: a path is never left in the trash just because its
/// line could not be written.
fn audit(path: &Path) {
    let Some(log) = crate::history::path() else {
        return;
    };
    let name = path.to_string_lossy().to_string();
    let _ = crate::history::log_at(&log, "clean", "trash", &[name], "ok", "");
}

/// The trash of the home of the user.
fn trash_root() -> Option<PathBuf> {
    if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
        let data = PathBuf::from(data);
        if !data.as_os_str().is_empty() {
            return Some(data.join("Trash"));
        }
    }
    let home = std::env::var_os("HOME")?;
    let home = PathBuf::from(home);
    if home.as_os_str().is_empty() {
        return None;
    }
    Some(home.join(".local/share/Trash"))
}

/// Move `path` into the trash rooted at `root`.
///
/// Split from [`move_to_trash`] so that the rules of the specification — a
/// unique name, a `.trashinfo` entry with the original path and the date —
/// are tested without touching the trash of the person running the tests.
fn trash_into(root: &Path, path: &Path, now: u64, batch: Option<u64>) -> Result<(), String> {
    let files = root.join("files");
    let info = root.join("info");
    fs::create_dir_all(&files).map_err(|e| format!("{}: {e}", files.display()))?;
    fs::create_dir_all(&info).map_err(|e| format!("{}: {e}", info.display()))?;

    let raw_name = path
        .file_name()
        .filter(|n| !n.is_empty())
        .ok_or_else(|| format!("{} has no name", path.display()))?;
    let name = unique_name(&files, &info, raw_name);
    let target = files.join(&name);

    move_path(path, &target)?;

    // The original path is written as the bytes it is: a name that is not
    // valid UTF-8 must still match the file the user wants back.
    let mut entry = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        percent_encode_bytes(path.as_os_str().as_bytes()),
        date_time(now)
    );
    if let Some(batch) = batch {
        // Only a cleanup of this program carries a batch; a file the user
        // trashed from the desktop is never part of an undo here.
        entry.push_str(&format!("X-VanishBuster-Batch={batch}\n"));
    }
    let mut entry_name = name.clone();
    entry_name.push(".trashinfo");
    let entry_path = info.join(&entry_name);
    if let Err(e) = fs::write(&entry_path, entry) {
        // Put the file back rather than leave it in the trash without an
        // entry: a file the desktop cannot list is a file the user cannot
        // restore.
        let _ = move_path(&target, path);
        return Err(format!("{}: {e}", entry_path.display()));
    }
    Ok(())
}

/// A name that no other file of the trash carries.
fn unique_name(files: &Path, info: &Path, name: &OsStr) -> OsString {
    let mut candidate = name.to_os_string();
    let mut counter = 1u32;
    loop {
        let mut entry = candidate.clone();
        entry.push(".trashinfo");
        let free = !files.join(&candidate).exists() && !info.join(&entry).exists();
        if free {
            return candidate;
        }
        candidate = name.to_os_string();
        candidate.push(format!(".{counter}"));
        counter += 1;
    }
}

/// Move a path, copying it when the trash is on another filesystem.
fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    match fs::rename(from, to) {
        Ok(()) => return Ok(()),
        Err(e) if e.raw_os_error() == Some(18) => {} // EXDEV
        Err(e) => return Err(format!("{}: {e}", from.display())),
    }
    copy_path(from, to)?;
    remove_path(from)
}

/// Copy a file, a link or a whole folder, keeping the permissions.
fn copy_path(from: &Path, to: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(from).map_err(|e| format!("{}: {e}", from.display()))?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from).map_err(|e| format!("{}: {e}", from.display()))?;
        std::os::unix::fs::symlink(&target, to).map_err(|e| format!("{}: {e}", to.display()))?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let entries = fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
            copy_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        let _ = fs::set_permissions(to, meta.permissions());
        return Ok(());
    }
    fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    let _ = fs::set_permissions(to, meta.permissions());
    Ok(())
}

/// Delete a path after it was copied to the trash of another filesystem.
fn remove_path(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))
    } else {
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Percent-encode a path the way the trash specification writes it.
///
/// The separators stay readable; everything that is not unreserved is
/// encoded, including a space and a newline, so the entry stays one line.
pub fn percent_encode(text: &str) -> String {
    percent_encode_bytes(text.as_bytes())
}

/// Percent-encode the bytes of a path.
///
/// A file name need not be valid UTF-8; the entry keeps the exact bytes so
/// that the desktop can put the file back under its real name.
pub fn percent_encode_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for byte in bytes {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The seconds since the Unix epoch.
fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `YYYY-MM-DDThh:mm:ss`, in UTC, as the trash specification asks.
fn date_time(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = rest / 3_600;
    let minute = (rest % 3_600) / 60;
    let second = rest % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

/// The civil date of a count of days since 1970-01-01.
///
/// Howard Hinnant's algorithm, the same one the C++ standard library uses:
/// it is exact for every date the clock can give, including the leap years.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let path = std::env::temp_dir()
                .join(format!("vanish-buster-trash-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the folder of the test");
            Temp(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_path_is_encoded_the_way_the_specification_says() {
        assert_eq!(
            percent_encode("/home/user/A file.txt"),
            "/home/user/A%20file.txt"
        );
        assert_eq!(percent_encode("/a/b#c?d"), "/a/b%23c%3Fd");
        assert_eq!(
            percent_encode("/home/user/مرحبا"),
            "/home/user/%D9%85%D8%B1%D8%AD%D8%A8%D8%A7"
        );
    }

    #[test]
    fn the_date_is_the_one_of_the_epoch_and_of_a_known_day() {
        assert_eq!(date_time(0), "1970-01-01T00:00:00");
        // 2024-02-29T12:34:56 UTC
        assert_eq!(date_time(1_709_210_096), "2024-02-29T12:34:56");
    }

    #[test]
    fn a_file_reaches_the_trash_with_an_entry_that_names_it() {
        let temp = Temp::new("one");
        let root = temp.0.join("Trash");
        let file = temp.0.join("note.txt");
        fs::write(&file, b"hello").unwrap();

        trash_into(&root, &file, 0, None).unwrap();

        assert!(!file.exists());
        assert_eq!(fs::read(root.join("files/note.txt")).unwrap(), b"hello");
        let entry = fs::read_to_string(root.join("info/note.txt.trashinfo")).unwrap();
        assert!(entry.contains("[Trash Info]"));
        assert!(entry.contains("note.txt"));
        assert!(entry.contains("1970-01-01T00:00:00"));
    }

    #[test]
    fn a_second_file_of_the_same_name_does_not_erase_the_first() {
        let temp = Temp::new("two");
        let root = temp.0.join("Trash");
        let first = temp.0.join("one").join("report.log");
        let second = temp.0.join("two").join("report.log");
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::create_dir_all(second.parent().unwrap()).unwrap();
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();

        trash_into(&root, &first, 1, None).unwrap();
        trash_into(&root, &second, 2, None).unwrap();

        assert_eq!(fs::read(root.join("files/report.log")).unwrap(), b"first");
        assert_eq!(
            fs::read(root.join("files/report.log.1")).unwrap(),
            b"second"
        );
        assert!(root.join("info/report.log.1.trashinfo").exists());
    }

    #[test]
    fn a_name_that_is_not_utf8_keeps_its_bytes_in_the_entry() {
        use std::os::unix::ffi::OsStringExt;
        let temp = Temp::new("bytes");
        let root = temp.0.join("Trash");
        let name = OsString::from_vec(vec![b'n', 0x80]);
        let file = temp.0.join(&name);
        fs::write(&file, b"data").unwrap();

        trash_into(&root, &file, 0, None).unwrap();

        assert!(root.join("files").join(&name).exists());
        let mut entry_name = name.clone();
        entry_name.push(".trashinfo");
        let entry = fs::read(root.join("info").join(&entry_name)).unwrap();
        let text = String::from_utf8_lossy(&entry);
        assert!(text.contains("n%80"), "{text}");
    }

    #[test]
    fn a_folder_reaches_the_trash_with_what_is_inside_it() {
        let temp = Temp::new("folder");
        let root = temp.0.join("Trash");
        let folder = temp.0.join("settings");
        fs::create_dir_all(folder.join("deep")).unwrap();
        fs::write(folder.join("deep/value"), b"42").unwrap();

        trash_into(&root, &folder, 3, None).unwrap();

        assert!(!folder.exists());
        assert_eq!(
            fs::read(root.join("files/settings/deep/value")).unwrap(),
            b"42"
        );
    }
}

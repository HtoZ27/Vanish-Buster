//! Tag the `.trashinfo` that `gio trash` writes with the batch of the cleanup.
//!
//! `gio` writes the entry itself and knows nothing of our batch, so a cleanup
//! that went through `gio` would be invisible to the undo. The entry is found
//! by comparing the info directories before and after the move: the new entry
//! whose `Path=` is the moved path gets the batch line appended, and nothing
//! else is touched.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The info directories a move can write to: the trash of the home and the
/// trash of the mount the path lives on.
pub fn info_dirs(path: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = super::trash_root() {
        dirs.push(root.join("info"));
    }
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    if let Some(dir) = topdir_info(&mounts, path) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs.retain(|dir| dir.is_dir());
    dirs
}

/// Snapshot of the entries of the info directories, taken before a move.
pub fn snapshot(path: &Path) -> HashSet<PathBuf> {
    let mut before = HashSet::new();
    for dir in info_dirs(path) {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                before.insert(entry.path());
            }
        }
    }
    before
}

/// Append the batch of the current cleanup to the entry `gio` just wrote.
///
/// An error means the entry was found but the mark could not be written, or
/// that none of the info directories named the moved path. The caller keeps
/// the move (it succeeded) and records the reason, so an undo that cannot
/// see the path is not silent.
pub fn mark_new(path: &Path, before: &HashSet<PathBuf>) -> Result<(), String> {
    mark_new_in(&info_dirs(path), path, before)
}

/// The same over known info directories, so a test can use its own trash.
fn mark_new_in(dirs: &[PathBuf], path: &Path, before: &HashSet<PathBuf>) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let Some(batch) = *super::batch().lock().unwrap() else {
        return Ok(());
    };
    let encoded = super::percent_encode_bytes(path.as_os_str().as_bytes());
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let entry = entry.path();
            if before.contains(&entry) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&entry) else {
                continue;
            };
            if !names_path(&text, &encoded) {
                continue;
            }
            if has_batch(&text) {
                return Ok(());
            }
            return append_batch(&entry, batch);
        }
    }
    Err("no new trash entry names the moved path".to_string())
}

/// Add the batch line to one entry. The entry was just written by `gio`, so
/// nothing else rewrites it while the line is appended.
fn append_batch(info: &Path, batch: u64) -> Result<(), String> {
    let mut text =
        fs::read_to_string(info).map_err(|error| format!("{}: {error}", info.display()))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("X-VanishBuster-Batch={batch}\n"));
    fs::write(info, text).map_err(|error| format!("{}: {error}", info.display()))
}

/// True when the entry says the moved path was the original of the file.
fn names_path(text: &str, encoded: &str) -> bool {
    text.lines()
        .any(|line| line.strip_prefix("Path=") == Some(encoded))
}

/// True when the entry already carries a batch.
fn has_batch(text: &str) -> bool {
    text.lines()
        .any(|line| line.starts_with("X-VanishBuster-Batch="))
}

/// The info directory of the topdir trash of the mount of `path`, when the
/// mount has one: `.Trash/<uid>` under a sticky `.Trash`, else `.Trash-<uid>`.
fn topdir_info(mounts: &str, path: &Path) -> Option<PathBuf> {
    let mount = longest_mount(mounts, path)?;
    let uid = uid();
    let trash = mount.join(".Trash");
    let per_user = if sticky_dir(&trash) {
        trash.join(uid.to_string())
    } else {
        mount.join(format!(".Trash-{uid}"))
    };
    let info = per_user.join("info");
    if info.is_dir() {
        Some(info)
    } else {
        None
    }
}

/// The mount point that holds the path: the longest one that is a prefix.
fn longest_mount(mounts: &str, path: &Path) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let _device = fields.next()?;
        let Some(mount) = fields.next() else {
            continue;
        };
        let mount = PathBuf::from(unescape(mount));
        if path.starts_with(&mount) {
            let len = mount.as_os_str().len();
            if best.as_ref().map_or(true, |(best_len, _)| len > *best_len) {
                best = Some((len, mount));
            }
        }
    }
    best.map(|(_, mount)| mount)
}

/// The octal escapes of `/proc/self/mounts` (`\040` is a space, and so on).
fn unescape(text: &str) -> String {
    text.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// True when the folder is a directory with the sticky bit, the mark of the
/// shared `.Trash` of the specification.
fn sticky_dir(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_dir() && meta.permissions().mode() & 0o1000 != 0)
        .unwrap_or(false)
}

/// The uid of the process, read from `/proc/self/status` without a dependency.
fn uid() -> u32 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    uid_from_status(&status).unwrap_or(0)
}

fn uid_from_status(status: &str) -> Option<u32> {
    let line = status.lines().find(|line| line.starts_with("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The batch is one global: tests that set it run one after another.
    static BATCH_LOCK: Mutex<()> = Mutex::new(());

    fn temp(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("vanish-tag-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("info")).unwrap();
        path
    }

    #[test]
    fn the_longest_mount_wins_and_escapes_are_read() {
        let mounts = "sysfs /sys sysfs rw 0 0\n/dev/sda1 / rw 0 0\n\
                      /dev/sdb1 /mnt/my\\040data ext4 rw 0 0\n";
        let path = Path::new("/mnt/my data/app/config");
        assert_eq!(
            longest_mount(mounts, path),
            Some(PathBuf::from("/mnt/my data"))
        );
        assert_eq!(
            longest_mount(mounts, Path::new("/home/u/x")),
            Some(PathBuf::from("/"))
        );
        assert_eq!(longest_mount("", Path::new("/x")), None);
    }

    #[test]
    fn the_uid_is_read_from_the_status() {
        assert_eq!(
            uid_from_status("Name:\tprog\nUid:\t1000\t1000\t1000\t1000\n"),
            Some(1000)
        );
        assert_eq!(uid_from_status("Name:\tprog\n"), None);
    }

    #[test]
    fn only_the_entry_of_the_moved_path_gets_the_batch() {
        let _guard = BATCH_LOCK.lock().unwrap();
        let dir = temp("entries");
        let other = dir.join("info/other.trashinfo");
        fs::write(
            &other,
            "[Trash Info]\nPath=/home/u/other\nDeletionDate=2026-01-01T00:00:00\n",
        )
        .unwrap();
        let moved = dir.join("info/moved.trashinfo");
        fs::write(
            &moved,
            "[Trash Info]\nPath=/home/u/moved\nDeletionDate=2026-01-01T00:00:00\n",
        )
        .unwrap();
        *super::super::batch().lock().unwrap() = Some(77);
        let before: HashSet<PathBuf> = [other.clone()].into_iter().collect();
        mark_new_in(&[dir.join("info")], Path::new("/home/u/moved"), &before).unwrap();

        let text = fs::read_to_string(&moved).unwrap();
        assert!(
            text.contains("X-VanishBuster-Batch=77\n"),
            "the new entry was not tagged:\n{text}"
        );
        // A later cleanup must not rewrite the entry of this one.
        *super::super::batch().lock().unwrap() = Some(78);
        mark_new_in(
            &[dir.join("info")],
            Path::new("/home/u/moved"),
            &HashSet::new(),
        )
        .unwrap();
        let text = fs::read_to_string(&moved).unwrap();
        assert_eq!(
            text.matches("X-VanishBuster-Batch=").count(),
            1,
            "the batch was written twice"
        );
        let other_text = fs::read_to_string(&other).unwrap();
        assert!(
            !other_text.contains("X-VanishBuster-Batch="),
            "an entry that existed before the move was touched"
        );
        *super::super::batch().lock().unwrap() = None;
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_move_without_a_visible_entry_is_reported() {
        let _guard = BATCH_LOCK.lock().unwrap();
        let dir = temp("missing");
        *super::super::batch().lock().unwrap() = Some(91);
        let error = mark_new_in(
            &[dir.join("Trash/info")],
            Path::new("/home/u/gone"),
            &HashSet::new(),
        )
        .expect_err("an entry that does not exist cannot be tagged");
        assert!(error.contains("no new trash entry"), "{error}");
        // A move outside a cleanup has no mark to write and is not an error.
        *super::super::batch().lock().unwrap() = None;
        mark_new_in(
            &[dir.join("Trash/info")],
            Path::new("/home/u/gone"),
            &HashSet::new(),
        )
        .expect("no open cleanup means nothing to tag");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_gio_move_is_tagged_end_to_end_when_gio_exists() {
        let _guard = BATCH_LOCK.lock().unwrap();
        if crate::proc::which("gio").is_none() {
            eprintln!("skipped: gio is not installed, the end-to-end move cannot run");
            return;
        }
        let home = temp("home");
        let data = temp("data");
        fs::create_dir_all(data.join("Trash/info")).unwrap();
        let saved_data = std::env::var_os("XDG_DATA_HOME");
        let saved_home = std::env::var_os("HOME");
        std::env::set_var("XDG_DATA_HOME", &data);
        std::env::set_var("HOME", &home);

        let file = home.join("leftover");
        fs::write(&file, "data").unwrap();
        super::super::begin_cleanup();
        super::super::move_to_trash(&file).unwrap();
        super::super::end_cleanup();

        let info = fs::read_dir(data.join("Trash/info"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let text = fs::read_to_string(info.path()).unwrap();
        assert!(
            text.contains("X-VanishBuster-Batch="),
            "gio entry was not tagged:\n{text}"
        );
        assert!(data.join("Trash/files/leftover").exists());

        match saved_data {
            Some(value) => std::env::set_var("XDG_DATA_HOME", value),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        match saved_home {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }
        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&data);
    }
}

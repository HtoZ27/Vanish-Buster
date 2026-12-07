//! Undo the last cleanup from the trash of the specification.
//!
//! Every path a cleanup moves carries a batch mark in its `.trashinfo` entry.
//! The newest mark is the last cleanup; only those paths are restored, so a
//! file the user trashed from the desktop is never touched.

use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// One path of the last batch, with the place it came from.
#[derive(Clone, Debug)]
pub struct Trashed {
    /// The entry that says where the file came from.
    pub info: PathBuf,
    /// The file in the trash.
    pub file: PathBuf,
    /// The path the file had before the cleanup.
    pub original: PathBuf,
    /// The cleanup that moved it.
    pub batch: u64,
}

/// The entries of the newest cleanup, oldest first.
pub fn last_cleanup() -> Vec<Trashed> {
    let Some(root) = super::trash_root() else {
        return Vec::new();
    };
    last_cleanup_in(&root)
}

/// Read the entries under a known trash root.
fn last_cleanup_in(root: &Path) -> Vec<Trashed> {
    let mut found: Vec<Trashed> = Vec::new();
    let Ok(entries) = std::fs::read_dir(root.join("info")) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let mut original = None;
        let mut batch = None;
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("Path=") {
                original = Some(value);
            } else if let Some(value) = line.strip_prefix("X-VanishBuster-Batch=") {
                batch = value.parse::<u64>().ok();
            }
        }
        let (Some(value), Some(batch)) = (original, batch) else {
            continue;
        };
        let Some(original) = decode(value) else {
            continue;
        };
        let Some(stem) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".trashinfo"))
        else {
            continue;
        };
        let file = root.join("files").join(stem);
        if file.exists() {
            found.push(Trashed {
                info: entry.path(),
                file,
                original,
                batch,
            });
        }
    }
    found.sort_by_key(|item| item.batch);
    let newest = found.last().map(|item| item.batch);
    found.retain(|item| Some(item.batch) == newest);
    found
}

/// The exact bytes the specification wrote in `Path=`.
fn decode(value: &str) -> Option<PathBuf> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let high = (bytes[i + 1] as char).to_digit(16)?;
            let low = (bytes[i + 2] as char).to_digit(16)?;
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

/// A destination is only safe when it is inside the home, does not exist yet,
/// and its parent is a real folder and not a link to somewhere else.
fn safe_target(original: &Path, home: &Path) -> bool {
    if !original.is_absolute() || original == Path::new("/") {
        return false;
    }
    if !original.starts_with(home) {
        return false;
    }
    if original.symlink_metadata().is_ok() {
        return false;
    }
    std::fs::symlink_metadata(original.parent().unwrap_or(Path::new("/")))
        .map(|meta| meta.file_type().is_dir())
        .unwrap_or(false)
}

/// Put one file back. A line without a file is harmless; the file stays in
/// the trash if the destination cannot be used.
fn restore_one(item: &Trashed, home: &Path) -> Result<(), String> {
    if !safe_target(&item.original, home) {
        return Err(format!(
            "{} is not a safe destination",
            item.original.display()
        ));
    }
    super::move_path(&item.file, &item.original)?;
    let _ = std::fs::remove_file(&item.info);
    Ok(())
}

/// Restore the newest cleanup. Returns the number of paths brought back.
///
/// The move takes the same lock as a removal: a cleanup that is moving paths
/// to the trash and an undo that is moving them back must not interleave.
pub fn restore_last() -> Result<usize, String> {
    let _lock = crate::lock::RemovalLock::acquire()?;
    let Some(home) = std::env::var_os("HOME") else {
        return Err("the home of the user is not known".to_string());
    };
    let home = PathBuf::from(home);
    let mut restored = 0;
    let mut errors: Vec<String> = Vec::new();
    for item in last_cleanup() {
        match restore_one(&item, &home) {
            Ok(()) => restored += 1,
            Err(error) => errors.push(format!("{}: {error}", item.original.display())),
        }
    }
    if errors.is_empty() {
        Ok(restored)
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let path =
                std::env::temp_dir().join(format!("vanish-restore-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("Trash/files")).unwrap();
            std::fs::create_dir_all(path.join("Trash/info")).unwrap();
            Temp(path)
        }

        /// One trashed path with a batch mark and the file still in place.
        fn entry(&self, name: &str, batch: u64, home: &Path) -> Trashed {
            let original = home.join(name);
            let file = self.0.join("Trash/files").join(name);
            std::fs::write(&file, name).unwrap();
            let info = self.0.join("Trash/info").join(format!("{name}.trashinfo"));
            std::fs::write(
                &info,
                format!(
                    "[Trash Info]\nPath={}\nDeletionDate=2026-01-01T00:00:00\nX-VanishBuster-Batch={batch}\n",
                    super::super::percent_encode(&original.to_string_lossy())
                ),
            )
            .unwrap();
            Trashed {
                info,
                file,
                original,
                batch,
            }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_the_newest_batch_is_restored() {
        let temp = Temp::new("batch");
        let home = temp.0.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let old = temp.entry("old", 100, &home);
        let new = temp.entry("new", 200, &home);
        let root = temp.0.join("Trash");

        let found = last_cleanup_in(&root);
        assert_eq!(found.len(), 1, "the older cleanup was not left alone");
        assert_eq!(found[0].original, new.original);

        restore_one(&found[0], &home).unwrap();
        assert_eq!(std::fs::read(&new.original).unwrap(), b"new");
        assert!(!new.file.exists());
        assert!(!new.info.exists());
        assert!(old.file.exists(), "the older cleanup was restored too");
        assert!(std::fs::read(&old.original).is_err());
    }

    #[test]
    fn a_file_the_user_trashed_is_not_an_undo() {
        let temp = Temp::new("user");
        let home = temp.0.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let item = temp.entry("note", 300, &home);
        let text = std::fs::read_to_string(&item.info).unwrap();
        std::fs::write(&item.info, text.replace("X-VanishBuster-Batch=300\n", "")).unwrap();
        assert!(last_cleanup_in(&temp.0.join("Trash")).is_empty());
    }
}

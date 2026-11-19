//! The real size of a package on the disk.
//!
//! The number a package manager reports is the size of the files it knows
//! about, not what the disk really gives to them: a file takes whole blocks,
//! a link takes a little room, and a folder takes a block of its own. The
//! packages of Flatpak report no size at all in the list.
//!
//! This module measures the place a package really takes. A package of dpkg
//! is measured from the list of its files, a folder installed by hand is
//! walked, and a package that knows its size already keeps it. The measuring
//! is done by the caller in a thread of its own: it reads thousands of files
//! for a big package.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::pkg::Package;

/// The place the deployment of a Flatpak application takes, in KiB.
///
/// A system installation lives in the store of the machine; an installation
/// for the user lives in their home. The folder of the application holds the
/// files of the application alone: the runtime it shares with the others is
/// a package of its own and is not counted here twice.
fn flatpak_usage_kb(package: &Package) -> u64 {
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    let user = package.meta.as_deref() == Some("user");
    if let Some(home) = std::env::var_os("HOME") {
        if user {
            roots.push(
                std::path::PathBuf::from(home)
                    .join(".local/share/flatpak/app")
                    .join(&package.name),
            );
        }
    }
    if !user {
        roots.push(std::path::Path::new("/var/lib/flatpak/app").join(&package.name));
    }
    // When the scope is not known, either store may hold the application.
    if package.meta.is_none() {
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(
                std::path::PathBuf::from(home)
                    .join(".local/share/flatpak/app")
                    .join(&package.name),
            );
        }
    }
    roots
        .iter()
        .map(|root| path_usage_kb(root))
        .max()
        .unwrap_or(0)
}

/// The place a package takes on the disk, in KiB.
///
/// `None` means that the size cannot be measured: an unknown backend without
/// a path. Zero is a real answer for a package whose files are empty.
pub fn usage_kb(package: &Package) -> Option<u64> {
    match package.backend {
        "apt" => Some(apt_usage_kb(&package.name)),
        // Flatpak knows the size of what it installed, but the files on the
        // disk take whole blocks and the number it prints is rounded: the
        // folder of the deployment is walked like any other folder.
        "flatpak" => {
            let measured = flatpak_usage_kb(package);
            Some(if measured > 0 {
                measured
            } else {
                package.size_kb
            })
        }
        // Snap keeps the package as one file, and its size is its place.
        "snap" => Some(package.size_kb),
        "appimage" | "manual" => package
            .path
            .as_deref()
            .map(|path| path_usage_kb(Path::new(path)))
            .or(Some(package.size_kb)),
        _ => {
            if package.size_kb > 0 {
                Some(package.size_kb)
            } else {
                package
                    .path
                    .as_deref()
                    .map(|path| path_usage_kb(Path::new(path)))
            }
        }
    }
}

/// The place the files of a package of dpkg take, in KiB.
fn apt_usage_kb(name: &str) -> u64 {
    let files = match crate::proc::capture("dpkg-query", &["-L", name]) {
        Ok(files) => files,
        Err(_) => return 0,
    };
    let mut total: u64 = 0;
    for line in files.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        total += file_usage_kb(Path::new(line));
    }
    total
}

/// The place a file or a whole folder takes, in KiB.
///
/// The links inside the folder are not followed: a link out of the package
/// does not make the package bigger.
pub fn path_usage_kb(path: &Path) -> u64 {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(_) => return 0,
    };
    if !meta.is_dir() {
        return blocks_kb(&meta);
    }
    let mut total = blocks_kb(&meta);
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            total += path_usage_kb(&entry.path());
        }
    }
    total
}

/// The blocks a file takes, with the size of the file as the answer when the
/// file system does not report the blocks.
fn file_usage_kb(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => blocks_kb(&meta),
        Err(_) => 0,
    }
}

fn blocks_kb(meta: &std::fs::Metadata) -> u64 {
    let blocks = meta.blocks();
    if blocks > 0 {
        blocks * 512 / 1024
    } else {
        meta.len() / 1024
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_at_least_as_big_as_its_files() {
        let folder = std::env::temp_dir().join("vanish-buster-disk-test");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("one");
        std::fs::write(&file, vec![0u8; 64 * 1024]).unwrap();
        let usage = path_usage_kb(&folder);
        assert!(usage >= 64, "the folder measured {usage} KiB");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_package_with_a_path_can_be_measured() {
        let file = std::env::temp_dir().join("vanish-buster-disk-one");
        std::fs::write(&file, vec![0u8; 8 * 1024]).unwrap();
        let mut package = Package::new("appimage", "one");
        package.path = Some(file.to_string_lossy().to_string());
        assert!(usage_kb(&package).unwrap() >= 8);
        let _ = std::fs::remove_file(&file);
    }
}

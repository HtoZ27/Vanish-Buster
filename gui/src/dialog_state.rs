//! What the dialogs hold: the operation waiting for its confirmation, the
//! leftover folders of the cleanup dialog and the old kernels.
//!
//! Kept out of [`crate::state`] so that file, which also carries the widget
//! handles of the whole window, stays under its ceiling.

use std::path::PathBuf;

use vanish_buster_core::kernels::KernelGroup;
use vanish_buster_core::orphans::Doubt;
use vanish_buster_core::pkg::Package;

/// The operation that waits for the confirmation of the user.
pub enum Pending {
    /// Remove one package or several at once.
    Remove {
        packages: Vec<Package>,
        /// Remove the settings and the data as well.
        purge: bool,
        /// Remove the dependencies that become unused.
        deps: bool,
    },
    /// Remove the old kernels the user chose in the old-kernels dialog.
    OldKernels { packages: Vec<Package> },
    /// Move the leftover folders the user chose in the cleanup dialog to the
    /// trash.
    Orphans { paths: Vec<PathBuf> },
}

/// One leftover folder, with the choice of the user.
#[derive(Clone, Debug)]
pub struct Orphan {
    /// The name shown to the user.
    pub app: String,
    /// The folder itself.
    pub path: PathBuf,
    /// The size on disk in KiB, 0 until it is measured.
    pub size_kb: u64,
    /// False while a worker is still measuring this folder.
    pub size_known: bool,
    /// True when the user keeps it.
    pub kept: bool,
    /// True when the folder may belong to something the user still uses.
    pub possible: bool,
    /// Why the folder is only a guess. The dialog writes the reason beside
    /// the row, so the `?` is never left undefined.
    pub reason: Option<Doubt>,
}

/// What the old-kernels dialog shows.
///
/// The kernels are grouped by version and flavour, newest first. The user
/// says how many of the newest old kernels each flavour keeps, and can then
/// untick or tick any line of its own.
#[derive(Clone, Debug)]
pub struct Kernels {
    /// The old kernels, newest first.
    pub groups: Vec<KernelGroup>,
    /// True for every kernel the user keeps.
    pub kept: Vec<bool>,
    /// How many of the newest old kernels each flavour keeps.
    pub keep_newest: usize,
}

impl Kernels {
    /// The kernel packages the user chose to remove.
    pub fn selected(&self) -> Vec<Package> {
        self.groups
            .iter()
            .zip(self.kept.iter())
            .filter(|(_, kept)| !**kept)
            .flat_map(|(group, _)| group.packages.iter().cloned())
            .collect()
    }
}

/// What the cleanup dialog shows: the leftover folders and the choice of
/// the user. Nothing is moved unless its line is ticked.
#[derive(Clone, Debug)]
pub struct Orphans {
    /// The leftover folders, one line each.
    pub list: Vec<Orphan>,
}

impl Orphans {
    /// The folders the user chose to move to the trash.
    pub fn selected(&self) -> Vec<PathBuf> {
        self.list
            .iter()
            .filter(|orphan| !orphan.kept)
            .map(|orphan| orphan.path.clone())
            .collect()
    }

    /// The size on disk of the chosen folders, in KiB.
    pub fn selected_kb(&self) -> u64 {
        self.list
            .iter()
            .filter(|orphan| !orphan.kept)
            .map(|orphan| orphan.size_kb)
            .sum()
    }
}

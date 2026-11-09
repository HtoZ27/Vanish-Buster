//! The kernels of the machine.
//!
//! A distribution keeps several kernels: the one that is running, the newest
//! one that was installed for the next start, and the older ones that take
//! space. Removing the running kernel, or the newest one before a restart,
//! can leave a machine that does not start. Removing an old one is a normal
//! way to win back disk space.
//!
//! This module tells the three apart. It recognises the names with which
//! Debian and Ubuntu ship their kernels (`linux-image-6.8.0-45-generic` and
//! the headers and modules that belong to it), and it learns what a backend
//! reports, so that the safety rules can let an old kernel go without ever
//! letting the running one go.
//!
//! The module is shared by every layer: the backends fill the protection of
//! the packages with it, the safety rules ask it whether a name that is about
//! to be removed is one the machine needs, and the interface asks it for the
//! old kernels that can be cleaned.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use crate::pkg::{Package, Protection};

/// The prefixes of the kernel packages of Debian and Ubuntu.
///
/// The longer prefixes come first: `linux-modules-extra-` also starts with
/// `linux-modules-`, and the version that is read from the name must be the
/// one after the whole prefix.
const PREFIXES: &[&str] = &[
    "linux-image-unsigned-",
    "linux-modules-extra-",
    "linux-image-",
    "linux-headers-",
    "linux-modules-",
];

/// A kernel as its packages name it: a version and a flavour.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct KernelId {
    /// The version the packages share, such as `6.8.0-45`.
    version: String,
    /// What the kernel is made for, such as `generic` or `azure`.
    flavor: String,
}

/// The version and the flavour of a kernel package, when the name is one.
///
/// A package such as `linux-image-generic-hwe-24.04` is a metapackage: it has
/// no version of its own, and it is never read as a kernel that can be
/// cleaned.
fn kernel_id(name: &str) -> Option<KernelId> {
    let base = name.split(':').next().unwrap_or(name);
    for prefix in PREFIXES {
        let Some(rest) = base.strip_prefix(prefix) else {
            continue;
        };
        return id_from_versioned(rest);
    }
    None
}

/// The identity of a kernel from the part after its prefix, or from the
/// release the machine is running (`6.8.0-45-generic`).
fn id_from_versioned(rest: &str) -> Option<KernelId> {
    let parts: Vec<&str> = rest.split('-').filter(|part| !part.is_empty()).collect();
    let first = *parts.first()?;
    // The first part is the numeric version, `6.8.0` or `7.0.0`. A
    // metapackage starts with a word and is not a kernel.
    if !first.contains('.') || !first.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let mut version = first.to_string();
    let mut taken = 1;
    if let Some(second) = parts.get(1) {
        // The build number is glued to the version: `6.8.0` + `45`.
        if !second.is_empty() && second.chars().all(|c| c.is_ascii_digit()) {
            version.push('-');
            version.push_str(second);
            taken = 2;
        }
    }
    let flavor = parts[taken..].join("-");
    Some(KernelId { version, flavor })
}

/// True when the name is a versioned kernel package: an image, its headers,
/// or its modules. The metapackages are not.
pub fn is_kernel_package(name: &str) -> bool {
    kernel_id(name).is_some()
}

/// The release of the kernel that is running now, such as `6.8.0-45-generic`.
///
/// It is read from the kernel itself: the process table and the program
/// `uname` are not needed, and the answer cannot be changed by the caller.
pub fn running_release() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|release| release.trim().to_string())
        .unwrap_or_default()
}

/// The kernels that the machine needs: the running one and the newest one of
/// every flavour.
///
/// The newest is taken per flavour on purpose: a machine with a `generic`
/// kernel and an `azure` kernel keeps the newest of each, because either can
/// be the one that starts.
fn needed(packages: &[Package], running: &KernelId) -> HashSet<KernelId> {
    let mut newest: HashMap<String, String> = HashMap::new();
    for package in packages {
        let Some(id) = kernel_id(&package.name) else {
            continue;
        };
        let entry = newest.entry(id.flavor.clone()).or_insert_with(String::new);
        if entry.is_empty() || compare_versions(&id.version, entry).is_gt() {
            *entry = id.version.clone();
        }
    }
    let mut needed: HashSet<KernelId> = HashSet::new();
    for (flavor, version) in newest {
        needed.insert(KernelId { version, flavor });
    }
    needed.insert(running.clone());
    needed
}

/// Compare two versions made of numbers separated by dots and dashes.
fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let numbers = |value: &str| -> Vec<u64> {
        value
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    };
    numbers(left).cmp(&numbers(right))
}

/// What the program has learned about the kernels of the machine.
///
/// The names are kept without their architecture, so that `linux-image-…`
/// and `linux-image-…:amd64` are the same package.
struct Known {
    /// The kernel packages that must not be removed.
    kept: HashSet<String>,
    /// The kernel packages that are old and may be removed.
    old: HashSet<String>,
}

impl Known {
    fn empty() -> Self {
        Known {
            kept: HashSet::new(),
            old: HashSet::new(),
        }
    }
}

static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();

fn known() -> &'static Mutex<Known> {
    KNOWN.get_or_init(|| Mutex::new(Known::empty()))
}

/// Give every kernel package of a fresh list its protection, and remember
/// which kernels the machine needs.
///
/// The protection of the old kernels is cleared: they were reported as
/// protected by the safe-by-default rule that knows no better, and this is
/// the place that knows the whole list and the running kernel. Every other
/// package keeps the protection it had.
pub fn protect(packages: &mut [Package]) {
    let release = running_release();
    let running = id_from_versioned(&release);
    let Some(running) = running else {
        return;
    };
    let needed = needed(packages, &running);

    let mut kept_names: HashSet<String> = HashSet::new();
    let mut old_names: HashSet<String> = HashSet::new();
    for package in packages.iter_mut() {
        let Some(id) = kernel_id(&package.name) else {
            continue;
        };
        let base = package
            .name
            .split(':')
            .next()
            .unwrap_or(&package.name)
            .to_string();
        if needed.contains(&id) {
            let running_now = id == running;
            package.protection = Some(Protection::Critical);
            package.protected_reason = Some(if running_now {
                "the kernel that is running now".to_string()
            } else {
                "the newest kernel installed for the next start".to_string()
            });
            kept_names.insert(base);
        } else {
            package.protection = None;
            package.protected_reason = None;
            old_names.insert(base);
        }
    }
    let mut guard = known().lock().unwrap();
    *guard = Known {
        kept: kept_names,
        old: old_names,
    };
}

/// Whether a kernel package is one the machine needs, or one that is old.
///
/// `None` means that the program has not seen the list of the kernels: the
/// rules then keep the name, because a name that is not known is not a name
/// that can be given away.
pub fn known_kernel(name: &str) -> Option<bool> {
    let base = name.split(':').next().unwrap_or(name).to_string();
    let guard = known().lock().unwrap();
    if guard.kept.contains(&base) {
        return Some(true);
    }
    if guard.old.contains(&base) {
        return Some(false);
    }
    None
}

/// The old kernels of the machine, ready to be removed.
///
/// Every package of an old version comes back: the image, its headers and
/// its modules, so that the disk space of the whole kernel is won back and
/// no piece of it stays behind.
///
/// Only the backends that can tell the kernels apart take part: Debian and
/// Ubuntu today. A package the program knows nothing about is never old.
pub fn old_packages(packages: &[Package]) -> Vec<Package> {
    let release = running_release();
    let Some(running) = id_from_versioned(&release) else {
        return Vec::new();
    };
    let needed = needed(packages, &running);
    let mut old: Vec<Package> = packages
        .iter()
        .filter(|package| package.backend == "apt")
        .filter(|package| !package.is_protected())
        .filter(|package| {
            kernel_id(&package.name)
                .map(|id| !needed.contains(&id))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    old.sort_by(|a, b| a.name.cmp(&b.name));
    old
}

/// The space the old kernels take, in KiB.
pub fn old_size_kb(packages: &[Package]) -> u64 {
    old_packages(packages)
        .iter()
        .map(|package| package.size_kb)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str) -> Package {
        Package::new("apt", name)
    }

    #[test]
    fn the_version_and_the_flavour_are_read_from_the_name() {
        let id = kernel_id("linux-image-7.0.0-38-generic").unwrap();
        assert_eq!(id.version, "7.0.0-38");
        assert_eq!(id.flavor, "generic");

        let id = kernel_id("linux-modules-extra-6.14.0-37-generic").unwrap();
        assert_eq!(id.version, "6.14.0-37");
        assert_eq!(id.flavor, "generic");

        // the metapackages are not kernels with a version
        assert_eq!(kernel_id("linux-image-generic-hwe-24.04"), None);
        assert_eq!(kernel_id("linux-headers-generic"), None);
        // a package that only starts with the name of a kernel
        assert_eq!(kernel_id("linux-image-tools"), None);
    }

    #[test]
    fn the_running_kernel_and_the_newest_one_are_kept() {
        let packages = vec![
            package("linux-image-6.14.0-37-generic"),
            package("linux-image-7.0.0-28-generic"),
            package("linux-image-7.0.0-31-generic"),
            package("linux-image-7.0.0-38-generic"),
            package("linux-headers-7.0.0-31-generic"),
            package("linux-image-generic-hwe-24.04"),
        ];
        let running = id_from_versioned("7.0.0-31-generic").unwrap();
        let needed = needed(&packages, &running);
        assert!(needed.contains(&kernel_id("linux-image-7.0.0-38-generic").unwrap()));
        assert!(needed.contains(&kernel_id("linux-image-7.0.0-31-generic").unwrap()));
        assert!(!needed.contains(&kernel_id("linux-image-7.0.0-28-generic").unwrap()));
        assert!(!needed.contains(&kernel_id("linux-image-6.14.0-37-generic").unwrap()));
    }

    #[test]
    fn an_older_version_compares_lower() {
        assert!(compare_versions("6.14.0-37", "7.0.0-28").is_lt());
        assert!(compare_versions("7.0.0-38", "7.0.0-31").is_gt());
        assert!(compare_versions("6.8.0-45", "6.8.0-45").is_eq());
    }
}

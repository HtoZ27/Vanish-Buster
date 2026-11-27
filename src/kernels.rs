//! The kernels of the machine.
//!
//! A machine keeps one kernel it boots and may keep other kernels that take
//! space. Removing the running kernel can leave a machine that does not
//! start; removing any other one is a normal way to win back disk space.
//!
//! This module finds the kernels of every package manager:
//!
//! - Debian and Ubuntu name the kernel in the package name
//!   (`linux-image-6.8.0-45-generic`, with its headers and modules).
//! - Fedora, RHEL and openSUSE keep several versions of the same package
//!   name (`kernel-core`, `kernel-default`); the version is in the package
//!   metadata, not in the name.
//! - Arch and Alpine install one package per kernel flavour; a derivative
//!   may add a flavour of its own.
//!
//! The names of the flavours are not listed here. A package is a kernel when
//! its name follows the naming rule of its package manager and is not one of
//! the few kernel-adjacent packages that are not a kernel (firmware, user
//! headers, documentation). That keeps a derivative kernel such as
//! `kernel-cachyos` or `linux-xanmod` working without a code change. The
//! version is always read from the package metadata or from the package name,
//! never from a list in this file.
//!
//! The module is shared by every layer: the backends fill the protection of
//! the packages with it, the safety rules ask it whether a name that is about
//! to be removed is one the machine needs, and the interface asks it for the
//! kernels that can be cleaned.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use crate::pkg::{Package, Protection};

/// The prefixes of the kernel packages of Debian and Ubuntu.
///
/// The longer prefixes come first: `linux-modules-extra-` also starts with
/// `linux-modules-`, and the version that is read from the name must be the
/// one after the whole prefix.
const APT_PREFIXES: &[&str] = &[
    "linux-image-unsigned-",
    "linux-modules-extra-",
    "linux-image-",
    "linux-headers-",
    "linux-modules-",
];

/// The package ecosystem that names a kernel in its own way.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum KernelKind {
    Apt,
    Rpm,
    Pacman,
    Apk,
}

impl KernelKind {
    fn of(backend: &str) -> Option<Self> {
        match backend {
            "apt" => Some(KernelKind::Apt),
            "rpm" | "dnf" | "yum" | "zypper" => Some(KernelKind::Rpm),
            "pacman" => Some(KernelKind::Pacman),
            "apk" => Some(KernelKind::Apk),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            KernelKind::Apt => "apt",
            KernelKind::Rpm => "rpm",
            KernelKind::Pacman => "pacman",
            KernelKind::Apk => "apk",
        }
    }
}

/// A kernel as its packages name it: a version and a flavour.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct KernelId {
    /// The package manager whose kernel this is.
    kind: KernelKind,
    /// The version the packages share, such as `6.8.0-45` or
    /// `6.12.5-200.fc41`.
    version: String,
    /// What the kernel is made for, such as `generic`, `azure`, `kernel` or
    /// `kernel-default`.
    flavor: String,
}

/// The identity of a Debian kernel from the part after its prefix, or from
/// the release the machine is running (`6.8.0-45-generic`).
fn id_from_versioned(rest: &str) -> Option<KernelId> {
    let parts: Vec<&str> = rest.split('-').filter(|part| !part.is_empty()).collect();
    let first = *parts.first()?;
    // The first part is the numeric version, `6.8.0` or `7.0.0`, with the
    // distribution suffix some kernels carry (`6.12.118+deb13`). A
    // metapackage starts with a word and is not a kernel.
    let mut chars = first.chars();
    let starts_with_digit = chars.next().is_some_and(|c| c.is_ascii_digit());
    if !starts_with_digit
        || !first.contains('.')
        || !first
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '~'))
    {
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
    Some(KernelId {
        kind: KernelKind::Apt,
        version,
        flavor,
    })
}

/// The identity of a Debian kernel package, when the name is one.
fn apt_kernel_id(name: &str) -> Option<KernelId> {
    let base = name.split(':').next().unwrap_or(name);
    for prefix in APT_PREFIXES {
        let Some(rest) = base.strip_prefix(prefix) else {
            continue;
        };
        return id_from_versioned(rest);
    }
    None
}

/// True when the name is a versioned Debian kernel package: an image, its
/// headers, or its modules. The metapackages are not.
pub fn is_kernel_package(name: &str) -> bool {
    apt_kernel_id(name).is_some()
}

/// True when an Arch package is a kernel image or its headers.
pub fn is_pacman_kernel(name: &str) -> bool {
    pacman_kernel_family(name).is_some()
}

/// True when an Alpine package is a kernel image.
pub fn is_apk_kernel(name: &str) -> bool {
    apk_kernel_family(name).is_some()
}

/// RPM packages that start with `kernel-` but are not a kernel image or one
/// of its parts.
///
/// The list is a list of exceptions, not of kernels: every other `kernel-*`
/// name is a kernel of its family, including the kernels a derivative adds
/// (`kernel-cachyos`, `kernel-lqx`, `kernel-xanmod`).
const RPM_NOT_KERNEL: &[&str] = &[
    "kernel-firmware",
    "kernel-headers",
    "kernel-doc",
    "kernel-docs",
    "kernel-obs-build",
    "kernel-rpm-macros",
    "kernel-srpm-macros",
    "kernel-abi-stablelists",
    // Userspace tools built beside the kernel, not the kernel itself.
    "kernel-tools",
];

/// The trailing parts of an RPM name that describe a piece of a kernel
/// instead of naming a kernel of their own: `kernel-core`,
/// `kernel-default-base`, `kernel-tools-libs-devel`, ...
const RPM_PARTS: &[&str] = &[
    "core",
    "modules",
    "modules-core",
    "modules-extra",
    "modules-internal",
    "devel",
    "devel-matched",
    "headers",
    "tools",
    "tools-libs",
    "tools-libs-devel",
    "libs",
    "source",
    "syms",
    "macros",
    "base",
    "extra",
    "debuginfo",
    "debugsource",
    "image",
];

/// True when an RPM package is a kernel image or one of its parts.
pub fn is_rpm_kernel_package(name: &str) -> bool {
    rpm_kernel_family(name).is_some()
}

/// The family of a Fedora, RHEL or openSUSE kernel package.
///
/// The family is what tells two kernels of the same version apart: the
/// default kernel and the real-time one can be installed side by side. The
/// parts of one family (`kernel-core`, `kernel-modules`, `kernel-devel`)
/// share it, so one kernel is one line in the dialog.
///
/// The family is read from the name: the trailing parts are removed, and what
/// remains is the family. A name that is not a known part stays in the
/// family, which is what keeps a derivative kernel recognized.
fn rpm_kernel_family(name: &str) -> Option<String> {
    if name == "kernel" {
        return Some("kernel".to_string());
    }
    if RPM_NOT_KERNEL
        .iter()
        .any(|excluded| name == *excluded || name.starts_with(&format!("{excluded}-")))
    {
        return None;
    }
    let rest = name.strip_prefix("kernel-")?;
    let mut parts: Vec<&str> = rest.split('-').filter(|part| !part.is_empty()).collect();
    while parts.len() > 1 && RPM_PARTS.contains(&parts.last().copied().unwrap_or("")) {
        parts.pop();
    }
    if parts.is_empty() || (parts.len() == 1 && RPM_PARTS.contains(&parts[0])) {
        return Some("kernel".to_string());
    }
    Some(format!("kernel-{}", parts.join("-")))
}

/// Arch packages that start with `linux-` but are not a kernel image or its
/// headers.
const PACMAN_NOT_KERNEL: &[&str] = &[
    "linux-firmware",
    "linux-api-headers",
    "linux-docs",
    "linux-doc",
    "linux-manpages",
    "linux-tools",
    "linux-utils",
    "linux-source",
];

/// The family of an Arch kernel package.
///
/// `linux-lts-headers` belongs to `linux-lts`; the headers of the default
/// kernel (`linux-headers`) belong to `linux`. Any other `linux-<flavour>`
/// is a kernel family of its own, so a derivative kernel is recognized
/// without a list.
fn pacman_kernel_family(name: &str) -> Option<String> {
    if name == "linux" {
        return Some("linux".to_string());
    }
    if PACMAN_NOT_KERNEL
        .iter()
        .any(|excluded| name == *excluded || name.starts_with(&format!("{excluded}-")))
    {
        return None;
    }
    if name.ends_with("-docs") || name.ends_with("-doc") || name.ends_with("-manpages") {
        return None;
    }
    let base = name.strip_suffix("-headers").unwrap_or(name);
    if base == "linux" {
        return Some("linux".to_string());
    }
    let rest = base.strip_prefix("linux-")?;
    if rest.is_empty() {
        return None;
    }
    Some(base.to_string())
}

/// Alpine packages that start with `linux-` but are not a kernel image.
const APK_NOT_KERNEL: &[&str] = &[
    "linux-firmware",
    "linux-headers",
    "linux-api-headers",
    "linux-tools",
    "linux-docs",
    "linux-doc",
    "linux-manpages",
    "linux-source",
    "linux-utils",
];

/// The family of an Alpine kernel package.
///
/// Alpine names a kernel `linux-lts`, `linux-virt`, `linux-edge` or after the
/// board it runs on; a derivative may add a flavour. The per-kernel build
/// files (`linux-lts-dev`) belong to the family, while the shared headers
/// (`linux-headers`) and the firmware are not a kernel.
fn apk_kernel_family(name: &str) -> Option<String> {
    if APK_NOT_KERNEL
        .iter()
        .any(|excluded| name == *excluded || name.starts_with(&format!("{excluded}-")))
    {
        return None;
    }
    if name.ends_with("-docs") || name.ends_with("-doc") || name.ends_with("-manpages") {
        return None;
    }
    let base = name.strip_suffix("-dev").unwrap_or(name);
    if base == "linux" {
        return Some("linux".to_string());
    }
    let rest = base.strip_prefix("linux-")?;
    if rest.is_empty() {
        return None;
    }
    Some(base.to_string())
}

/// Remove the architecture that `uname` adds to a kernel release.
fn strip_arch(version: &str) -> &str {
    for arch in [
        ".x86_64",
        ".aarch64",
        ".i686",
        ".i386",
        ".ppc64le",
        ".s390x",
        ".noarch",
        ".armv7hl",
        ".riscv64",
        ".loongarch64",
    ] {
        if let Some(stripped) = version.strip_suffix(arch) {
            return stripped;
        }
    }
    version
}

/// The leading numbers of a version, up to the first word.
fn leading_numbers(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map_while(|part| part.parse::<u64>().ok())
        .collect()
}

/// True when two releases describe the same kernel.
///
/// The exact version is compared first. When a distribution adds a word or a
/// build number that the other side does not have (`6.4.0-…-default` against
/// `6.4.0-….1`, or `6.6.58-0-lts` against `6.6.58-r0`), the leading numbers
/// are compared instead. A different build number of the same upstream
/// version (`6.12.5-200` against `6.12.5-300`) is not the same kernel.
fn numeric_prefix_matches(left: &str, right: &str) -> bool {
    let left = leading_numbers(strip_arch(left));
    let right = leading_numbers(strip_arch(right));
    if left.len() < 3 || right.len() < 3 {
        return false;
    }
    let common = left
        .iter()
        .zip(right.iter())
        .take_while(|(a, b)| a == b)
        .count();
    if common < 3 {
        return false;
    }
    match (left.get(common), right.get(common)) {
        (None, None) => true,
        // One side ends after the common numbers: the other side adds a
        // build number or the flavour word. The common prefix must be long
        // enough that this is not a different kernel line.
        (None, Some(_)) | (Some(_), None) => common >= 4,
        // Both sides have another number and it differs: two builds.
        (Some(a), Some(b)) => a == b,
    }
}

impl KernelId {
    /// The release the machine reports, without the architecture.
    fn exact_release(&self, release: &str) -> bool {
        match self.kind {
            KernelKind::Apt => id_from_versioned(release)
                .is_some_and(|id| id.version == self.version && id.flavor == self.flavor),
            KernelKind::Rpm => strip_arch(release).eq_ignore_ascii_case(&self.version),
            KernelKind::Pacman | KernelKind::Apk => {
                normalize_release(release) == normalize_release(&self.version)
            }
        }
    }

    /// True when the release can be this kernel, even when the two strings
    /// are written differently.
    fn matches_release(&self, release: &str) -> bool {
        if self.exact_release(release) {
            return true;
        }
        if self.kind == KernelKind::Apt {
            return false;
        }
        // A machine can have the default kernel and a derivative kernel of
        // the same upstream version. The release names the flavour
        // (`…-default`, `…-lts`, `…-cachyos`); the package name names it too.
        if !release_names_flavour(release, &self.flavor) {
            return false;
        }
        numeric_prefix_matches(&self.version, release)
    }
}

/// True when the release carries the flavour of the kernel.
///
/// The flavour of the default kernel (`kernel`, `linux`) is not written in
/// the release, so it always matches. A flavour is compared as a sequence of
/// words, so `linux-rt-lts` matches `6.12.5-1-rt-lts` and does not match
/// `6.12.5-1-lts`.
fn release_names_flavour(release: &str, flavor: &str) -> bool {
    let Some(suffix) = flavor
        .strip_prefix("kernel-")
        .or_else(|| flavor.strip_prefix("linux-"))
    else {
        return true;
    };
    let wanted: Vec<&str> = suffix.split('-').filter(|part| !part.is_empty()).collect();
    if wanted.is_empty() {
        return true;
    }
    let release = strip_arch(release);
    let words: Vec<&str> = release
        .split(['-', '.', '_'])
        .filter(|part| !part.is_empty())
        .collect();
    words.windows(wanted.len()).any(|window| {
        window
            .iter()
            .zip(&wanted)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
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

/// A release with one spelling: the dots and the dashes are the same
/// separator, so `6.12.5.arch1-1` and `6.12.5-arch1-1` are one release.
fn normalize_release(release: &str) -> String {
    release
        .to_ascii_lowercase()
        .replace(['-', '_'], ".")
        .trim_end_matches('.')
        .to_string()
}

/// The identity of a package, when it is a kernel of its backend.
fn package_kernel_id(package: &Package) -> Option<KernelId> {
    match KernelKind::of(package.backend)? {
        KernelKind::Apt => apt_kernel_id(&package.name),
        KernelKind::Rpm => {
            let family = rpm_kernel_family(&package.name)?;
            if package.version.is_empty() {
                return None;
            }
            Some(KernelId {
                kind: KernelKind::Rpm,
                version: strip_arch(&package.version).to_string(),
                flavor: family,
            })
        }
        KernelKind::Pacman => {
            let family = pacman_kernel_family(&package.name)?;
            if package.version.is_empty() {
                return None;
            }
            Some(KernelId {
                kind: KernelKind::Pacman,
                version: package.version.clone(),
                flavor: family,
            })
        }
        KernelKind::Apk => {
            let family = apk_kernel_family(&package.name)?;
            if package.version.is_empty() {
                return None;
            }
            Some(KernelId {
                kind: KernelKind::Apk,
                version: package.version.clone(),
                flavor: family,
            })
        }
    }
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

/// The kernel package that the machine booted, when the list has it.
///
/// The exact match is tried first. A distribution that writes the release
/// differently from the package version is matched by its numbers; when more
/// than one kernel matches, nothing is guessed: `None` makes every kernel
/// stay protected.
fn running_kernel(packages: &[Package]) -> Option<KernelId> {
    let release = running_release();
    if release.is_empty() {
        return None;
    }
    let ids: Vec<KernelId> = packages.iter().filter_map(package_kernel_id).collect();
    if ids.is_empty() {
        return None;
    }
    // Debian writes the whole identity in the release itself.
    if ids.iter().any(|id| id.kind == KernelKind::Apt) {
        if let Some(id) = id_from_versioned(&release) {
            return Some(id);
        }
    }

    let mut exact: Vec<KernelId> = ids
        .iter()
        .filter(|id| id.exact_release(&release))
        .cloned()
        .collect();
    exact.sort_by(|a, b| a.flavor.cmp(&b.flavor));
    exact.dedup();
    if exact.len() == 1 {
        return exact.pop();
    }

    let mut fuzzy: Vec<KernelId> = ids
        .iter()
        .filter(|id| id.matches_release(&release))
        .cloned()
        .collect();
    // A boot kernel is preferred over a package that belongs to it but does
    // not start the machine, such as openSUSE's `kernel-devel`.
    let mut boot: Vec<KernelId> = fuzzy
        .iter()
        .filter(|id| id.flavor != "kernel")
        .cloned()
        .collect();
    boot.sort_by(|a, b| a.flavor.cmp(&b.flavor));
    boot.dedup();
    if boot.len() == 1 {
        return boot.pop();
    }
    fuzzy.sort_by(|a, b| a.flavor.cmp(&b.flavor));
    fuzzy.dedup();
    if fuzzy.len() == 1 {
        return fuzzy.pop();
    }
    // A live image can boot a kernel that no installed package owns. The
    // release still tells us which kernel is running; protecting every
    // installed kernel in that case would make the dialog useless.
    let kind = ids.first().map(|id| id.kind).unwrap_or(KernelKind::Apk);
    kernel_id_from_release(kind, &release)
}

/// The identity written in a kernel release, for the kind of packages on
/// this machine. Used when the booted kernel is not owned by a package.
fn kernel_id_from_release(kind: KernelKind, release: &str) -> Option<KernelId> {
    let parsed = id_from_versioned(release)?;
    Some(KernelId {
        kind,
        version: parsed.version,
        flavor: parsed.flavor,
    })
}

/// The kernels that the machine cannot lose: the one it is running.
///
/// Every other installed kernel is offered in the kernel dialog with a
/// warning. The dialog keeps the newest of every flavour checked by default,
/// so a fallback kernel is not lost by accident, but the user may remove it:
/// only the running kernel is essential.
fn needed(running: &KernelId) -> HashSet<KernelId> {
    let mut needed: HashSet<KernelId> = HashSet::new();
    needed.insert(running.clone());
    needed
}

/// What the program has learned about the kernels of the machine.
///
/// The names are kept without their architecture, so that `linux-image-…`
/// and `linux-image-…:amd64` are the same package. RPM kernels of different
/// versions share a name, so their version is part of the key.
struct Known {
    /// The kernel packages that must not be removed.
    kept: HashSet<(String, String)>,
    /// The kernel packages that are old and may be removed.
    old: HashSet<(String, String)>,
}

/// The kernels of every backend that has been read.
///
/// A machine has one package manager per kind; keeping the answers apart
/// means that reading the RPM list cannot change what the APT list says.
fn known_map() -> &'static Mutex<HashMap<&'static str, Known>> {
    static KNOWN: OnceLock<Mutex<HashMap<&'static str, Known>>> = OnceLock::new();
    KNOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The key under which a package is remembered.
fn known_key(package: &Package) -> (String, String) {
    let base = package
        .name
        .split(':')
        .next()
        .unwrap_or(&package.name)
        .to_string();
    let version = match KernelKind::of(package.backend) {
        // The Debian name already carries the kernel version.
        Some(KernelKind::Apt) => String::new(),
        _ => package.version.clone(),
    };
    (base, version)
}

/// Give every kernel package of a fresh list its protection, and remember
/// which kernels the machine needs.
///
/// The protection of the old kernels is cleared: they were reported as
/// protected by the safe-by-default rule that knows no better, and this is
/// the place that knows the whole list and the running kernel. Every other
/// package keeps the protection it had.
pub fn protect(packages: &mut [Package]) {
    if !packages
        .iter()
        .any(|package| package_kernel_id(package).is_some())
    {
        return;
    }
    let Some(running) = running_kernel(packages) else {
        // The list has kernels, but none of them is the one the machine
        // booted. Keeping every kernel is the only safe answer.
        for package in packages.iter_mut() {
            if package_kernel_id(package).is_some() {
                package.protection = Some(Protection::Critical);
                package.protected_reason = Some(
                    "the running kernel could not be matched to an installed package".to_string(),
                );
            }
        }
        return;
    };
    let needed = needed(&running);

    let mut kept: HashSet<(String, String)> = HashSet::new();
    let mut old: HashSet<(String, String)> = HashSet::new();
    for package in packages.iter_mut() {
        let Some(id) = package_kernel_id(package) else {
            continue;
        };
        if id.kind != running.kind {
            continue;
        }
        let key = known_key(package);
        if needed.contains(&id) {
            package.protection = Some(Protection::Critical);
            package.protected_reason = Some("the kernel that is running now".to_string());
            kept.insert(key);
        } else {
            // Not running: removable after a warning. The kernel dialog
            // keeps the newest of each flavour checked by default.
            package.protection = Some(Protection::Other);
            package.protected_reason = Some("an installed kernel that is not running".to_string());
            old.insert(key);
        }
    }
    known_map()
        .lock()
        .unwrap()
        .insert(running.kind.id(), Known { kept, old });
}

/// Whether a kernel package is one the machine needs, or one that is old.
///
/// `None` means that the program has not seen the list of the kernels: the
/// rules then keep the name, because a name that is not known is not a name
/// that can be given away.
pub fn known_kernel(backend: &str, name: &str, version: &str) -> Option<bool> {
    let kind = KernelKind::of(backend)?;
    let base = name.split(':').next().unwrap_or(name).to_string();
    let version = if kind == KernelKind::Apt {
        String::new()
    } else {
        version.to_string()
    };
    let guard = known_map().lock().unwrap();
    let known = guard.get(kind.id())?;
    if known.kept.contains(&(base.clone(), version.clone())) {
        return Some(true);
    }
    if known.old.contains(&(base, version)) {
        return Some(false);
    }
    None
}

/// One old kernel, with every package that belongs to it.
///
/// The image, its headers and its modules are one thing to the person who
/// chooses what to keep: a kernel is removed as a whole, or it stays as a
/// whole. The packages are kept together so that the interface can show one
/// line for each kernel and still name every package that will go.
#[derive(Clone, Debug)]
pub struct KernelGroup {
    /// The version the packages share, such as `6.14.0-37`.
    pub version: String,
    /// What the kernel is made for, such as `generic`.
    pub flavor: String,
    /// The packages of this kernel: the image, the headers and the modules.
    pub packages: Vec<Package>,
    /// The disk space of the packages, in KiB.
    pub size_kb: u64,
}

impl KernelGroup {
    /// The name of the kernel as a person reads it: `6.14.0-37-generic`.
    ///
    /// An RPM version already names the whole kernel (`6.12.5-200.fc41`).
    /// A second family of the same version, such as the real-time kernel, is
    /// named beside it so that two lines are not identical.
    pub fn release(&self) -> String {
        match self.flavor.as_str() {
            // The default kernel needs no second name; its version is the
            // whole name.
            "kernel" | "kernel-default" | "linux" => self.version.clone(),
            // A named family already carries its own flavour in the package
            // name: `linux-lts`, `linux-cachyos`, `kernel-rt`.
            flavor if flavor.starts_with("kernel-") || flavor.starts_with("linux-") => {
                format!("{} ({})", self.version, flavor)
            }
            // Debian and Ubuntu write the flavour at the end of the version.
            flavor => format!("{}-{}", self.version, flavor),
        }
    }
}

/// The old kernels of the machine, one group for each version and flavour.
///
/// The newest kernel of every flavour and the running kernel are never in the
/// list. The groups are sorted newest first, so that a count of kernels to
/// keep always keeps the newest ones.
///
/// A package the program knows nothing about is never old.
pub fn old_kernel_groups(packages: &[Package]) -> Vec<KernelGroup> {
    let Some(running) = running_kernel(packages) else {
        return Vec::new();
    };
    groups_for(packages, &running)
}

/// The old kernels for a known running kernel.
///
/// The running kernel is a parameter so that the tests can describe a machine
/// without reading the kernel of the machine that runs them.
fn groups_for(packages: &[Package], running: &KernelId) -> Vec<KernelGroup> {
    let needed = needed(running);
    let mut groups: Vec<KernelGroup> = Vec::new();
    for package in packages {
        let Some(id) = package_kernel_id(package) else {
            continue;
        };
        if id.kind != running.kind {
            continue;
        }
        if package.is_protected() {
            continue;
        }
        if needed.contains(&id) {
            continue;
        }
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group.version == id.version && group.flavor == id.flavor)
        {
            group.size_kb += package.size_kb;
            group.packages.push(package.clone());
        } else {
            groups.push(KernelGroup {
                version: id.version,
                flavor: id.flavor,
                packages: vec![package.clone()],
                size_kb: package.size_kb,
            });
        }
    }
    groups.sort_by(|left, right| {
        compare_versions(&right.version, &left.version).then_with(|| left.flavor.cmp(&right.flavor))
    });
    for group in &mut groups {
        group
            .packages
            .sort_by(|left, right| left.name.cmp(&right.name));
    }
    groups
}

/// The packages of the groups that are not among the newest `keep`.
///
/// The groups must be sorted newest first, as [`old_kernel_groups`] returns
/// them. `keep` larger than the list keeps everything.
pub fn kept_newest(groups: &[KernelGroup], keep: usize) -> Vec<Package> {
    groups
        .iter()
        .skip(keep)
        .flat_map(|group| group.packages.iter().cloned())
        .collect()
}

/// Which groups to keep when the newest `keep` of each flavour stay.
///
/// The groups must be sorted newest first, as [`old_kernel_groups`] returns
/// them. The answer has one flag for every group: true means that the group
/// is kept. A `keep` larger than the list keeps everything.
pub fn kept_per_flavour(groups: &[KernelGroup], keep: usize) -> Vec<bool> {
    groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            groups[..index]
                .iter()
                .filter(|seen| seen.flavor == group.flavor)
                .count()
                < keep
        })
        .collect()
}

/// The old kernels of the machine, ready to be removed.
///
/// Every package of an old version comes back: the image, its headers and
/// its modules, so that the disk space of the whole kernel is won back and
/// no piece of it stays behind.
pub fn old_packages(packages: &[Package]) -> Vec<Package> {
    old_kernel_groups(packages)
        .into_iter()
        .flat_map(|group| group.packages)
        .collect()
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

    fn rpm(name: &str, version: &str) -> Package {
        let mut package = Package::new("dnf", name);
        package.version = version.to_string();
        package
    }

    #[test]
    fn the_version_and_the_flavour_are_read_from_the_name() {
        let id = apt_kernel_id("linux-image-7.0.0-38-generic").unwrap();
        assert_eq!(id.version, "7.0.0-38");
        assert_eq!(id.flavor, "generic");

        let id = apt_kernel_id("linux-modules-extra-6.14.0-37-generic").unwrap();
        assert_eq!(id.version, "6.14.0-37");
        assert_eq!(id.flavor, "generic");

        // Derivatives of Debian and Ubuntu follow the same rule: Liquorix
        // and XanMod are recognized without a list of their own.
        let id = apt_kernel_id("linux-image-6.12.9-1-liquorix-amd64").unwrap();
        assert_eq!(id.version, "6.12.9-1");
        assert_eq!(id.flavor, "liquorix-amd64");
        let id = apt_kernel_id("linux-image-6.12.9-x64v3-xanmod1").unwrap();
        assert_eq!(id.version, "6.12.9");
        assert_eq!(id.flavor, "x64v3-xanmod1");

        // the metapackages are not kernels with a version
        assert_eq!(apt_kernel_id("linux-image-generic-hwe-24.04"), None);
        assert_eq!(apt_kernel_id("linux-headers-generic"), None);
        // a package that only starts with the name of a kernel
        assert_eq!(apt_kernel_id("linux-image-tools"), None);
    }

    #[test]
    fn only_the_running_kernel_is_kept() {
        let running = id_from_versioned("7.0.0-31-generic").unwrap();
        let needed = needed(&running);
        assert!(needed.contains(&apt_kernel_id("linux-image-7.0.0-31-generic").unwrap()));
        // The newest kernel is offered too: the dialog keeps it checked by
        // default, but only the running kernel is essential.
        assert!(!needed.contains(&apt_kernel_id("linux-image-7.0.0-38-generic").unwrap()));
        assert!(!needed.contains(&apt_kernel_id("linux-image-7.0.0-28-generic").unwrap()));
        assert!(!needed.contains(&apt_kernel_id("linux-image-6.14.0-37-generic").unwrap()));
    }

    #[test]
    fn an_older_version_compares_lower() {
        assert!(compare_versions("6.14.0-37", "7.0.0-28").is_lt());
        assert!(compare_versions("7.0.0-38", "7.0.0-31").is_gt());
        assert!(compare_versions("6.8.0-45", "6.8.0-45").is_eq());
    }

    fn sized(name: &str, size_kb: u64) -> Package {
        let mut package = package(name);
        package.size_kb = size_kb;
        package
    }

    #[test]
    fn a_live_image_kernel_still_leaves_other_kernels_offered() {
        // The booted release need not belong to an installed package.
        let running = kernel_id_from_release(KernelKind::Apk, "6.18.60-0-lts").unwrap();
        assert_eq!(running.version, "6.18.60-0");
        assert_eq!(running.flavor, "lts");

        let mut installed = Package::new("apk", "linux-virt");
        installed.version = "6.18.65-r0".to_string();
        let groups = groups_for(&[installed], &running);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].flavor, "linux-virt");
    }

    #[test]
    fn a_custom_alpine_kernel_flavour_is_offered() {
        // Derivatives and local kernels are recognized without a name list.
        assert!(is_apk_kernel("linux-lts"));
        assert!(is_apk_kernel("linux-oldtest"));
        assert!(!is_apk_kernel("linux-headers"));

        let mut running = Package::new("apk", "linux-lts");
        running.version = "6.18.60-r0".to_string();
        let mut older = Package::new("apk", "linux-oldtest");
        older.version = "6.1.0-r0".to_string();
        let id = KernelId {
            kind: KernelKind::Apk,
            version: "6.18.60-r0".to_string(),
            flavor: "linux-lts".to_string(),
        };
        let groups = groups_for(&[running, older], &id);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].flavor, "linux-oldtest");
        assert_eq!(groups[0].version, "6.1.0-r0");
    }

    #[test]
    fn every_package_of_a_kernel_is_one_group() {
        let packages = vec![
            sized("linux-image-6.14.0-37-generic", 100),
            sized("linux-headers-6.14.0-37-generic", 10),
            sized("linux-image-7.0.0-28-generic", 200),
            sized("linux-headers-7.0.0-28-generic", 20),
            sized("linux-image-7.0.0-31-generic", 300),
            sized("linux-image-7.0.0-38-generic", 400),
            sized("linux-image-generic-hwe-24.04", 1),
        ];
        let running = id_from_versioned("7.0.0-31-generic").unwrap();
        let groups = groups_for(&packages, &running);

        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].release(), "7.0.0-38-generic");
        assert_eq!(groups[0].size_kb, 400);
        assert_eq!(groups[1].release(), "7.0.0-28-generic");
        assert_eq!(groups[1].size_kb, 220);
        assert_eq!(groups[1].packages.len(), 2);
        assert_eq!(groups[2].release(), "6.14.0-37-generic");
        assert_eq!(groups[2].size_kb, 110);
        assert_eq!(groups[2].packages.len(), 2);
    }

    #[test]
    fn the_newest_of_every_flavour_is_kept() {
        let packages = vec![
            sized("linux-image-6.14.0-37-generic", 100),
            sized("linux-image-7.0.0-28-generic", 200),
            sized("linux-image-7.0.0-31-generic", 300),
            sized("linux-image-7.0.0-38-generic", 400),
            sized("linux-image-7.0.0-28-azure", 500),
            sized("linux-image-7.0.0-31-azure", 600),
            sized("linux-image-7.0.0-38-azure", 700),
        ];
        let running = id_from_versioned("7.0.0-38-generic").unwrap();
        let groups = groups_for(&packages, &running);
        // newest first: 38 azure, 31 azure, 31 generic, 28 azure, 28 generic,
        // 37 generic. The running generic kernel is not in the list.
        let kept = kept_per_flavour(&groups, 1);
        let kept_releases: Vec<String> = groups
            .iter()
            .zip(kept.iter())
            .filter(|(_, keep)| **keep)
            .map(|(group, _)| group.release())
            .collect();
        assert_eq!(
            kept_releases,
            vec!["7.0.0-38-azure".to_string(), "7.0.0-31-generic".to_string()],
            "the newest offered kernel of each flavour must stay checked"
        );
        assert!(kept_per_flavour(&groups, 0).iter().all(|keep| !keep));
        assert!(kept_per_flavour(&groups, 9).iter().all(|keep| *keep));
    }

    #[test]
    fn keeping_the_newest_kernels_leaves_the_older_ones() {
        let packages = vec![
            sized("linux-image-6.14.0-37-generic", 100),
            sized("linux-headers-6.14.0-37-generic", 10),
            sized("linux-image-7.0.0-28-generic", 200),
            sized("linux-headers-7.0.0-28-generic", 20),
            sized("linux-image-7.0.0-31-generic", 300),
            sized("linux-image-7.0.0-38-generic", 400),
        ];
        let running = id_from_versioned("7.0.0-31-generic").unwrap();
        let groups = groups_for(&packages, &running);

        let kept = kept_newest(&groups, 1);
        assert_eq!(kept.len(), 4);
        assert!(kept.iter().all(|package| {
            package.name.contains("7.0.0-28") || package.name.contains("6.14.0-37")
        }));

        let all = kept_newest(&groups, 0);
        assert_eq!(all.len(), 5);
        assert!(kept_newest(&groups, 9).is_empty());
    }

    #[test]
    fn fedora_offers_every_kernel_that_is_not_running() {
        let packages = vec![
            rpm("kernel-core", "6.12.5-200.fc41"),
            rpm("kernel-modules", "6.12.5-200.fc41"),
            rpm("kernel-core", "6.12.5-300.fc41"),
            rpm("kernel-modules", "6.12.5-300.fc41"),
            rpm("kernel-core", "6.11.4-100.fc41"),
            rpm("kernel-modules", "6.11.4-100.fc41"),
            rpm("kernel-devel", "6.12.5-200.fc41"),
        ];
        let running = KernelId {
            kind: KernelKind::Rpm,
            version: "6.12.5-200.fc41".to_string(),
            flavor: "kernel".to_string(),
        };
        let needed = needed(&running);
        assert!(needed.contains(&KernelId {
            kind: KernelKind::Rpm,
            version: "6.12.5-200.fc41".to_string(),
            flavor: "kernel".to_string(),
        }));
        assert!(!needed.contains(&KernelId {
            kind: KernelKind::Rpm,
            version: "6.12.5-300.fc41".to_string(),
            flavor: "kernel".to_string(),
        }));
        assert!(!needed.contains(&KernelId {
            kind: KernelKind::Rpm,
            version: "6.11.4-100.fc41".to_string(),
            flavor: "kernel".to_string(),
        }));
        let groups = groups_for(&packages, &running);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].release(), "6.12.5-300.fc41");
        assert_eq!(groups[0].packages.len(), 2);
        assert_eq!(groups[1].release(), "6.11.4-100.fc41");
        assert_eq!(groups[1].packages.len(), 2);
    }

    #[test]
    fn the_families_of_rpm_kernels_are_told_apart() {
        assert_eq!(rpm_kernel_family("kernel").as_deref(), Some("kernel"));
        assert_eq!(rpm_kernel_family("kernel-core").as_deref(), Some("kernel"));
        assert_eq!(
            rpm_kernel_family("kernel-modules-extra").as_deref(),
            Some("kernel")
        );
        assert_eq!(rpm_kernel_family("kernel-devel").as_deref(), Some("kernel"));
        assert_eq!(
            rpm_kernel_family("kernel-default").as_deref(),
            Some("kernel-default")
        );
        assert_eq!(
            rpm_kernel_family("kernel-default-base").as_deref(),
            Some("kernel-default")
        );
        assert_eq!(rpm_kernel_family("kernel-rt").as_deref(), Some("kernel-rt"));
        assert_eq!(
            rpm_kernel_family("kernel-rt-core").as_deref(),
            Some("kernel-rt")
        );
        assert_eq!(
            rpm_kernel_family("kernel-rt-debug-core").as_deref(),
            Some("kernel-rt-debug")
        );
        assert_eq!(
            rpm_kernel_family("kernel-debug").as_deref(),
            Some("kernel-debug")
        );
        // not a kernel image
        assert_eq!(rpm_kernel_family("kernel-firmware"), None);
        assert_eq!(rpm_kernel_family("kernel-headers"), None);
        assert_eq!(rpm_kernel_family("kernel-obs-build"), None);
    }

    #[test]
    fn a_derivative_kernel_is_recognized_without_a_list() {
        // Names a derivative adds: none of them is written in the code.
        assert_eq!(
            rpm_kernel_family("kernel-cachyos").as_deref(),
            Some("kernel-cachyos")
        );
        assert_eq!(
            rpm_kernel_family("kernel-cachyos-core").as_deref(),
            Some("kernel-cachyos")
        );
        assert_eq!(
            rpm_kernel_family("kernel-lqx").as_deref(),
            Some("kernel-lqx")
        );
        assert_eq!(
            rpm_kernel_family("kernel-xanmod-rt").as_deref(),
            Some("kernel-xanmod-rt")
        );
        assert_eq!(
            rpm_kernel_family("kernel-xanmod-rt-core").as_deref(),
            Some("kernel-xanmod-rt")
        );
        assert_eq!(
            pacman_kernel_family("linux-cachyos-headers").as_deref(),
            Some("linux-cachyos")
        );
        assert_eq!(
            pacman_kernel_family("linux-xanmod").as_deref(),
            Some("linux-xanmod")
        );
        assert_eq!(
            apk_kernel_family("linux-rpi5").as_deref(),
            Some("linux-rpi5")
        );
        assert_eq!(
            apk_kernel_family("linux-lts-dev").as_deref(),
            Some("linux-lts")
        );
        // the packages that only look like a kernel stay out
        assert_eq!(pacman_kernel_family("linux-firmware"), None);
        assert_eq!(pacman_kernel_family("linux-api-headers"), None);
        assert_eq!(apk_kernel_family("linux-firmware"), None);
        assert_eq!(apk_kernel_family("linux-headers"), None);
    }

    #[test]
    fn the_debian_release_with_a_distribution_suffix_is_read() {
        // Debian adds `+deb13` to the version of a point release. It is not
        // a number, and the kernel must still be recognized.
        let id = apt_kernel_id("linux-image-6.12.118+deb13-amd64").unwrap();
        assert_eq!(id.version, "6.12.118+deb13");
        assert_eq!(id.flavor, "amd64");
        let running = id_from_versioned("6.12.118+deb13-amd64").unwrap();
        assert_eq!(id, running);
    }

    #[test]
    fn the_release_is_matched_across_the_spellings_of_the_distributions() {
        let opensuse = KernelId {
            kind: KernelKind::Rpm,
            version: "6.4.0-150600.23.25.1".to_string(),
            flavor: "kernel-default".to_string(),
        };
        assert!(opensuse.matches_release("6.4.0-150600.23.25-default"));
        assert!(!opensuse.matches_release("6.4.0-150600.23.24-default"));

        let fedora = KernelId {
            kind: KernelKind::Rpm,
            version: "6.12.5-200.fc41".to_string(),
            flavor: "kernel".to_string(),
        };
        assert!(fedora.matches_release("6.12.5-200.fc41.x86_64"));
        assert!(!fedora.matches_release("6.12.5-300.fc41.x86_64"));

        let alpine = KernelId {
            kind: KernelKind::Apk,
            version: "6.6.58-r0".to_string(),
            flavor: "linux-lts".to_string(),
        };
        assert!(alpine.matches_release("6.6.58-0-lts"));

        let arch = KernelId {
            kind: KernelKind::Pacman,
            version: "6.12.5.arch1-1".to_string(),
            flavor: "linux".to_string(),
        };
        assert!(arch.matches_release("6.12.5-arch1-1"));

        // A derivative flavour is matched by the word in the release, and a
        // different flavour of the same version is not.
        let cachyos = KernelId {
            kind: KernelKind::Pacman,
            version: "6.12.5-1".to_string(),
            flavor: "linux-cachyos".to_string(),
        };
        assert!(cachyos.matches_release("6.12.5-1-cachyos"));
        assert!(!cachyos.matches_release("6.12.5-1-lts"));

        let rt_lts = KernelId {
            kind: KernelKind::Pacman,
            version: "6.12.5-1".to_string(),
            flavor: "linux-rt-lts".to_string(),
        };
        assert!(rt_lts.matches_release("6.12.5-1-rt-lts"));
        assert!(!rt_lts.matches_release("6.12.5-1-lts"));
    }

    #[test]
    fn the_old_kernels_of_every_backend_are_named() {
        let packages = vec![
            rpm("kernel-core", "6.12.5-200.fc41"),
            rpm("kernel-core", "6.12.5-300.fc41"),
            rpm("kernel-core", "6.11.4-100.fc41"),
        ];
        let running = KernelId {
            kind: KernelKind::Rpm,
            version: "6.12.5-200.fc41".to_string(),
            flavor: "kernel".to_string(),
        };
        let groups = groups_for(&packages, &running);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].release(), "6.12.5-300.fc41");
        assert_eq!(groups[1].release(), "6.11.4-100.fc41");
    }
}

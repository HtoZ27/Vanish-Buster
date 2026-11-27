//! Shared access to the rpm database, used by the dnf, yum and zypper backends.
//!
//! The inventory is read once with `rpm -qa`. The package manager is only
//! asked which packages the user asked for; the list of installed packages
//! itself never depends on a network repository.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use crate::pkg::Package;
use crate::proc::{capture, capture_timeout_env, which};
use crate::safety;

/// The RPM frontend that owns this distribution.
///
/// `/etc/os-release` decides, not the presence of a binary: Fedora ships a
/// `yum` command that is only another name for dnf, and openSUSE can have
/// dnf installed next to zypper. Reading the distributor avoids listing every
/// RPM package twice.
pub fn native_frontend() -> Option<&'static str> {
    static FRONTEND: OnceLock<Option<&'static str>> = OnceLock::new();
    *FRONTEND.get_or_init(detect_frontend)
}

fn detect_frontend() -> Option<&'static str> {
    let os_release = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    let family = os_family(&os_release);

    let has_dnf = which("dnf").is_some();
    let has_zypper = which("zypper").is_some();
    // `yum` is only a separate package manager when it is not the same file
    // as `dnf`. On Fedora and RHEL 8+ it is a symlink to dnf5.
    let has_yum = which("yum").is_some() && !same_binary("yum", "dnf");

    match family {
        OsFamily::Suse => {
            if has_zypper {
                Some("zypper")
            } else if has_dnf {
                Some("dnf")
            } else if has_yum {
                Some("yum")
            } else {
                None
            }
        }
        OsFamily::Rhel => {
            if has_dnf {
                Some("dnf")
            } else if has_yum {
                Some("yum")
            } else if has_zypper {
                Some("zypper")
            } else {
                None
            }
        }
        OsFamily::Unknown => {
            if has_dnf {
                Some("dnf")
            } else if has_zypper {
                Some("zypper")
            } else if has_yum {
                Some("yum")
            } else {
                None
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OsFamily {
    Rhel,
    Suse,
    Unknown,
}

/// Read the distribution family from the text of `os-release`.
///
/// Kept separate from the filesystem so that the rules can be tested without
/// a Fedora or an openSUSE machine.
fn os_family(text: &str) -> OsFamily {
    let mut id = String::new();
    let mut id_like = String::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_ascii_lowercase();
        match key.trim() {
            "ID" => id = value,
            "ID_LIKE" => id_like = value,
            _ => {}
        }
    }

    let words: Vec<&str> = id_like
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .collect();

    let is_suse = id.starts_with("opensuse")
        || matches!(id.as_str(), "sles" | "sled" | "suse")
        || words
            .iter()
            .any(|word| *word == "suse" || *word == "opensuse" || word.starts_with("suse"));
    if is_suse {
        return OsFamily::Suse;
    }

    let is_rhel = matches!(
        id.as_str(),
        "fedora"
            | "rhel"
            | "centos"
            | "rocky"
            | "almalinux"
            | "ol"
            | "oracle"
            | "amzn"
            | "cloudlinux"
            | "scientific"
            | "virtuozzo"
    ) || words
        .iter()
        .any(|word| matches!(*word, "rhel" | "fedora" | "centos" | "rocky" | "almalinux"));
    if is_rhel {
        return OsFamily::Rhel;
    }

    OsFamily::Unknown
}

/// True when two command names resolve to the same executable.
fn same_binary(left: &str, right: &str) -> bool {
    let (Some(left), Some(right)) = (which(left), which(right)) else {
        return false;
    };
    match (std::fs::canonicalize(&left), std::fs::canonicalize(&right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

/// Read the whole rpm database in a single offline query.
///
/// `rpm -qa` touches no network and is much faster than asking dnf. The
/// summary is the last field, so a tab or a newline inside it cannot move the
/// other fields: a line is a new record only when all of its leading fields
/// have the shape of a package, a version, an architecture and a size.
pub fn query_rpm_packages(backend: &'static str) -> Result<Vec<Package>, String> {
    let fmt = "%{NAME}\t%{EVR}\t%{ARCH}\t%{SIZE}\t%{VENDOR}\t%{SUMMARY}\n";
    let out = capture("rpm", &["-qa", "--qf", fmt])?;
    let manual = user_installed(backend);

    let mut packages = parse_rpm_inventory(&out, backend);
    if !manual.is_empty() {
        for pkg in &mut packages {
            pkg.auto = !manual.contains(&pkg.name);
        }
    }
    assign_identities(&mut packages, backend);
    for pkg in &mut packages {
        if let Some((protection, reason)) = safety::protection_of(backend, &pkg.name) {
            pkg.protection = Some(protection);
            pkg.protected_reason = Some(reason);
        }
    }
    // The RPM database keeps several versions of the kernel. The running
    // one and the newest of each family stay protected; the older ones are
    // ordinary packages that the user can clean.
    crate::kernels::protect(&mut packages);
    packages.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.arch.cmp(&b.arch))
            .then_with(|| a.version.cmp(&b.version))
    });
    Ok(packages)
}

/// Parse the output of the rpm inventory query.
fn parse_rpm_inventory(out: &str, backend: &'static str) -> Vec<Package> {
    let mut packages: Vec<Package> = Vec::new();
    for line in out.lines() {
        if let Some(fields) = rpm_record(line) {
            let name = fields[0].trim();
            if name.is_empty() || name.starts_with("gpg-pubkey") {
                continue;
            }
            let evr = fields[1].trim();
            let arch = fields[2].trim();
            let size = fields[3].trim().parse::<u64>().unwrap_or(0);
            let vendor = fields[4].trim();
            let mut pkg = Package::new(backend, name);
            pkg.version = strip_epoch_zero(evr);
            pkg.arch = arch.to_string();
            pkg.size_kb = size / 1024;
            pkg.description = fields[5].trim().to_string();
            pkg.origin = if vendor.is_empty() || vendor == "(none)" {
                "rpm".to_string()
            } else {
                vendor.to_string()
            };
            packages.push(pkg);
        } else if let Some(last) = packages.last_mut() {
            // The summary of a package may contain a newline. Such a line has
            // no leading fields and belongs to the description of the record
            // above it.
            let text = line.trim();
            if !text.is_empty() {
                if !last.description.is_empty() {
                    last.description.push(' ');
                }
                last.description.push_str(text);
            }
        }
    }
    packages
}

/// A record line of the inventory, or nothing when the line is a wrapped
/// summary.
fn rpm_record(line: &str) -> Option<Vec<&str>> {
    let fields: Vec<&str> = line.splitn(6, '\t').collect();
    if fields.len() != 6 {
        return None;
    }
    let name = fields[0].trim();
    let evr = fields[1].trim();
    let arch = fields[2].trim();
    if !valid_rpm_name(name) || evr.is_empty() || !valid_arch(arch) {
        return None;
    }
    if fields[3].trim().parse::<u64>().is_err() {
        return None;
    }
    Some(fields)
}

fn valid_rpm_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

fn valid_arch(arch: &str) -> bool {
    !arch.is_empty()
        && arch.len() <= 16
        && arch.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Fedora writes the epoch of almost every package as `0:`. It is noise in
/// the table and is not needed in a NEVRA; a real epoch stays.
fn strip_epoch_zero(evr: &str) -> String {
    evr.strip_prefix("0:").unwrap_or(evr).to_string()
}

/// Give every installed RPM an identifier that names exactly one installed
/// package.
///
/// An ordinary package is removed by its name. When a name appears twice —
/// a multilib pair such as glibc.x86_64 and glibc.i686, or two editions of
/// the kernel — the name alone would select both. The identifier then carries
/// the architecture, and the version when only that tells the rows apart.
fn assign_identities(packages: &mut [Package], backend: &str) {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, package) in packages.iter().enumerate() {
        by_name.entry(package.name.clone()).or_default().push(index);
    }

    for indices in by_name.values() {
        if indices.len() < 2 {
            continue;
        }
        let same_version = indices
            .iter()
            .all(|&index| packages[index].version == packages[indices[0]].version);
        for &index in indices {
            let package = &mut packages[index];
            package.display = format!("{}.{}", package.name, package.arch);
            package.native_id = if backend == "zypper" {
                if same_version {
                    format!("{}.{}", package.name, package.arch)
                } else {
                    // zypper selects by capability: NAME[.ARCH][=EDITION].
                    format!("{}.{}={}", package.name, package.arch, package.version)
                }
            } else if same_version {
                // A multilib pair: dnf and yum accept name.arch.
                format!("{}.{}", package.name, package.arch)
            } else {
                // Two versions of the same architecture: only the NEVRA
                // tells them apart.
                format!("{}-{}.{}", package.name, package.version, package.arch)
            };
        }
    }
}

/// Names of packages installed explicitly by the user.
///
/// dnf knows this distinction, but the query may reach out to the network,
/// so it is bounded by a timeout. `-C` keeps it entirely on the cache. On
/// failure an empty set is returned, which makes every package look manually
/// installed — the safe direction.
pub fn user_installed(backend: &str) -> HashSet<String> {
    let env = [("LC_ALL", "C")];
    let out = match backend {
        "dnf" => capture_timeout_env(
            "dnf",
            &[
                "repoquery",
                "--userinstalled",
                "-C",
                "-q",
                "--qf",
                "%{name}\n",
            ],
            Duration::from_secs(20),
            &env,
        )
        .or_else(|_| {
            // dnf4 wants --installed together with --userinstalled; dnf5
            // rejects the two together, so this is only a fallback.
            capture_timeout_env(
                "dnf",
                &[
                    "repoquery",
                    "--installed",
                    "--userinstalled",
                    "-q",
                    "--qf",
                    "%{name}\n",
                ],
                Duration::from_secs(20),
                &env,
            )
        })
        .unwrap_or_default(),
        "yum" => capture_timeout_env(
            "repoquery",
            &["--installed", "--userinstalled", "-q", "--qf", "%{name}\n"],
            Duration::from_secs(20),
            &env,
        )
        .unwrap_or_default(),
        _ => String::new(),
    };
    out.lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// True when the rpm tool is present.
pub fn rpm_available() -> bool {
    which("rpm").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distribution_decides_which_rpm_frontend_owns_the_packages() {
        assert_eq!(
            os_family("ID=fedora\nID_LIKE=\"rhel fedora\"\n"),
            OsFamily::Rhel
        );
        assert_eq!(
            os_family("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"),
            OsFamily::Suse
        );
        assert_eq!(os_family("ID=sles\n"), OsFamily::Suse);
        assert_eq!(os_family("ID=arch\n"), OsFamily::Unknown);
    }

    #[test]
    fn a_summary_with_a_newline_or_a_tab_cannot_break_the_inventory() {
        let out = concat!(
            "bash\t0:5.2.26-1.fc44\tx86_64\t2048\tFedora Project\tBourne shell\n",
            "second line of the summary\n",
            "cowsay\t0:3.8.4-5.fc44\tnoarch\t4096\tFedora Project\tA talking cow\twith a tab\n",
            "gpg-pubkey-abc\t0:1-1\tnoarch\t0\t(none)\tA public key\n",
        );
        let packages = parse_rpm_inventory(out, "dnf");
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "bash");
        assert_eq!(
            packages[0].description,
            "Bourne shell second line of the summary"
        );
        assert_eq!(packages[0].size_kb, 2);
        assert_eq!(packages[0].version, "5.2.26-1.fc44");
        assert_eq!(packages[1].name, "cowsay");
        assert_eq!(packages[1].description, "A talking cow\twith a tab");
    }

    #[test]
    fn a_multilib_pair_is_removed_by_name_and_architecture() {
        let mut packages = vec![Package::new("dnf", "glibc"), Package::new("dnf", "glibc")];
        packages[0].arch = "x86_64".to_string();
        packages[0].version = "2.43-9.fc44".to_string();
        packages[1].arch = "i686".to_string();
        packages[1].version = "2.43-9.fc44".to_string();

        assign_identities(&mut packages, "dnf");
        assert_eq!(packages[0].display, "glibc.x86_64");
        assert_eq!(packages[1].display, "glibc.i686");
        assert_eq!(packages[0].native_id, "glibc.x86_64");
        assert_eq!(packages[1].native_id, "glibc.i686");
    }

    #[test]
    fn two_versions_of_one_architecture_use_the_full_nevra() {
        let mut packages = vec![Package::new("dnf", "kernel"), Package::new("dnf", "kernel")];
        packages[0].arch = "x86_64".to_string();
        packages[0].version = "6.19.10-300.fc44".to_string();
        packages[1].arch = "x86_64".to_string();
        packages[1].version = "7.2.11-200.fc44".to_string();

        assign_identities(&mut packages, "dnf");
        assert_eq!(packages[0].native_id, "kernel-6.19.10-300.fc44.x86_64");
        assert_eq!(packages[1].native_id, "kernel-7.2.11-200.fc44.x86_64");
    }

    #[test]
    fn zypper_uses_its_capability_syntax_for_versions() {
        let mut packages = vec![
            Package::new("zypper", "kernel-default"),
            Package::new("zypper", "kernel-default"),
        ];
        packages[0].arch = "x86_64".to_string();
        packages[0].version = "6.4.0-1.1".to_string();
        packages[1].arch = "x86_64".to_string();
        packages[1].version = "6.5.0-1.1".to_string();

        assign_identities(&mut packages, "zypper");
        assert_eq!(packages[0].native_id, "kernel-default.x86_64=6.4.0-1.1");
        assert_eq!(packages[1].native_id, "kernel-default.x86_64=6.5.0-1.1");
    }
}

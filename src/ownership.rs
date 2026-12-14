//! Which package manager owns a path.
//!
//! A file that a distribution package installed belongs to that package and
//! is removed by its own backend. The file-based backends ask this module
//! before they report a program: a binary in `/usr/local/bin` that dpkg, rpm,
//! pacman or apk owns is not a program installed by hand.

use std::collections::HashSet;

use crate::proc::{capture_partial, which};

/// The paths, among the ones given, that a package manager of this machine
/// owns.
///
/// Asking once for many paths rather than one question per path: a question
/// is a process, and a hundred of them would take half a minute. Every tool
/// answers for the paths it knows and says nothing for the others, so both a
/// partial answer and a failure status are expected.
pub fn owned_by_packages(paths: &[String]) -> HashSet<String> {
    let mut owned: HashSet<String> = HashSet::new();
    if paths.is_empty() {
        return owned;
    }

    if which("dpkg").is_some() {
        for chunk in paths.chunks(200) {
            let mut args: Vec<&str> = vec!["-S"];
            for path in chunk {
                args.push(path.as_str());
            }
            for line in capture_partial("dpkg", &args).lines() {
                // "package: path"
                if let Some((_, path)) = line.split_once(": ") {
                    owned.insert(path.trim().to_string());
                }
            }
        }
    }

    if which("rpm").is_some() {
        for path in paths {
            let out = capture_partial("rpm", &["-qf", path]);
            if !out.trim().is_empty() && !out.contains("not owned") {
                owned.insert(path.clone());
            }
        }
    }

    if which("pacman").is_some() {
        for chunk in paths.chunks(100) {
            let mut args: Vec<&str> = vec!["-Qo", "--"];
            for path in chunk {
                args.push(path.as_str());
            }
            for line in capture_partial("pacman", &args).lines() {
                // "/path is owned by package version"
                if let Some((path, _)) = line.split_once(" is owned by ") {
                    owned.insert(path.trim().to_string());
                }
            }
        }
    }

    if which("apk").is_some() {
        for chunk in paths.chunks(100) {
            let mut args: Vec<&str> = vec!["info", "--who-owns"];
            for path in chunk {
                args.push(path.as_str());
            }
            for line in capture_partial("apk", &args).lines() {
                if let Some(path) = apk_owner(line) {
                    owned.insert(path);
                }
            }
        }
    }

    owned
}

/// The path in one line of `apk info --who-owns`.
///
/// A real file says "/path is owned by package-version". A symbolic link
/// says "/path symlink target is owned by package-version"; the link itself
/// is the path that was asked about, and the suffix must not become part of
/// the answer.
fn apk_owner(line: &str) -> Option<String> {
    let line = line.trim();
    let (left, _) = line.split_once(" is owned by ")?;
    let path = left.strip_suffix(" symlink target").unwrap_or(left).trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

/// True when the path is owned by a package.
pub fn is_owned(path: &str) -> bool {
    owned_by_packages(&[path.to_string()]).contains(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_for_nothing_costs_nothing() {
        assert!(owned_by_packages(&[]).is_empty());
    }

    #[test]
    fn the_owner_of_an_apk_link_is_the_link_itself() {
        assert_eq!(
            apk_owner("/sbin/apk is owned by apk-tools-3.0.9-r0").as_deref(),
            Some("/sbin/apk")
        );
        assert_eq!(
            apk_owner("/bin/ls symlink target is owned by busybox-1.37.0-r31").as_deref(),
            Some("/bin/ls")
        );
        assert_eq!(
            apk_owner("ERROR: /usr/bin/ls: Could not find owner package"),
            None
        );
        assert_eq!(apk_owner(""), None);
    }

    #[test]
    #[ignore = "host integration: asks the real package managers of this machine"]
    fn a_path_that_does_not_exist_belongs_to_nothing() {
        assert!(owned_by_packages(&["/no/such/path/here".to_string()]).is_empty());
    }

    #[test]
    #[ignore = "host integration: asks the real package managers of this machine"]
    fn a_system_program_is_reported_as_owned_on_its_distribution() {
        // The test runs on Linux; at least one of these exists on the four
        // families, and the module must answer for it. Alpine has no
        // /usr/bin/ls: its tools are links to /bin/busybox.
        let probes = [
            "/usr/bin/sh",
            "/bin/sh",
            "/usr/bin/ls",
            "/bin/ls",
            "/bin/busybox",
            "/sbin/apk",
        ];
        let asked: Vec<String> = probes.iter().map(|p| p.to_string()).collect();
        let owned = owned_by_packages(&asked);
        assert!(
            !owned.is_empty(),
            "none of {probes:?} was recognized by any package manager"
        );
    }
}

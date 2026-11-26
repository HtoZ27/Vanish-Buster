//! Alpine Linux backend (apk).

use std::collections::HashSet;

use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, which, Cmd};
use crate::safety;

use super::{Backend, RemovalPreview};

/// apk backend.
pub struct ApkBackend;

/// One transaction for every chosen package.
///
/// `apk del` removes the packages and the files they own; a modified
/// configuration file stays behind unless `--purge` is asked for. The
/// package manager itself decides whether an unused dependency goes with
/// them.
fn remove_cmds_for(packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut args = vec!["del".to_string()];
    if opts.purge {
        args.push("--purge".to_string());
    }
    for package in packages {
        args.push(package.name.clone());
    }
    vec![Cmd::new("apk", &args, true)]
}

impl Backend for ApkBackend {
    fn id(&self) -> &'static str {
        "apk"
    }

    fn label(&self) -> &'static str {
        "APK (Alpine)"
    }

    fn available(&self) -> bool {
        which("apk").is_some()
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        // `apk info -v` prints "name-version" for every installed package.
        let out = capture("apk", &["info", "-v"])?;
        let world = world_packages();

        let mut packages = Vec::new();
        for line in out.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (name, version) = split_name_version(line);
            if name.is_empty() {
                continue;
            }
            let mut pkg = Package::new("apk", name.clone());
            pkg.version = version;
            pkg.auto = !world.is_empty() && !world.contains(&name);

            if let Some((protection, reason)) = safety::protection_of("apk", &name) {
                pkg.protection = Some(protection);
                pkg.protected_reason = Some(reason);
            }
            packages.push(pkg);
        }
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        remove_cmds_for(std::slice::from_ref(pkg), opts)
    }

    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        Ok(remove_cmds_for(packages, opts))
    }

    /// The chosen packages are certain; what apk will take with them is not
    /// parsed yet, so the preview is marked incomplete instead of guessing.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let commands = remove_cmds_for(packages, opts)
            .iter()
            .map(|command| command.display_full())
            .collect();
        let affected = packages
            .iter()
            .map(|package| package.name.clone())
            .collect();
        Ok(RemovalPreview {
            commands,
            affected,
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: false,
        })
    }

    /// `apk del` exits 0 even when it keeps a package because another
    /// package depends on it, so the result has to be checked.
    fn verify_removal(&self, packages: &[Package]) -> Result<(), String> {
        if which("apk").is_none() {
            return Ok(());
        }
        let kept: Vec<&str> = packages
            .iter()
            .filter(|package| capture("apk", &["info", "-e", &package.name]).is_ok())
            .map(|package| package.name.as_str())
            .collect();
        if kept.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "apk kept {}: other packages depend on them",
                kept.join(", ")
            ))
        }
    }

    /// `apk del --purge` also removes the modified configuration files that
    /// a plain `apk del` leaves in `/etc`.
    fn supports_purge(&self) -> bool {
        true
    }

    /// apk has no "keep unused dependencies" switch; the solver decides.
    fn supports_clean_deps(&self) -> bool {
        false
    }
}

/// Packages listed in `/etc/apk/world` — the explicitly requested ones.
fn world_packages() -> HashSet<String> {
    let content = std::fs::read_to_string("/etc/apk/world").unwrap_or_default();
    content
        .lines()
        .map(|l| l.split_whitespace().next().unwrap_or("").to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// Split `name-version` into its two parts.
///
/// Alpine versions always start with a digit, so the last `-` that is followed
/// by a digit separates the name from the version.
pub fn split_name_version(raw: &str) -> (String, String) {
    let bytes = raw.as_bytes();
    for i in (1..bytes.len()).rev() {
        if bytes[i] == b'-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            return (raw[..i].to_string(), raw[i + 1..].to_string());
        }
    }
    (raw.to_string(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_and_the_version_are_split_at_the_last_dash() {
        assert_eq!(
            split_name_version("musl-1.2.5-r0"),
            ("musl".to_string(), "1.2.5-r0".to_string())
        );
        assert_eq!(
            split_name_version("ca-certificates-bundle-20241121-r1"),
            (
                "ca-certificates-bundle".to_string(),
                "20241121-r1".to_string()
            )
        );
    }

    #[test]
    fn one_command_removes_every_chosen_package() {
        let packages = vec![
            Package::new("apk", "vanishbustertest-a"),
            Package::new("apk", "vanishbustertest-b"),
            Package::new("apk", "vanishbustertest-c"),
        ];
        let commands = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands[0].args,
            vec![
                "del",
                "vanishbustertest-a",
                "vanishbustertest-b",
                "vanishbustertest-c"
            ]
        );
    }

    #[test]
    fn purge_is_one_flag_and_dependencies_stay_with_the_solver() {
        let backend = ApkBackend;
        assert!(backend.supports_purge());
        assert!(!backend.supports_clean_deps());

        let packages = vec![Package::new("apk", "nano")];
        let plain = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(plain[0].args, vec!["del", "nano"]);

        let purged = remove_cmds_for(
            &packages,
            RemoveOpts {
                purge: true,
                ..RemoveOpts::default()
            },
        );
        assert_eq!(purged[0].args, vec!["del", "--purge", "nano"]);
    }
}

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
/// `apk del` removes the packages and the files they own; the package
/// manager itself decides whether an unused dependency goes with them.
fn remove_cmds_for(packages: &[Package], _opts: RemoveOpts) -> Vec<Cmd> {
    let mut args = vec!["del".to_string()];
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
            cleanup: Vec::new(),
            complete: false,
        })
    }

    /// apk has no separate "purge" switch: `apk del` removes the files of the
    /// package and keeps the configuration it did not own.
    fn supports_purge(&self) -> bool {
        false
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
            Package::new("apk", "uninsttest-a"),
            Package::new("apk", "uninsttest-b"),
            Package::new("apk", "uninsttest-c"),
        ];
        let commands = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands[0].args,
            vec!["del", "uninsttest-a", "uninsttest-b", "uninsttest-c"]
        );
    }

    #[test]
    fn apk_does_not_promise_options_it_does_not_have() {
        let backend = ApkBackend;
        assert!(!backend.supports_purge());
        assert!(!backend.supports_clean_deps());
    }
}

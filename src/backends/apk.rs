//! Alpine Linux backend (apk).

use std::collections::HashSet;

use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, which, Cmd};
use crate::safety;

use super::Backend;

/// apk backend.
pub struct ApkBackend;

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
        let mut args = vec!["del".to_string()];
        if opts.purge {
            args.push("--purge".to_string());
        }
        args.push(pkg.name.clone());
        vec![Cmd::new("apk", &args, true)]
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

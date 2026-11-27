//! Alpine Linux backend (apk).

use std::collections::HashSet;

use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, which, Cmd};
use crate::safety;

use super::{Backend, CleanupPlan, RemovalPreview};

/// apk backend.
pub struct ApkBackend;

/// One transaction for every chosen package.
///
/// `apk del` removes the packages and the files they own; a modified
/// configuration file stays behind unless `--purge` is asked for. The
/// solver also removes the dependencies that nothing needs any more; when
/// the user asks to keep them, they are added to the world first, which is
/// the only way apk has to mark a package as wanted.
fn remove_cmd_for(names: &[String], opts: RemoveOpts) -> Cmd {
    let mut args = vec!["del".to_string()];
    if opts.purge {
        args.push("--purge".to_string());
    }
    args.extend(names.iter().cloned());
    Cmd::new("apk", &args, true)
}

/// Mark packages as wanted without changing them.
///
/// `apk add` of a package that is already installed only adds it to
/// `/etc/apk/world`; the files are not touched. That keeps the dependency
/// when the chosen package goes.
fn keep_cmd_for(names: &[String]) -> Cmd {
    let mut args = vec!["add".to_string()];
    args.extend(names.iter().cloned());
    Cmd::new("apk", &args, true)
}

/// Ask apk which packages a removal would take, without changing anything.
///
/// `apk del --simulate` runs the solver and prints one `Purging <name>`
/// line for every package of the transaction. The chosen packages are in
/// the answer too; the caller keeps the difference as the cleanup.
fn simulate_removal(names: &[String]) -> Result<Vec<String>, String> {
    let mut args = vec!["del".to_string(), "--simulate".to_string()];
    args.extend(names.iter().cloned());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = capture("apk", &refs)?;
    Ok(parse_purged(&out))
}

/// The package names in the output of `apk del --simulate`.
fn parse_purged(out: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in out.lines() {
        let Some(position) = line.find("Purging ") else {
            continue;
        };
        let rest = line[position + "Purging ".len()..].trim();
        let name = rest.split_whitespace().next().unwrap_or("");
        if !name.is_empty() && !names.iter().any(|seen| seen == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// The packages a removal takes beyond the chosen ones.
fn cleanup_names(chosen: &[String], purged: &[String]) -> Vec<String> {
    purged
        .iter()
        .filter(|name| !chosen.contains(name))
        .cloned()
        .collect()
}

/// One installed package as `apk query` describes it.
#[derive(Debug, Default)]
struct Installed {
    name: String,
    reverse_depends: Vec<String>,
    install_if: Vec<String>,
}

/// The name in a dependency expression.
///
/// `so:libssl.so.3=3.5.9-r0`, `cmd:foo`, `pkg>=1` and `!pkg` all name a
/// package or a virtual capability; the version and the conflict marker are
/// not part of the name. A file dependency starts with `/` and belongs to no
/// package name.
fn dependency_name(token: &str) -> Option<String> {
    let token = token.trim();
    if token.is_empty() || token.starts_with('!') || token.starts_with('/') {
        return None;
    }
    let end = token.find(['=', '<', '>', '~']).unwrap_or(token.len());
    let name = &token[..end];
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// The explicitly wanted packages in `/etc/apk/world`.
///
/// The file holds one constraint per line; a line may be tagged with
/// `@tag` and may pin a version. Only the package name matters here.
fn wanted_packages() -> HashSet<String> {
    let content = std::fs::read_to_string("/etc/apk/world").unwrap_or_default();
    let mut names = HashSet::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let token = line
            .split_whitespace()
            .find(|word| !word.starts_with('@'))
            .unwrap_or("");
        if let Some(name) = dependency_name(token) {
            names.insert(name);
        }
    }
    names
}

/// Parse the default output of `apk query --fields name,reverse-depends,install-if`.
fn parse_installed(out: &str) -> Vec<Installed> {
    let mut packages: Vec<Installed> = Vec::new();
    let mut current: Option<Installed> = None;
    for line in out.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Name:") {
            if let Some(package) = current.take() {
                packages.push(package);
            }
            current = Some(Installed {
                name: rest.trim().to_string(),
                ..Installed::default()
            });
        } else if let Some(rest) = line.strip_prefix("Reverse-Depends:") {
            if let Some(package) = current.as_mut() {
                package.reverse_depends = rest
                    .split_whitespace()
                    .filter_map(dependency_name)
                    .collect();
            }
        } else if let Some(rest) = line.strip_prefix("Install-If:") {
            if let Some(package) = current.as_mut() {
                package.install_if = rest
                    .split_whitespace()
                    .filter_map(dependency_name)
                    .collect();
            }
        }
    }
    if let Some(package) = current {
        packages.push(package);
    }
    packages
}

/// The installed packages that nothing wants any more.
///
/// `apk query --orphaned` does not mean "unused": it lists the packages that
/// are no longer in any repository. The solver keeps a package while a world
/// constraint or an installed package still needs it, so the unused ones are
/// found by taking the packages no wanted package reaches. A package with an
/// `install-if` rule is left alone: apk installed it because the rule holds,
/// and would install it again.
fn unused_packages(installed: &[Installed], wanted: &HashSet<String>) -> Vec<String> {
    let names: HashSet<&str> = installed
        .iter()
        .map(|package| package.name.as_str())
        .collect();
    let mut kept: HashSet<String> = installed
        .iter()
        .filter(|package| wanted.contains(&package.name) || !package.install_if.is_empty())
        .map(|package| package.name.clone())
        .collect();
    let mut removed: HashSet<String> = HashSet::new();
    loop {
        let mut changed = false;
        for package in installed {
            if kept.contains(&package.name) || removed.contains(&package.name) {
                continue;
            }
            let needed = package.reverse_depends.iter().any(|dependent| {
                dependent != &package.name
                    && names.contains(dependent.as_str())
                    && !removed.contains(dependent)
            });
            if !needed {
                removed.insert(package.name.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // A package that no pass removed is still needed by something.
    for package in installed {
        if !removed.contains(&package.name) && !kept.contains(&package.name) {
            kept.insert(package.name.clone());
        }
    }
    let mut orphans: Vec<String> = removed.into_iter().collect();
    orphans.sort();
    orphans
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
        let world = wanted_packages();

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
        // The running kernel is essential; every other installed kernel is
        // offered in the kernel dialog with a warning.
        crate::kernels::protect(&mut packages);
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        vec![remove_cmd_for(std::slice::from_ref(&pkg.name), opts)]
    }

    /// The removal runs the solver first when the dependencies must stay.
    ///
    /// `apk del` would take the dependencies that become unused with it.
    /// The user who unchecks the cleanup asked to keep them, so they are
    /// added to the world before the deletion; the solver then has a reason
    /// to leave them installed.
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        let chosen: Vec<String> = packages
            .iter()
            .map(|package| package.name.clone())
            .collect();
        let mut commands = Vec::new();
        if !opts.deps {
            // A solver that refuses to simulate (for example when a kernel
            // is still referenced) must not block the removal the user
            // already confirmed. Without a simulation there is simply no
            // dependency to keep; the real command reports any failure.
            let purged = simulate_removal(&chosen).unwrap_or_default();
            let keep = cleanup_names(&chosen, &purged);
            if !keep.is_empty() {
                commands.push(keep_cmd_for(&keep));
            }
        }
        commands.push(remove_cmd_for(&chosen, opts));
        Ok(commands)
    }

    /// The confirmation names the dependencies apk would take with the
    /// chosen packages, or the command that keeps them.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let chosen: Vec<String> = packages
            .iter()
            .map(|package| package.name.clone())
            .collect();
        if chosen.is_empty() {
            return Ok(RemovalPreview::default());
        }
        let purged = simulate_removal(&chosen).unwrap_or_default();
        let cleanup = if opts.deps {
            cleanup_names(&chosen, &purged)
        } else {
            Vec::new()
        };
        let mut commands = Vec::new();
        if !opts.deps {
            let keep = cleanup_names(&chosen, &purged);
            if !keep.is_empty() {
                commands.push(keep_cmd_for(&keep).display_full());
            }
        }
        commands.push(remove_cmd_for(&chosen, opts).display_full());
        Ok(RemovalPreview {
            commands,
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup,
            paths: Vec::new(),
            complete: !purged.is_empty(),
        })
    }

    /// `apk query --orphaned` names the packages that no world package
    /// needs. They are removed by name, one by one, so the user can keep
    /// any of them.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let out = capture(
            "apk",
            &[
                "query",
                "--installed",
                "*",
                "--fields",
                "name,reverse-depends,install-if",
            ],
        )?;
        let packages = unused_packages(&parse_installed(&out), &wanted_packages());
        Ok(CleanupPlan {
            commands: self
                .cleanup_cmds_for(&packages)
                .iter()
                .map(|command| command.display_full())
                .collect(),
            packages,
            complete: true,
        })
    }

    /// Remove exactly the chosen orphans.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        if packages.is_empty() {
            return Vec::new();
        }
        vec![remove_cmd_for(packages, RemoveOpts::default())]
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

    /// The solver takes the unused dependencies with the package; the
    /// cleanup can be shown and can be refused.
    fn supports_clean_deps(&self) -> bool {
        true
    }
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
        let names = vec![
            "vanishbustertest-a".to_string(),
            "vanishbustertest-b".to_string(),
            "vanishbustertest-c".to_string(),
        ];
        let command = remove_cmd_for(&names, RemoveOpts::default());
        assert_eq!(
            command.args,
            vec![
                "del",
                "vanishbustertest-a",
                "vanishbustertest-b",
                "vanishbustertest-c"
            ]
        );
    }

    #[test]
    fn purge_is_one_flag_and_the_cleanup_can_be_kept() {
        let backend = ApkBackend;
        assert!(backend.supports_purge());
        assert!(backend.supports_clean_deps());

        let names = vec!["nano".to_string()];
        let plain = remove_cmd_for(&names, RemoveOpts::default());
        assert_eq!(plain.args, vec!["del", "nano"]);

        let purged = remove_cmd_for(
            &names,
            RemoveOpts {
                purge: true,
                ..RemoveOpts::default()
            },
        );
        assert_eq!(purged.args, vec!["del", "--purge", "nano"]);

        // Keeping the dependencies is adding them to the world first.
        let keep = keep_cmd_for(&["libssl3".to_string(), "musl".to_string()]);
        assert_eq!(keep.args, vec!["add", "libssl3", "musl"]);
    }

    #[test]
    fn the_simulated_transaction_names_the_cleanup() {
        let out = "\
(1/3) Purging htop (3.3.0-r0)
(2/3) Purging libncursesw (6.5_p20241006-r3)
(3/3) Purging nano (8.2-r0)
OK: 0 MiB in 0 packages
";
        let purged = parse_purged(out);
        assert_eq!(purged, vec!["htop", "libncursesw", "nano"]);
        let chosen = vec!["htop".to_string()];
        assert_eq!(cleanup_names(&chosen, &purged), vec!["libncursesw", "nano"]);
        assert!(cleanup_names(&purged, &purged).is_empty());
    }

    #[test]
    fn a_dependency_expression_gives_its_name() {
        assert_eq!(dependency_name("musl").as_deref(), Some("musl"));
        assert_eq!(dependency_name("libstdc++").as_deref(), Some("libstdc++"));
        assert_eq!(
            dependency_name("so:libssl.so.3=3.5.9-r0").as_deref(),
            Some("so:libssl.so.3")
        );
        assert_eq!(dependency_name("cmd:foo>=1").as_deref(), Some("cmd:foo"));
        assert_eq!(dependency_name("!vlan"), None);
        assert_eq!(dependency_name("/bin/sh"), None);
        assert_eq!(dependency_name(""), None);
    }

    #[test]
    fn the_installed_query_is_read_block_by_block() {
        let out = "\
Name: alpine-base
Reverse-Depends:
Install-If:

Name: busybox
Reverse-Depends: alpine-base busybox-suid
Install-If: mdev-conf
";
        let packages = parse_installed(out);
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "alpine-base");
        assert!(packages[0].reverse_depends.is_empty());
        assert_eq!(packages[1].name, "busybox");
        assert_eq!(
            packages[1].reverse_depends,
            vec!["alpine-base", "busybox-suid"]
        );
        assert_eq!(packages[1].install_if, vec!["mdev-conf"]);
    }

    #[test]
    fn only_the_packages_no_wanted_package_reaches_are_unused() {
        let installed = vec![
            Installed {
                name: "alpine-base".to_string(),
                ..Installed::default()
            },
            Installed {
                name: "openrc".to_string(),
                reverse_depends: vec!["alpine-base".to_string()],
                ..Installed::default()
            },
            Installed {
                name: "libcap2".to_string(),
                reverse_depends: vec!["openrc".to_string()],
                ..Installed::default()
            },
            Installed {
                name: "libstdc++".to_string(),
                ..Installed::default()
            },
            Installed {
                name: "libgcc".to_string(),
                reverse_depends: vec!["libstdc++".to_string()],
                ..Installed::default()
            },
            // apk installed it because an install-if rule holds; it is not
            // an orphan even when nothing depends on it.
            Installed {
                name: "nano-openrc".to_string(),
                install_if: vec!["nano".to_string()],
                ..Installed::default()
            },
        ];
        let wanted: HashSet<String> = ["alpine-base".to_string()].into_iter().collect();
        let unused = unused_packages(&installed, &wanted);
        assert_eq!(unused, vec!["libgcc", "libstdc++"]);
    }

    #[test]
    fn a_chain_of_unused_packages_goes_together() {
        let installed = vec![
            Installed {
                name: "app".to_string(),
                ..Installed::default()
            },
            Installed {
                name: "liba".to_string(),
                reverse_depends: vec!["app".to_string()],
                ..Installed::default()
            },
            Installed {
                name: "libb".to_string(),
                reverse_depends: vec!["liba".to_string()],
                ..Installed::default()
            },
            Installed {
                name: "left".to_string(),
                ..Installed::default()
            },
            Installed {
                name: "left-lib".to_string(),
                reverse_depends: vec!["left".to_string()],
                ..Installed::default()
            },
        ];
        let wanted: HashSet<String> = ["app".to_string()].into_iter().collect();
        let unused = unused_packages(&installed, &wanted);
        assert_eq!(unused, vec!["left", "left-lib"]);
    }
}

//! openSUSE backend (rpm database + zypper).

use std::collections::HashSet;
use std::time::Duration;

use crate::backends::rpmdb::{native_frontend, query_rpm_packages};
use crate::backends::{Backend, CleanupPlan, RemovalPreview};
use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture_env, capture_timeout_env, which, Cmd};

/// zypper backend (openSUSE, SLE).
pub struct ZypperBackend;

/// One transaction for every chosen package.
///
/// zypper removes the chosen packages and the dependents that need them; the
/// cleanup flag only controls dependencies that become unused. `--no-refresh`
/// keeps the removal away from the network.
fn remove_cmds_for(packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut args = vec![
        "--non-interactive".to_string(),
        "--no-refresh".to_string(),
        "remove".to_string(),
    ];
    args.push(if opts.deps {
        "--clean-deps".to_string()
    } else {
        "--no-clean-deps".to_string()
    });
    args.push("--".to_string());
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    vec![Cmd::new("zypper", &args, true)]
}

/// Remove the chosen packages with rpm's dependency checks turned off, so a
/// program that needs them stays installed. The warning names those programs.
fn force_remove_cmds(packages: &[Package]) -> Vec<Cmd> {
    let mut args = vec!["-e".to_string(), "--nodeps".to_string(), "--".to_string()];
    for package in packages {
        args.push(rpm_removal_spec(package));
    }
    vec![Cmd::new("rpm", &args, true)]
}

/// zypper selects a version by capability (`name.arch=edition`), but the
/// force removal runs through `rpm -e`, which needs a NEVRA. Translate only
/// that case; an ordinary name or `name.arch` is already accepted by rpm.
fn rpm_removal_spec(package: &Package) -> String {
    let spec = package.removal_spec();
    let Some((base, edition)) = spec.split_once('=') else {
        return spec.to_string();
    };
    let Some((name, arch)) = base.split_once('.') else {
        return spec.to_string();
    };
    format!("{name}-{edition}.{arch}")
}

#[derive(Clone, Debug, Default)]
struct ZypperPlan {
    affected: Vec<String>,
    cleanup: Vec<String>,
    complete: bool,
}

impl Backend for ZypperBackend {
    fn id(&self) -> &'static str {
        "zypper"
    }

    fn label(&self) -> &'static str {
        "ZYPPER (openSUSE / SLES)"
    }

    fn available(&self) -> bool {
        which("zypper").is_some() && which("rpm").is_some() && native_frontend() == Some("zypper")
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        let packages = query_rpm_packages("zypper")?;
        let manual = user_installed();
        let mut packages = packages;
        if !manual.is_empty() {
            for pkg in &mut packages {
                pkg.auto = !manual.contains(&pkg.name);
            }
        }
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        remove_cmds_for(std::slice::from_ref(pkg), opts)
    }

    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        // zypper removes the chosen packages and every package that needs
        // them. A dependent is a program the user did not choose: the
        // removal takes the chosen names with rpm's dependency checks off,
        // so the dependent stays installed with a warning.
        let mut cmds = force_remove_cmds(packages);
        if opts.deps {
            if let Ok(plan) = plan_removal(packages, opts) {
                if !plan.cleanup.is_empty() {
                    cmds.extend(self.cleanup_cmds_for(&plan.cleanup));
                }
            }
        }
        Ok(cmds)
    }

    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let plan = plan_removal(packages, opts)?;
        let plain = plan_removal(
            packages,
            RemoveOpts {
                deps: false,
                ..opts
            },
        )?;
        let commands = self
            .removal_cmds(packages, opts)?
            .iter()
            .map(|command| command.display_full())
            .collect();
        let requested = requested_names(packages);
        let reason = requested.first().cloned().unwrap_or_default();
        let kept_broken: Vec<String> = plain
            .affected
            .iter()
            .filter(|name| !requested.iter().any(|wanted| wanted == *name))
            .map(|name| format!("{name} — needs {reason}"))
            .collect();
        Ok(RemovalPreview {
            commands,
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken,
            cleanup: plan.cleanup,
            paths: Vec::new(),
            complete: plan.complete,
        })
    }

    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        self.simulate_many(std::slice::from_ref(pkg), opts)
    }

    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(plan_removal(packages, opts)?.affected)
    }

    fn supports_purge(&self) -> bool {
        false
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Home
    }

    /// zypper has no `autoremove`; unneeded packages are found with
    /// `zypper packages --unneeded` and removed in one transaction.
    fn cleanup_cmds(&self) -> Vec<Cmd> {
        let names = unneeded_packages().unwrap_or_default();
        if names.is_empty() {
            return Vec::new();
        }
        let mut args = vec![
            "--non-interactive".to_string(),
            "--no-refresh".to_string(),
            "remove".to_string(),
            "--clean-deps".to_string(),
            "--".to_string(),
        ];
        args.extend(names);
        vec![Cmd::new("zypper", &args, true)]
    }

    /// Remove exactly the chosen unused packages.
    ///
    /// `--clean-deps` would also take the dependencies that become unused,
    /// including the ones the user asked to keep. The chosen names are
    /// removed alone; the next cleanup shows whatever they leave unused.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        if packages.is_empty() {
            return Vec::new();
        }
        let mut args = vec![
            "--non-interactive".to_string(),
            "--no-refresh".to_string(),
            "remove".to_string(),
            "--".to_string(),
        ];
        args.extend(packages.iter().cloned());
        vec![Cmd::new("zypper", &args, true)]
    }

    /// The unneeded packages zypper names, which are exactly what the
    /// cleanup takes.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let names = unneeded_packages()?;
        let commands = self
            .cleanup_cmds_for(&names)
            .iter()
            .map(|command| command.display_full())
            .collect();
        Ok(CleanupPlan {
            commands,
            packages: names,
            complete: true,
        })
    }
}

/// Names of packages installed explicitly by the user.
///
/// `zypper --quiet pa --userinstalled` prints rows whose first three columns
/// are status, name and type: `i+ | bash | package | ...`. Only the name is
/// taken; `LC_ALL=C` makes the status column stable.
fn user_installed() -> HashSet<String> {
    let out = capture_timeout_env(
        "zypper",
        &["--quiet", "--no-refresh", "pa", "--userinstalled"],
        Duration::from_secs(30),
        &[("LC_ALL", "C")],
    )
    .unwrap_or_default();
    parse_package_table(&out).into_iter().collect()
}

fn unneeded_packages() -> Result<Vec<String>, String> {
    let out = capture_timeout_env(
        "zypper",
        &[
            "--non-interactive",
            "--quiet",
            "--no-refresh",
            "packages",
            "--unneeded",
        ],
        Duration::from_secs(30),
        &[("LC_ALL", "C")],
    )
    .map_err(|e| format!("the list of unused packages could not be read: {e}"))?;
    Ok(parse_package_table(&out))
}

/// Read the name column of a zypper package table.
///
/// The column order changed between zypper releases: older versions print
/// `S | Name | Type | Version | Arch | Repository`, while zypper 1.14 prints
/// `S | Repository | Name | Version | Arch`. The header names the columns, so
/// the index is taken from it instead of being assumed.
fn parse_package_table(out: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut name_column: Option<usize> = None;
    for line in out.lines() {
        let line = line.trim();
        if !line.contains('|') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').map(|field| field.trim()).collect();
        if fields.len() < 3 {
            continue;
        }
        if let Some(index) = fields
            .iter()
            .position(|field| field.eq_ignore_ascii_case("Name"))
        {
            name_column = Some(index);
            continue;
        }
        if fields[0] != "i" && fields[0] != "i+" {
            continue;
        }
        let index = name_column.unwrap_or(1);
        let Some(name) = fields.get(index) else {
            continue;
        };
        if name.is_empty() || !valid_package_name(name) {
            continue;
        }
        names.push((*name).to_string());
    }
    names
}

fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
}

/// Ask zypper to solve the removal without running it.
fn plan_removal(packages: &[Package], opts: RemoveOpts) -> Result<ZypperPlan, String> {
    let requested = requested_names(packages);
    if packages.is_empty() {
        return Ok(ZypperPlan {
            affected: Vec::new(),
            cleanup: Vec::new(),
            complete: true,
        });
    }

    let mut args = vec![
        "--non-interactive".to_string(),
        "--no-refresh".to_string(),
        "remove".to_string(),
        "--dry-run".to_string(),
    ];
    args.push(if opts.deps {
        "--clean-deps".to_string()
    } else {
        "--no-clean-deps".to_string()
    });
    args.push("--".to_string());
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();

    match capture_timeout_env("zypper", &refs, Duration::from_secs(60), &[("LC_ALL", "C")]) {
        Ok(out) => Ok(parse_zypper_plan(&out, &requested, opts.deps)),
        Err(error) => {
            let lower = error.to_ascii_lowercase();
            if lower.contains("not found")
                || lower.contains("no provider")
                || lower.contains("no matching")
                || lower.contains("nothing provides")
            {
                Err(error)
            } else {
                // A repository that cannot be read does not have to block a
                // removal the user already chose. The interface is told that
                // the preview is not complete instead of being lied to.
                Ok(ZypperPlan {
                    affected: requested,
                    cleanup: Vec::new(),
                    complete: false,
                })
            }
        }
    }
}

fn requested_names(packages: &[Package]) -> Vec<String> {
    let mut names = Vec::new();
    for package in packages {
        if !names.contains(&package.name) {
            names.push(package.name.clone());
        }
    }
    names
}

/// Read the "The following packages are going to be REMOVED" block.
///
/// zypper prints one package per line, usually as a full NEVRA. A selected
/// package is mapped back to its plain name so that the confirmation does not
/// name the same program twice; the other rows stay as zypper wrote them.
fn parse_zypper_plan(out: &str, requested: &[String], deps: bool) -> ZypperPlan {
    let mut affected = Vec::new();
    let mut in_section = false;
    let mut saw_section = false;

    for line in out.lines() {
        let text = line.trim();
        let lower = text.to_ascii_lowercase();
        if text.is_empty() {
            in_section = false;
            continue;
        }
        if lower.contains("following") && lower.contains("removed") {
            in_section = true;
            saw_section = true;
            continue;
        }
        if lower.contains("package to remove")
            || lower.contains("packages to remove")
            || lower.contains("nothing to do")
        {
            in_section = false;
            continue;
        }
        if !in_section {
            continue;
        }
        for token in text.split_whitespace() {
            if token.starts_with('-') || token.starts_with('(') {
                continue;
            }
            let name = requested
                .iter()
                .find(|name| token_is_package(token, name))
                .cloned()
                .unwrap_or_else(|| token.to_string());
            if !affected.contains(&name) {
                affected.push(name);
            }
        }
    }

    for name in requested {
        if !affected.contains(name) {
            affected.push(name.clone());
        }
    }

    // zypper shows the requested package, the dependents it would take and
    // the unused dependencies in the same block. Only the latter are safe to
    // remove with `--clean-deps`; the dependents stay installed with a
    // warning. With `--no-clean-deps` there is nothing to clean up.
    let cleanup = if deps {
        affected
            .iter()
            .filter(|name| !requested.iter().any(|wanted| wanted == *name))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let complete = saw_section
        || out.to_ascii_lowercase().contains("nothing to do")
        || out.to_ascii_lowercase().contains("no packages");
    ZypperPlan {
        affected,
        cleanup,
        complete,
    }
}

/// True when a NEVRA token belongs to a package name.
///
/// The version always starts with a digit or an epoch, so `kernel-core-...`
/// is not mistaken for the selected `kernel`.
fn token_is_package(token: &str, name: &str) -> bool {
    if token == name {
        return true;
    }
    if let Some(rest) = token.strip_prefix(name) {
        if let Some(rest) = rest.strip_prefix('-') {
            return rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == ':');
        }
        if let Some(rest) = rest.strip_prefix('.') {
            return rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        }
    }
    false
}

/// Read the raw zypper package table (exposed for diagnostics).
pub fn package_table() -> String {
    capture_env(
        "zypper",
        &["--quiet", "--no-refresh", "pa"],
        &[("LC_ALL", "C")],
    )
    .unwrap_or_default()
}

/// Verify that the rpm inventory and the zypper user list agree.
///
/// Used by the test-suite to catch a zypper table layout change.
pub fn manual_names_are_valid(names: &HashSet<String>, inventory: &[Package]) -> bool {
    let known: HashSet<&str> = inventory.iter().map(|p| p.name.as_str()).collect();
    names.iter().all(|n| known.contains(n.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_column_of_the_zypper_table_is_read() {
        let out = "\
S | Name       | Type    | Version     | Arch   | Repository
--+------------+---------+-------------+--------+-----------
i | bash       | package | 5.2-1.1     | x86_64 | @System
i+| kernel-default | package | 6.4.0-1.1 | x86_64 | @System
";
        assert_eq!(
            parse_package_table(out),
            vec!["bash".to_string(), "kernel-default".to_string()]
        );
    }

    #[test]
    fn the_new_zypper_column_order_is_read_from_the_header() {
        // zypper 1.14 prints the repository before the name.
        let out = "\
S  | Repository      | Name            | Version      | Arch
---+-----------------+-----------------+--------------+-------
i+ | repo-oss (16.1) | aaa_base-extras | 84.87-1.1    | x86_64
i+ | repo-oss (16.1) | 7zip            | 24.09-1.1    | x86_64
i  | repo-oss (16.1) | bash            | 5.2.37-1.1   | x86_64
";
        assert_eq!(
            parse_package_table(out),
            vec![
                "aaa_base-extras".to_string(),
                "7zip".to_string(),
                "bash".to_string()
            ]
        );
    }

    #[test]
    fn the_remove_command_controls_only_unused_dependencies() {
        let package = Package::new("zypper", "cowsay");
        let plain = remove_cmds_for(std::slice::from_ref(&package), RemoveOpts::default());
        assert!(plain[0].args.contains(&"--no-clean-deps".to_string()));
        assert!(!plain[0].args.contains(&"--clean-deps".to_string()));

        let with_deps = remove_cmds_for(
            std::slice::from_ref(&package),
            RemoveOpts {
                deps: true,
                ..RemoveOpts::default()
            },
        );
        assert!(with_deps[0].args.contains(&"--clean-deps".to_string()));
    }

    #[test]
    fn a_dry_run_names_the_packages_and_keeps_the_selection_plain() {
        let out = "\
Loading repository data...
Reading installed packages...
Resolving package dependencies...

The following 2 packages are going to be REMOVED:
  cowsay-3.8.4-1.1.noarch
  perl-File-Find-1.44-1.1.noarch

2 packages to remove.
";
        let plan = parse_zypper_plan(out, &["cowsay".to_string()], false);
        assert!(plan.complete);
        assert_eq!(
            plan.affected,
            vec![
                "cowsay".to_string(),
                "perl-File-Find-1.44-1.1.noarch".to_string()
            ]
        );
    }

    #[test]
    fn every_name_on_a_zypper_row_is_read_as_a_cleanup_package() {
        // openSUSE prints several unused dependencies on one indented row.
        let out = "\
The following 2 packages are going to be REMOVED:
  libcaca0 toilet

2 packages to remove.
";
        let plan = parse_zypper_plan(out, &["toilet".to_string()], true);
        assert!(plan.complete);
        assert_eq!(plan.affected, vec!["libcaca0", "toilet"]);
        assert_eq!(plan.cleanup, vec!["libcaca0"]);
    }

    #[test]
    fn a_longer_name_is_not_mistaken_for_a_version_of_a_shorter_one() {
        assert!(token_is_package(
            "kernel-default-6.4.0-1.1.x86_64",
            "kernel-default"
        ));
        assert!(!token_is_package("kernel-core-6.4.0-1.1.x86_64", "kernel"));
    }

    #[test]
    fn a_zypper_capability_becomes_an_rpm_nevra() {
        let mut package = Package::new("zypper", "kernel-default");
        package.version = "6.12.0-160100.8.1".to_string();
        package.native_id = "kernel-default.x86_64=6.12.0-160100.8.1".to_string();
        assert_eq!(
            rpm_removal_spec(&package),
            "kernel-default-6.12.0-160100.8.1.x86_64"
        );
        let plain = Package::new("zypper", "toilet");
        assert_eq!(rpm_removal_spec(&plain), "toilet");
    }

    #[test]
    fn a_chosen_cleanup_leaves_the_kept_packages_alone() {
        let chosen = vec!["cowsay".to_string()];
        let commands = ZypperBackend.cleanup_cmds_for(&chosen);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].program, "zypper");
        assert!(
            !commands[0].args.iter().any(|arg| arg == "--clean-deps"),
            "the cleanup must not take a dependency that was kept"
        );
        assert_eq!(
            &commands[0].args[commands[0].args.len() - 2..],
            &["--", "cowsay"]
        );
        assert!(ZypperBackend.cleanup_cmds_for(&[]).is_empty());
    }
}

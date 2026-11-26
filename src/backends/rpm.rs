//! Fedora / RHEL / CentOS backends (rpm database + dnf / yum).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::backends::rpmdb::{native_frontend, query_rpm_packages, rpm_available};
use crate::backends::{Backend, CleanupPlan, RemovalPreview};
use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture_timeout_env, which, Cmd};

/// dnf backend (Fedora, RHEL 8+, Rocky, AlmaLinux).
pub struct DnfBackend;

/// yum backend (RHEL / CentOS legacy).
pub struct YumBackend;

/// The one command that removes every chosen RPM in one transaction.
///
/// The identifiers come from the rpm inventory: a plain name when it is
/// unique, `name.arch` for a multilib pair, and a NEVRA when two installed
/// versions share the name. `clean_requirements_on_remove` controls only the
/// dependencies that become unused; dependents that the solver must remove to
/// keep the system consistent are outside that option and are shown by the
/// preview.
fn remove_cmds_for(program: &str, packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut args = vec!["remove".to_string(), "-y".to_string()];
    args.push(format!(
        "--setopt=clean_requirements_on_remove={}",
        if opts.deps { "True" } else { "False" }
    ));
    args.push("--".to_string());
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    vec![Cmd::new(program, &args, true)]
}

/// What dnf says it would remove, before anything runs.
#[derive(Clone, Debug, Default)]
struct DnfPlan {
    affected: Vec<String>,
    cleanup: Vec<String>,
    complete: bool,
}

/// Ask dnf to solve the removal into a stored transaction.
///
/// `dnf5 remove --store=DIR` resolves the transaction and writes it to a
/// directory instead of running it. It works without root and without
/// touching a package. Older dnf has no such option; the preview is then
/// marked incomplete instead of guessing.
fn plan_removal(program: &str, packages: &[Package], opts: RemoveOpts) -> Result<DnfPlan, String> {
    let requested = requested_names(packages);
    if packages.is_empty() {
        return Ok(DnfPlan {
            affected: Vec::new(),
            cleanup: Vec::new(),
            complete: true,
        });
    }
    if program != "dnf" {
        // yum has no stored-transaction mode. Its removal still works; only
        // the exact list of the extra packages is not available.
        return Ok(incomplete_plan(requested));
    }

    match stored_transaction(packages, opts, true) {
        Ok(out) => Ok(parse_dnf_plan(&out, &requested)),
        Err(first) => {
            let lower = first.to_ascii_lowercase();
            if is_unknown_store(&lower) {
                return Ok(incomplete_plan(requested));
            }
            // A fresh machine may have no usable dnf cache. The same command
            // without `-C` may refresh the metadata and answer; it still only
            // stores a transaction.
            if is_cache_error(&lower) {
                if let Ok(out) = stored_transaction(packages, opts, false) {
                    return Ok(parse_dnf_plan(&out, &requested));
                }
            }
            Err(first)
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

fn incomplete_plan(requested: Vec<String>) -> DnfPlan {
    DnfPlan {
        affected: requested,
        cleanup: Vec::new(),
        complete: false,
    }
}

fn is_unknown_store(error: &str) -> bool {
    (error.contains("unknown argument") || error.contains("unrecognized option"))
        && error.contains("store")
}

fn is_cache_error(error: &str) -> bool {
    error.contains("cache-only")
        || error.contains("no cached")
        || error.contains("cache is expired")
        || error.contains("cache expired")
}

fn stored_transaction(
    packages: &[Package],
    opts: RemoveOpts,
    cache_only: bool,
) -> Result<String, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let store = std::env::temp_dir().join(format!(
        "vanish-buster-dnf-{}-{}-{}",
        std::process::id(),
        stamp,
        sequence
    ));

    let mut args: Vec<String> = Vec::new();
    if cache_only {
        args.push("-C".to_string());
    }
    args.push("remove".to_string());
    args.push("-y".to_string());
    args.push(format!("--store={}", store.display()));
    args.push(format!(
        "--setopt=clean_requirements_on_remove={}",
        if opts.deps { "True" } else { "False" }
    ));
    args.push("--".to_string());
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = capture_timeout_env("dnf", &refs, Duration::from_secs(45), &[("LC_ALL", "C")]);
    let _ = std::fs::remove_dir_all(&store);
    out
}

/// Read the transaction summary dnf5 prints.
///
/// The rows are `name arch version repository size`; only the first word is
/// needed. The section title tells whether the row is a requested package, a
/// dependent that has to go with it, or an unused dependency that the cleanup
/// option would remove.
fn parse_dnf_plan(out: &str, requested: &[String]) -> DnfPlan {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        None,
        Remove,
        Cleanup,
    }

    let mut affected = Vec::new();
    let mut cleanup = Vec::new();
    let mut section = Section::None;
    let mut saw_section = false;
    let lower_all = out.to_ascii_lowercase();

    for line in out.lines() {
        let text = line.trim();
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("removing") && lower.ends_with(':') {
            saw_section = true;
            section = if lower.contains("unused") {
                Section::Cleanup
            } else {
                Section::Remove
            };
            continue;
        }
        if text.is_empty()
            || lower.starts_with("transaction summary")
            || lower.starts_with("after this operation")
            || lower.starts_with("the operation will only")
            || lower.starts_with("complete!")
        {
            section = Section::None;
            continue;
        }
        if section == Section::None {
            continue;
        }
        if lower.starts_with("package ") || lower.starts_with("arch ") {
            continue;
        }
        let Some(name) = text.split_whitespace().next() else {
            continue;
        };
        if name.is_empty() || name.starts_with("Removing") || name == "..." {
            continue;
        }
        push_unique(&mut affected, name.to_string());
        if section == Section::Cleanup {
            push_unique(&mut cleanup, name.to_string());
        }
    }

    for name in requested {
        push_unique(&mut affected, name.clone());
    }

    let complete = saw_section
        || lower_all.contains("nothing to do")
        || lower_all.contains("no packages marked");
    DnfPlan {
        affected,
        cleanup,
        complete,
    }
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// Remove only the named packages with rpm's dependency checks turned off.
///
/// A package manager that resolves dependencies would take the programs that
/// need the choice with it. Those programs stay installed here; the question
/// names them and says they may stop working.
fn force_remove_cmds(packages: &[Package], cleanup: &[String]) -> Vec<Cmd> {
    let mut names: Vec<String> = packages
        .iter()
        .map(|package| package.removal_spec().to_string())
        .collect();
    for name in cleanup {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let mut args = vec!["-e".to_string(), "--nodeps".to_string(), "--".to_string()];
    args.extend(names);
    vec![Cmd::new("rpm", &args, true)]
}

fn removal_preview_for(
    program: &str,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<RemovalPreview, String> {
    let plan = plan_removal(program, packages, opts)?;
    let commands = force_remove_cmds(packages, &plan.cleanup)
        .iter()
        .map(|command| command.display_full())
        .collect();
    let requested = requested_names(packages);
    let reason = requested.first().cloned().unwrap_or_default();
    let kept_broken: Vec<String> = plan
        .affected
        .iter()
        .filter(|name| !requested.iter().any(|wanted| wanted == *name))
        .filter(|name| !plan.cleanup.iter().any(|clean| clean == *name))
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

impl Backend for YumBackend {
    fn id(&self) -> &'static str {
        "yum"
    }
    fn label(&self) -> &'static str {
        "YUM (RHEL / CentOS legacy)"
    }
    fn available(&self) -> bool {
        rpm_available() && which("yum").is_some() && native_frontend() == Some("yum")
    }
    fn list(&self) -> Result<Vec<Package>, String> {
        query_rpm_packages("yum")
    }
    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        remove_cmds_for("yum", std::slice::from_ref(pkg), opts)
    }
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        let plan = plan_removal("yum", packages, opts)?;
        Ok(force_remove_cmds(packages, &plan.cleanup))
    }
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        removal_preview_for("yum", packages, opts)
    }
    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        self.simulate_many(std::slice::from_ref(pkg), opts)
    }
    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(plan_removal("yum", packages, opts)?.affected)
    }
    fn supports_purge(&self) -> bool {
        false
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Home
    }
    fn cleanup_cmds(&self) -> Vec<Cmd> {
        vec![Cmd::new("yum", &["autoremove", "-y"], true)]
    }

    /// yum cannot list what an autoremove would take before it runs. A
    /// cleanup the user cannot see is refused instead of run blind.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        Err(
            "yum cannot show the packages of an autoremove before it runs; nothing was cleaned"
                .to_string(),
        )
    }
}

impl Backend for DnfBackend {
    fn id(&self) -> &'static str {
        "dnf"
    }

    fn label(&self) -> &'static str {
        "DNF (Fedora / RHEL / Rocky)"
    }

    fn available(&self) -> bool {
        rpm_available() && which("dnf").is_some() && native_frontend() == Some("dnf")
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        query_rpm_packages("dnf")
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        remove_cmds_for("dnf", std::slice::from_ref(pkg), opts)
    }

    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        let plan = plan_removal("dnf", packages, opts)?;
        Ok(force_remove_cmds(packages, &plan.cleanup))
    }

    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        removal_preview_for("dnf", packages, opts)
    }

    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        self.simulate_many(std::slice::from_ref(pkg), opts)
    }

    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(plan_removal("dnf", packages, opts)?.affected)
    }

    fn supports_purge(&self) -> bool {
        false
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Home
    }

    fn cleanup_cmds(&self) -> Vec<Cmd> {
        vec![Cmd::new("dnf", &["autoremove", "-y"], true)]
    }

    /// Remove exactly the chosen unneeded packages.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        if packages.is_empty() {
            return Vec::new();
        }
        let mut args: Vec<String> = vec!["remove".to_string(), "-y".to_string(), "--".to_string()];
        args.extend(packages.iter().cloned());
        vec![Cmd::new("dnf", &args, true)]
    }

    /// The packages dnf calls unneeded, which are what its autoremove takes.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let out = capture_timeout_env(
            "dnf",
            &[
                "-q",
                "repoquery",
                "--unneeded",
                "--queryformat",
                "%{name}\n",
            ],
            Duration::from_secs(90),
            &[("LC_ALL", "C")],
        )
        .map_err(|e| format!("the list of unused packages could not be read: {e}"))?;
        let mut packages: Vec<String> = Vec::new();
        for line in out.lines() {
            let name = line.trim();
            if !name.is_empty() && !packages.iter().any(|seen| seen == name) {
                packages.push(name.to_string());
            }
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, version: &str, arch: &str) -> Package {
        let mut package = Package::new("dnf", name);
        package.version = version.to_string();
        package.arch = arch.to_string();
        package.display = format!("{name}.{arch}");
        package.native_id = format!("{name}-{version}.{arch}");
        package
    }

    #[test]
    fn one_command_removes_every_chosen_package() {
        let packages = vec![
            package("kernel", "6.19.10-300.fc44", "x86_64"),
            package("kernel", "7.2.11-200.fc44", "x86_64"),
        ];
        let commands = remove_cmds_for("dnf", &packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert!(commands[0]
            .args
            .contains(&"kernel-6.19.10-300.fc44.x86_64".to_string()));
        assert!(commands[0]
            .args
            .contains(&"kernel-7.2.11-200.fc44.x86_64".to_string()));
    }

    #[test]
    fn the_cleanup_option_is_explicit_in_both_directions() {
        let packages = vec![package("cowsay", "3.8.4-5.fc44", "noarch")];

        let plain = remove_cmds_for("dnf", &packages, RemoveOpts::default());
        assert!(plain[0]
            .args
            .contains(&"--setopt=clean_requirements_on_remove=False".to_string()));

        let with_deps = remove_cmds_for(
            "dnf",
            &packages,
            RemoveOpts {
                deps: true,
                ..RemoveOpts::default()
            },
        );
        assert!(with_deps[0]
            .args
            .contains(&"--setopt=clean_requirements_on_remove=True".to_string()));
    }

    #[test]
    fn the_stored_transaction_is_read_as_a_plan() {
        let out = "\
Package         Arch   Version         Repository      Size
Removing:
 cowsay         noarch 0:3.8.4-5.fc44 fedora      80.5 KiB
Removing dependent packages:
 perl-Getopt-Long noarch 1:2.58-1.fc44 fedora    100.0 KiB
Removing unused dependencies:
 perl-File-Find noarch 0:1.44-525.fc44 updates   42.0 KiB

Transaction Summary:
 Removing:           3 packages
";
        let plan = parse_dnf_plan(out, &["cowsay".to_string()]);
        assert!(plan.complete);
        assert_eq!(
            plan.affected,
            vec!["cowsay", "perl-Getopt-Long", "perl-File-Find"]
        );
        assert_eq!(plan.cleanup, vec!["perl-File-Find"]);
    }

    #[test]
    fn a_chosen_dnf_cleanup_names_only_the_chosen_packages() {
        let chosen = vec!["perl-File-Find".to_string(), "perl-Getopt-Long".to_string()];
        let commands = DnfBackend.cleanup_cmds_for(&chosen);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].program, "dnf");
        assert!(
            !commands[0].args.iter().any(|arg| arg == "autoremove"),
            "a chosen list must not become an autoremove"
        );
        assert_eq!(
            &commands[0].args[commands[0].args.len() - 3..],
            &["--", "perl-File-Find", "perl-Getopt-Long"]
        );
        assert!(DnfBackend.cleanup_cmds_for(&[]).is_empty());
    }
}

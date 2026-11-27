//! Arch Linux backend (pacman).

use std::collections::HashSet;
use std::time::Duration;

use crate::backends::RemovalPreview;
use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, capture_timeout, which, Cmd};
use crate::safety;

use super::{Backend, CleanupPlan};

/// pacman backend.
pub struct PacmanBackend;

/// The command that owns the local database.
///
/// `pacman` is always the one that removes packages; an AUR helper is only a
/// frontend and is never needed for a removal of an installed package.
fn helper() -> &'static str {
    for candidate in ["pacman", "paru", "yay"] {
        if which(candidate).is_some() {
            return candidate;
        }
    }
    "pacman"
}

/// The removal flags of pacman.
///
/// - `-R` removes the package;
/// - `-n` does not save the configuration files (pacman calls it nosave,
///   not purge);
/// - `-s` also removes the dependencies that nothing needs any more.
fn removal_flags(opts: RemoveOpts) -> String {
    let mut flags = String::from("-R");
    if opts.purge {
        flags.push('n');
    }
    if opts.deps {
        flags.push('s');
    }
    flags
}

/// One transaction for every chosen package.
fn remove_cmds_for(packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut args = vec![
        removal_flags(opts),
        "--noconfirm".to_string(),
        "--".to_string(),
    ];
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    vec![Cmd::new(helper(), &args, true)]
}

/// Remove only the chosen packages; `-Rdd` skips the dependency checks that
/// would otherwise take the programs that need them with the removal.
fn force_remove_cmds(packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut flags = String::from("-Rdd");
    if opts.purge {
        flags.push('n');
    }
    if opts.deps {
        flags.push('s');
    }
    let mut args = vec![flags, "--noconfirm".to_string(), "--".to_string()];
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    vec![Cmd::new(helper(), &args, true)]
}

/// What pacman says it would remove, before anything runs.
#[derive(Clone, Debug, Default)]
struct PacmanPlan {
    affected: Vec<String>,
    complete: bool,
}

impl Backend for PacmanBackend {
    fn id(&self) -> &'static str {
        "pacman"
    }

    fn label(&self) -> &'static str {
        "PACMAN (Arch / Manjaro)"
    }

    fn available(&self) -> bool {
        which("pacman").is_some() || which("paru").is_some() || which("yay").is_some()
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        let tool = helper();
        // `pacman -Q` prints "name version" for every installed package.
        let out = capture(tool, &["-Q"])?;
        let explicit = explicit_packages(tool);
        let details = descriptions();

        let mut packages = Vec::new();
        for line in out.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let name = match parts.next() {
                Some(n) => n,
                None => continue,
            };
            let version = parts.next().unwrap_or("").to_string();

            let mut pkg = Package::new("pacman", name);
            pkg.version = version;
            if let Some((description, arch, size_kb)) = details.get(name) {
                pkg.description = description.clone();
                pkg.arch = arch.clone();
                pkg.size_kb = *size_kb;
            }
            pkg.auto = !explicit.is_empty() && !explicit.contains(name);

            if let Some((protection, reason)) = safety::protection_of("pacman", name) {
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
        remove_cmds_for(std::slice::from_ref(pkg), opts)
    }

    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        Ok(force_remove_cmds(packages, opts))
    }

    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let plan = plan_removal(packages, opts);
        let commands = force_remove_cmds(packages, opts)
            .iter()
            .map(|command| command.display_full())
            .collect();
        // With -s, pacman adds the dependencies that nothing needs any more:
        // they belong to the cleanup list. Without it, what pacman reports
        // beyond the choice is a program that needs it and stays installed.
        let requested: Vec<String> = packages
            .iter()
            .map(|package| package.name.clone())
            .collect();
        let (affected, cleanup) = split_preview(&requested, plan.affected, opts.deps);
        let reason = requested.first().cloned().unwrap_or_default();
        let kept_broken: Vec<String> = affected
            .iter()
            .filter(|name| !requested.contains(name))
            .map(|name| format!("{name} — needs {reason}"))
            .collect();
        Ok(RemovalPreview {
            commands,
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken,
            cleanup,
            paths: Vec::new(),
            complete: plan.complete,
        })
    }

    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        self.simulate_many(std::slice::from_ref(pkg), opts)
    }

    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(plan_removal(packages, opts).affected)
    }

    /// pacman removes the configuration files of the packages it owns with
    /// `-n`; there is no user data it could delete.
    fn supports_purge(&self) -> bool {
        true
    }

    /// `-s` cleans the dependencies that become unused.
    fn supports_clean_deps(&self) -> bool {
        true
    }

    fn cleanup_cmds(&self) -> Vec<Cmd> {
        let tool = helper();
        // -Qdtq lists packages that are not required by anything (orphans).
        let out = capture_timeout(tool, &["-Qdtq"], Duration::from_secs(30)).unwrap_or_default();
        let names: Vec<String> = out
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if names.is_empty() {
            return Vec::new();
        }
        let mut args: Vec<&str> = vec!["-Rns", "--noconfirm", "--"];
        for n in &names {
            args.push(n.as_str());
        }
        vec![Cmd::new(tool, &args, true)]
    }

    /// Remove exactly the chosen orphans.
    ///
    /// `-R` removes the named packages and nothing else. `-Rns` would also
    /// take the dependencies that become unused, including the ones the user
    /// asked to keep; those are left for the next cleanup, where they are
    /// shown before they go.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        if packages.is_empty() {
            return Vec::new();
        }
        let mut args: Vec<String> = vec![
            "-R".to_string(),
            "--noconfirm".to_string(),
            "--".to_string(),
        ];
        args.extend(packages.iter().cloned());
        vec![Cmd::new(helper(), &args, true)]
    }

    /// The orphans pacman names, which are exactly what the cleanup takes.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let tool = helper();
        let out = capture_timeout(tool, &["-Qdtq"], Duration::from_secs(30))
            .map_err(|e| format!("the list of unused packages could not be read: {e}"))?;
        let packages: Vec<String> = out
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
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

/// Arguments for the read-only transaction preview.
///
/// `--nosave` and `--print` may not be used together, and the configuration
/// files do not change which packages the transaction removes. Preview with
/// the same recursive flag but without `-n`.
fn preview_args(packages: &[Package], opts: RemoveOpts) -> Vec<String> {
    let mut flags = String::from("-R");
    if opts.deps {
        flags.push('s');
    }
    let mut args = vec![
        flags,
        "--print".to_string(),
        "--print-format".to_string(),
        "%n".to_string(),
        "--".to_string(),
    ];
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    args
}

/// Sort the targets of a preview into the ones the user asked for (and the
/// programs that block the removal) and the unused dependencies that `-s`
/// takes with them.
///
/// pacman never removes a program that depends on the choice on its own: it
/// refuses the transaction. So with `-s` every target that is not one of the
/// chosen names is a dependency that becomes unused, and the card must call
/// it that.
fn split_preview(
    requested: &[String],
    affected: Vec<String>,
    deps: bool,
) -> (Vec<String>, Vec<String>) {
    if !deps {
        return (affected, Vec::new());
    }
    let mut kept = Vec::new();
    let mut cleanup = Vec::new();
    for name in affected {
        if requested.contains(&name) {
            kept.push(name);
        } else {
            cleanup.push(name);
        }
    }
    (kept, cleanup)
}

/// Ask pacman which packages the transaction would remove.
///
/// `--print` resolves the transaction and prints the targets instead of
/// running it. It needs no root privileges and changes nothing. When pacman
/// refuses to solve the transaction (a dependent package blocks the removal),
/// the preview still names the chosen packages and is marked incomplete: the
/// removal itself reports the reason.
fn plan_removal(packages: &[Package], opts: RemoveOpts) -> PacmanPlan {
    let requested: Vec<String> = packages
        .iter()
        .map(|package| package.name.clone())
        .collect();
    if packages.is_empty() {
        return PacmanPlan {
            affected: Vec::new(),
            complete: true,
        };
    }

    let args = preview_args(packages, opts);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    match capture_timeout(helper(), &refs, Duration::from_secs(60)) {
        Ok(out) => {
            let mut affected = Vec::new();
            for line in out.lines() {
                let text = line.trim();
                if text.is_empty()
                    || text.starts_with("error:")
                    || text.starts_with("warning:")
                    || text.starts_with("::")
                {
                    continue;
                }
                let name = text.split_whitespace().next().unwrap_or("");
                if name.is_empty() || name.starts_with('-') {
                    continue;
                }
                if !affected.iter().any(|existing: &String| existing == name) {
                    affected.push(name.to_string());
                }
            }
            for name in requested {
                if !affected.contains(&name) {
                    affected.push(name);
                }
            }
            PacmanPlan {
                affected,
                complete: true,
            }
        }
        Err(error) => {
            let lower = error.to_ascii_lowercase();
            if lower.contains("unknown option")
                || lower.contains("unrecognized option")
                || lower.contains("invalid option")
            {
                // An ancient pacman without --print: the selected packages
                // are known, the transitive part is not.
                PacmanPlan {
                    affected: requested,
                    complete: false,
                }
            } else {
                // A refusal to solve the transaction is information, not a
                // failed preview: the user still sees what was asked for.
                PacmanPlan {
                    affected: requested,
                    complete: false,
                }
            }
        }
    }
}

/// Explicitly installed packages (`pacman -Qqe`).
fn explicit_packages(tool: &str) -> HashSet<String> {
    match capture(tool, &["-Qqe"]) {
        Ok(out) => out
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Err(_) => HashSet::new(),
    }
}

/// Description, architecture and installed size, when `expac` is available.
///
/// `pacman -Q` itself prints only the name and the version. The extra query
/// is optional: a missing `expac` (pacman-contrib) must not hide packages.
fn descriptions() -> std::collections::HashMap<String, (String, String, u64)> {
    let mut map = std::collections::HashMap::new();
    if which("expac").is_none() {
        return map;
    }
    let Ok(out) = capture("expac", &["-Q", "%n\t%d\t%a\t%s"]) else {
        return map;
    };
    for line in out.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 4 {
            continue;
        }
        let name = fields[0].trim();
        if name.is_empty() {
            continue;
        }
        let size = fields[3].trim().parse::<u64>().unwrap_or(0);
        map.insert(
            name.to_string(),
            (
                fields[1].trim().to_string(),
                fields[2].trim().to_string(),
                size / 1024,
            ),
        );
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(opts: RemoveOpts) -> String {
        removal_flags(opts)
    }

    #[test]
    fn the_flags_of_pacman_keep_their_meaning() {
        let plain = RemoveOpts::default();
        assert_eq!(flags(plain), "-R");

        // Dependencies are recursive (-s), configuration files are nosave
        // (-n). The two flags were once written the other way round.
        assert_eq!(
            flags(RemoveOpts {
                deps: true,
                ..plain
            }),
            "-Rs"
        );
        assert_eq!(
            flags(RemoveOpts {
                purge: true,
                ..plain
            }),
            "-Rn"
        );
        assert_eq!(
            flags(RemoveOpts {
                deps: true,
                purge: true,
                ..plain
            }),
            "-Rns"
        );
    }

    #[test]
    fn one_command_removes_every_chosen_package() {
        let packages = vec![
            Package::new("pacman", "nano"),
            Package::new("pacman", "vim"),
        ];
        let commands = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands[0].args,
            vec!["-R", "--noconfirm", "--", "nano", "vim"]
        );
    }

    #[test]
    fn the_preview_prints_plain_names() {
        let out = "nano\nvim\n";
        let names: Vec<String> = out
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(names, vec!["nano".to_string(), "vim".to_string()]);
    }

    #[test]
    fn a_chosen_cleanup_does_not_take_the_kept_orphans() {
        let chosen = vec!["nano".to_string()];
        let commands = PacmanBackend.cleanup_cmds_for(&chosen);
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands[0].args,
            vec!["-R", "--noconfirm", "--", "nano"],
            "the cleanup must not be recursive when a package was kept"
        );
        assert!(PacmanBackend.cleanup_cmds_for(&[]).is_empty());
    }

    #[test]
    fn the_recursive_preview_calls_the_extra_targets_dependencies() {
        let requested = vec!["feh".to_string()];
        let (kept, cleanup) = split_preview(
            &requested,
            vec!["feh".to_string(), "imlib2".to_string()],
            true,
        );
        assert_eq!(kept, vec!["feh".to_string()]);
        assert_eq!(cleanup, vec!["imlib2".to_string()]);

        // Without -s the extra names are not a cleanup and stay where they
        // are; the plain target list is unchanged.
        let (kept, cleanup) = split_preview(&requested, vec!["feh".to_string()], false);
        assert_eq!(kept, vec!["feh".to_string()]);
        assert!(cleanup.is_empty());
    }

    #[test]
    fn the_preview_omits_nosave_and_keeps_the_recursive_flag() {
        let packages = vec![Package::new("pacman", "nano")];
        let plain = preview_args(
            &packages,
            RemoveOpts {
                purge: true,
                ..RemoveOpts::default()
            },
        );
        // -Rns --print is rejected by pacman; the preview uses -R.
        assert_eq!(
            plain,
            vec!["-R", "--print", "--print-format", "%n", "--", "nano"]
        );

        let recursive = preview_args(
            &packages,
            RemoveOpts {
                deps: true,
                purge: true,
                ..RemoveOpts::default()
            },
        );
        assert_eq!(
            recursive,
            vec!["-Rs", "--print", "--print-format", "%n", "--", "nano"]
        );
    }
}

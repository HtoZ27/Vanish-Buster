//! Flatpak backend.

use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, which, Cmd};

use super::{Backend, CleanupPlan, RemovalPreview};

/// Read the explicit columns of `flatpak list --app`.
///
/// Kept apart from the command so a fixture can show that one application
/// installed for the system and the same one installed for the user are two
/// installations, not a duplicate row.
pub fn parse_columns(out: &str) -> Vec<Package> {
    let mut packages = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\t').map(|s| s.trim()).collect();
        if f.is_empty() || f[0].is_empty() {
            continue;
        }
        let mut pkg = Package::new("flatpak", f[0]);
        pkg.version = f.get(1).copied().unwrap_or("").to_string();
        pkg.description = f.get(2).copied().unwrap_or("").to_string();
        pkg.origin = f.get(4).copied().unwrap_or("").to_string();
        // The installation scope is the one flatpak reports. When the column
        // is missing the scope stays unknown: guessing "system" would remove
        // an installation the user made for themselves, with root.
        let scope = f.get(5).copied().unwrap_or("").trim().to_string();
        if !scope.is_empty() {
            pkg.meta = Some(scope);
        }
        pkg.size_kb = f.get(6).map(|size| size_kb(size)).unwrap_or(0);
        packages.push(pkg);
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Flatpak backend.
pub struct FlatpakBackend;

impl Backend for FlatpakBackend {
    fn id(&self) -> &'static str {
        "flatpak"
    }

    fn label(&self) -> &'static str {
        "FLATPAK (sandboxed applications)"
    }

    fn available(&self) -> bool {
        which("flatpak").is_some()
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        let mut packages = Vec::new();

        // Preferred: explicit columns, stable across locales.
        if let Ok(out) = capture(
            "flatpak",
            &[
                "list",
                "--app",
                "--columns=application,version,description,branch,origin,installation,size",
            ],
        ) {
            packages = parse_columns(&out);
            if !packages.is_empty() {
                return Ok(packages);
            }
        }

        // Fallback: the plain table. The first line is the header.
        let out = capture("flatpak", &["list", "--app"])?;
        for line in out.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').map(|s| s.trim()).collect();
            if f.len() < 3 || f[1].is_empty() {
                continue;
            }
            let mut pkg = Package::new("flatpak", f[1]);
            pkg.description = f[0].to_string();
            pkg.version = f[2].to_string();
            // The default table ends with the installation: Name,
            // Application ID, Version, Branch, Installation.
            if let Some(scope) = f.get(4).map(|s| s.trim()) {
                if scope == "user" || scope == "system" {
                    pkg.origin = scope.to_string();
                    pkg.meta = Some(scope.to_string());
                }
            }
            packages.push(pkg);
        }
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        // The installation scope decides whether root is needed: a user
        // installation is removed by the user, a system one by the admin.
        // An unknown scope is never guessed: guessing "system" would ask for
        // root to remove an installation of the user.
        let Some(scope) = pkg.meta.as_deref() else {
            return Vec::new();
        };
        let (flag, needs_root) = match scope {
            "user" => ("--user", false),
            "system" => ("--system", true),
            _ => return Vec::new(),
        };
        let mut args: Vec<&str> = vec!["uninstall", "-y", "--noninteractive", flag];
        args.push(pkg.name.as_str());
        let mut cmd = Cmd::new("flatpak", &args, needs_root);
        if needs_root {
            // flatpak needs the session bus even under sudo.
            cmd = cmd.with_env("XDG_RUNTIME_DIR", &xdg_runtime_dir());
        }
        let mut cmds = vec![cmd];

        // The runtime an application uses is shared with the others: it is
        // kept when another application still needs it, and removed only
        // when nothing does. `--unused` is the package manager's own cleanup.
        if opts.deps {
            let args = ["uninstall", "--unused", "-y", "--noninteractive", flag];
            let mut cmd = Cmd::new("flatpak", &args, needs_root);
            if needs_root {
                cmd = cmd.with_env("XDG_RUNTIME_DIR", &xdg_runtime_dir());
            }
            cmds.push(cmd);
        }

        // The data of the user is moved to the trash by the caller: a system
        // installation removed with pkexec runs as root, and flatpak would
        // look for the data in the home of root, not in the home of the user
        // who asked.
        cmds
    }

    /// Remove every chosen application of a scope with one command.
    ///
    /// Flatpak takes many names in one transaction, so a selection of five
    /// applications is one command per installation scope, not five. The
    /// runtimes that become unused are cleaned afterwards, in the same
    /// scope, because flatpak cannot name them before the applications are
    /// gone.
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        if packages.is_empty() {
            return Err("no package to remove".to_string());
        }
        for package in packages {
            match package.meta.as_deref() {
                Some("user") | Some("system") => {}
                Some(other) => {
                    return Err(format!(
                    "'{}' is installed in an unknown flatpak scope '{other}'; it is not removed",
                    package.display
                ))
                }
                None => {
                    return Err(format!(
                        "the flatpak scope of '{}' is unknown; it is not removed",
                        package.display
                    ))
                }
            }
        }
        let mut cmds = Vec::new();
        for scope in ["system", "user"] {
            let names: Vec<&str> = packages
                .iter()
                .filter(|pkg| pkg.meta.as_deref() == Some(scope))
                .map(|pkg| pkg.name.as_str())
                .collect();
            if names.is_empty() {
                continue;
            }
            let (flag, needs_root) = if scope == "user" {
                ("--user", false)
            } else {
                ("--system", true)
            };
            let mut args: Vec<&str> = vec!["uninstall", "-y", "--noninteractive", flag];
            args.extend(names);
            let mut cmd = Cmd::new("flatpak", &args, needs_root);
            if needs_root {
                cmd = cmd.with_env("XDG_RUNTIME_DIR", &xdg_runtime_dir());
            }
            cmds.push(cmd);

            if opts.deps {
                let args: Vec<&str> = vec!["uninstall", "--unused", "-y", "--noninteractive", flag];
                let mut cmd = Cmd::new("flatpak", &args, needs_root);
                if needs_root {
                    cmd = cmd.with_env("XDG_RUNTIME_DIR", &xdg_runtime_dir());
                }
                cmds.push(cmd);
            }
        }
        Ok(cmds)
    }

    /// The unused runtimes are the cleanup, not programs that depend on the
    /// chosen applications: a flatpak application is self-contained, and
    /// removing one never removes another program.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let commands: Vec<String> = self
            .removal_cmds(packages, opts)?
            .iter()
            .map(|command| command.display_full())
            .collect();
        let cleanup = if opts.deps {
            vec!["the runtimes that nothing needs any more".to_string()]
        } else {
            Vec::new()
        };
        Ok(RemovalPreview {
            commands,
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup,
            paths: Vec::new(),
            // The runtimes that an application leaves behind cannot be named
            // before it is gone: flatpak works them out at removal time.
            complete: !opts.deps,
        })
    }

    /// The unused runtimes of both installation scopes.
    ///
    /// A system cleanup run as root says nothing about the user
    /// installations, and the other way round: both are asked for.
    fn cleanup_cmds(&self) -> Vec<Cmd> {
        let mut cmds = vec![Cmd::new(
            "flatpak",
            &[
                "uninstall",
                "--unused",
                "-y",
                "--noninteractive",
                "--system",
            ],
            true,
        )];
        cmds.push(Cmd::new(
            "flatpak",
            &["uninstall", "--unused", "-y", "--noninteractive", "--user"],
            false,
        ));
        cmds
    }

    /// Remove exactly the chosen unused runtimes.
    ///
    /// The plan writes each runtime as `reference (scope)`, because the same
    /// runtime can be installed for the system and for the user. The chosen
    /// references are removed in one command for each scope, so that a
    /// runtime the user kept is not touched.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        let mut system: Vec<String> = Vec::new();
        let mut user: Vec<String> = Vec::new();
        for entry in packages {
            let Some((reference, scope)) = split_flatpak_package(entry) else {
                continue;
            };
            match scope {
                "system" => system.push(reference.to_string()),
                "user" => user.push(reference.to_string()),
                _ => {}
            }
        }
        let mut cmds = Vec::new();
        if !system.is_empty() {
            let mut args = vec![
                "uninstall".to_string(),
                "-y".to_string(),
                "--noninteractive".to_string(),
                "--system".to_string(),
            ];
            args.extend(system);
            cmds.push(Cmd::new("flatpak", &args, true));
        }
        if !user.is_empty() {
            let mut args = vec![
                "uninstall".to_string(),
                "-y".to_string(),
                "--noninteractive".to_string(),
                "--user".to_string(),
            ];
            args.extend(user);
            cmds.push(Cmd::new("flatpak", &args, false));
        }
        cmds
    }

    /// The runtimes nothing needs, chosen by Flatpak itself.
    ///
    /// Comparing the runtimes with the runtimes the installed applications
    /// name directly is wrong: extensions, locales and SDKs are named by the
    /// runtimes, not by the applications, and a runtime can depend on another
    /// one. Flatpak owns that graph, so the plan asks it with `--unused` and
    /// names no package: the command is exact even when the list cannot be.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        Ok(CleanupPlan {
            commands: self
                .cleanup_actions(&[])
                .iter()
                .map(|command| command.display_full())
                .collect(),
            packages: Vec::new(),
            complete: true,
        })
    }

    fn cleanup_actions(&self, _packages: &[String]) -> Vec<Cmd> {
        let out = match capture("flatpak", &["list", "--columns=installation"]) {
            Ok(out) => out,
            // No list means no proof of an installation: the system scope is
            // the one every Flatpak machine has.
            Err(_) => return vec![unused_command(true)],
        };
        let mut scopes: Vec<&str> = Vec::new();
        for line in out.lines() {
            let scope = line.trim();
            if !scope.is_empty() && !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }
        let mut cmds = Vec::new();
        for scope in scopes {
            match scope {
                "system" => cmds.push(unused_command(true)),
                "user" => cmds.push(unused_command(false)),
                _ => {}
            }
        }
        if cmds.is_empty() {
            cmds.push(unused_command(true));
        }
        cmds
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::AppData
    }

    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        let mut lines = vec![pkg.name.clone()];
        if opts.purge {
            lines.push(format!("the settings and data of {}", pkg.name));
        }
        if opts.deps {
            lines.push("the runtimes that nothing needs any more".to_string());
        }
        Ok(lines)
    }
}

/// The one command that asks Flatpak to remove the runtimes nothing needs.
fn unused_command(system: bool) -> Cmd {
    let mut args = vec![
        "uninstall".to_string(),
        "--unused".to_string(),
        "-y".to_string(),
        "--noninteractive".to_string(),
    ];
    args.push(if system { "--system" } else { "--user" }.to_string());
    Cmd::new("flatpak", &args, system)
}

/// XDG runtime directory, if the session provides one.
pub fn xdg_runtime_dir() -> String {
    std::env::var("XDG_RUNTIME_DIR").unwrap_or_default()
}

/// The size flatpak prints (`30.5 MB`) in KiB.
///
/// Flatpak prints the units of the decimal system, with a space between the
/// number and the unit, and `-` when it does not know. A size that is not
/// read is zero, which the interface draws as an unknown size and never as a
/// wrong one.
fn size_kb(text: &str) -> u64 {
    let text = text.trim();
    if text.is_empty() || text == "-" {
        return 0;
    }
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(text.len());
    let number: f64 = text[..split].replace(',', ".").parse().unwrap_or(0.0);
    let unit = text[split..].trim().to_ascii_lowercase();
    let bytes = match unit.as_str() {
        "" | "b" | "bytes" => number,
        "kb" => number * 1_000.0,
        "mb" => number * 1_000_000.0,
        "gb" => number * 1_000_000_000.0,
        "tb" => number * 1_000_000_000_000.0,
        "kib" => number * 1024.0,
        "mib" => number * 1024.0 * 1024.0,
        "gib" => number * 1024.0 * 1024.0 * 1024.0,
        "tib" => number * 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 0.0,
    };
    (bytes / 1024.0).round() as u64
}

/// Split the `reference (scope)` line that [`CleanupPlan`] shows.
fn split_flatpak_package(entry: &str) -> Option<(&str, &str)> {
    let entry = entry.trim();
    let (reference, scope) = entry.rsplit_once(" (")?;
    let scope = scope.strip_suffix(')')?;
    if reference.is_empty() || scope.is_empty() {
        return None;
    }
    Some((reference, scope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_flatpak_is_read_in_kib() {
        assert_eq!(size_kb("30.5 MB"), 29785);
        assert_eq!(size_kb("1.4 MB"), 1367);
        assert_eq!(size_kb("1024 bytes"), 1);
        assert_eq!(size_kb("-"), 0);
        assert_eq!(size_kb(""), 0);
    }

    #[test]
    fn the_cleanup_settings_reach_the_flatpak_command() {
        let mut package = Package::new("flatpak", "org.example.App");
        package.meta = Some("user".to_string());

        let plain = FlatpakBackend.remove_cmds(&package, RemoveOpts::default());
        assert!(!plain[0].args.iter().any(|arg| arg == "--delete-data"));
        assert!(!plain
            .iter()
            .any(|cmd| cmd.args.iter().any(|arg| arg == "--unused")));

        let full = FlatpakBackend.remove_cmds(
            &package,
            RemoveOpts {
                purge: true,
                deps: true,
                assume_yes: true,
            },
        );
        // The application data is moved to the trash by the caller, as the
        // user, so that a system installation removed by root still reaches
        // the home of the user who asked.
        assert!(!full[0].args.iter().any(|arg| arg == "--delete-data"));
        assert!(full
            .iter()
            .any(|cmd| cmd.args.iter().any(|arg| arg == "--unused")));
    }

    #[test]
    fn many_applications_are_one_transaction() {
        let mut first = Package::new("flatpak", "org.example.One");
        first.meta = Some("system".to_string());
        let mut second = Package::new("flatpak", "org.example.Two");
        second.meta = Some("system".to_string());
        let packages = vec![first, second];

        let cmds = FlatpakBackend
            .removal_cmds(
                &packages,
                RemoveOpts {
                    purge: false,
                    deps: true,
                    assume_yes: true,
                },
            )
            .unwrap();

        assert_eq!(cmds.len(), 2);
        assert!(cmds[0].args.iter().any(|arg| arg == "org.example.One"));
        assert!(cmds[0].args.iter().any(|arg| arg == "org.example.Two"));
        assert_eq!(
            cmds.iter()
                .filter(|cmd| cmd.args.iter().any(|arg| arg == "--unused"))
                .count(),
            1
        );
    }

    #[test]
    fn the_unused_runtimes_are_cleanup_not_dependents() {
        let mut package = Package::new("flatpak", "org.example.App");
        package.meta = Some("system".to_string());

        let preview = FlatpakBackend
            .removal_preview(
                &[package],
                RemoveOpts {
                    purge: false,
                    deps: true,
                    assume_yes: true,
                },
            )
            .unwrap();

        assert!(preview.affected.is_empty());
        assert_eq!(preview.cleanup.len(), 1);
    }

    #[test]
    fn a_chosen_cleanup_names_the_runtime_and_its_scope() {
        let chosen = [
            "org.freedesktop.Platform/x86_64/24.08 (system)".to_string(),
            "org.example.Runtime/x86_64/1.0 (user)".to_string(),
            "org.example.Kept/x86_64/1.0 (user)".to_string(),
        ];
        let commands = FlatpakBackend.cleanup_cmds_for(&chosen[..2]);
        assert_eq!(commands.len(), 2);

        assert!(commands[0].args.contains(&"--system".to_string()));
        assert!(commands[0]
            .args
            .contains(&"org.freedesktop.Platform/x86_64/24.08".to_string()));
        assert!(!commands[0]
            .args
            .contains(&"org.example.Kept/x86_64/1.0".to_string()));

        assert!(commands[1].args.contains(&"--user".to_string()));
        assert!(commands[1]
            .args
            .contains(&"org.example.Runtime/x86_64/1.0".to_string()));
        assert!(!commands.iter().any(|cmd| cmd
            .args
            .iter()
            .any(|arg| arg == "org.example.Kept/x86_64/1.0")));
    }

    #[test]
    fn a_scope_is_read_from_the_end_of_the_line() {
        assert_eq!(
            split_flatpak_package("org.example.App/x86_64/1.0 (system)"),
            Some(("org.example.App/x86_64/1.0", "system"))
        );
        assert_eq!(split_flatpak_package("no scope"), None);
        assert_eq!(
            split_flatpak_package("org.example.App (unknown)"),
            Some(("org.example.App", "unknown"))
        );
    }

    /// The same application id installed in two places is two rows. The
    /// scope travels with the row all the way to the removal command.
    #[test]
    fn a_system_and_a_user_installation_are_two_rows() {
        let out = "\
org.example.App\t1.0\tAn example\tmachine\tflathub\tsystem\t10.0 MB
org.example.App\t1.0\tAn example\tuser\tsideload\tuser\t10.0 MB
";
        let packages = parse_columns(out);

        assert_eq!(packages.len(), 2);
        assert_ne!(packages[0].identity(), packages[1].identity());
        let system = packages
            .iter()
            .find(|pkg| pkg.meta.as_deref() == Some("system"))
            .expect("the system copy");
        let user = packages
            .iter()
            .find(|pkg| pkg.meta.as_deref() == Some("user"))
            .expect("the user copy");

        let system_cmd = FlatpakBackend.remove_cmds(system, RemoveOpts::default());
        assert!(system_cmd[0].args.iter().any(|arg| arg == "--system"));
        assert!(system_cmd[0].needs_root);
        let user_cmd = FlatpakBackend.remove_cmds(user, RemoveOpts::default());
        assert!(user_cmd[0].args.iter().any(|arg| arg == "--user"));
        assert!(!user_cmd[0].needs_root);
    }
}

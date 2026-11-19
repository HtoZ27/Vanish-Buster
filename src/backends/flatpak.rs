//! Flatpak backend.

use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture, which, Cmd};

use super::{Backend, RemovalPreview};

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
            for line in out.lines() {
                let f: Vec<&str> = line.split('\t').map(|s| s.trim()).collect();
                if f.is_empty() || f[0].is_empty() {
                    continue;
                }
                let mut pkg = Package::new("flatpak", f[0]);
                pkg.version = f.get(1).copied().unwrap_or("").to_string();
                pkg.description = f.get(2).copied().unwrap_or("").to_string();
                pkg.origin = f.get(4).copied().unwrap_or("").to_string();
                let scope = f.get(5).copied().unwrap_or("system").to_string();
                pkg.meta = Some(scope.clone());
                // The place the application takes, as flatpak tells it.
                pkg.size_kb = f.get(6).map(|size| size_kb(size)).unwrap_or(0);
                packages.push(pkg);
            }
            if !packages.is_empty() {
                packages.sort_by(|a, b| a.name.cmp(&b.name));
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
            if f.len() > 5 {
                pkg.origin = f[4].to_string();
                pkg.meta = Some(f[5].to_string());
            }
            packages.push(pkg);
        }
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        // The installation scope decides whether root is needed: a user
        // installation is removed by the user, a system one by the admin.
        let scope = pkg.meta.clone().unwrap_or_else(|| "system".to_string());
        let (flag, needs_root) = if scope == "user" {
            ("--user", false)
        } else {
            ("--system", true)
        };
        let mut args: Vec<&str> = vec!["uninstall", "-y", "--noninteractive", flag];
        if opts.purge {
            // The settings and the data of the application go with it.
            args.push("--delete-data");
        }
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

        // A system installation removed with pkexec runs as root: the
        // `--delete-data` of flatpak then looks at the home of root, not at
        // the home of the user who asked. The data of the user is removed
        // here, as the user, and only when the settings were chosen.
        if opts.purge {
            for dir in crate::leftovers::user_data_dirs(pkg) {
                let path = dir.to_string_lossy().to_string();
                cmds.push(Cmd::new("rm", &["-rf", "--", path.as_str()], false));
            }
        }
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
        let mut cmds = Vec::new();
        for scope in ["system", "user"] {
            let names: Vec<&str> = packages
                .iter()
                .filter(|pkg| pkg.meta.as_deref().unwrap_or("system") == scope)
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
            if opts.purge {
                args.push("--delete-data");
            }
            args.extend(names);
            let mut cmd = Cmd::new("flatpak", &args, needs_root);
            if needs_root {
                cmd = cmd.with_env("XDG_RUNTIME_DIR", &xdg_runtime_dir());
            }
            cmds.push(cmd);

            if opts.deps {
                let args: Vec<&str> =
                    vec!["uninstall", "--unused", "-y", "--noninteractive", flag];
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
            cleanup,
            complete: true,
        })
    }

    fn cleanup_cmds(&self) -> Vec<Cmd> {
        vec![Cmd::new(
            "flatpak",
            &["uninstall", "--unused", "-y", "--noninteractive"],
            true,
        )]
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
        assert!(full[0].args.iter().any(|arg| arg == "--delete-data"));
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
}

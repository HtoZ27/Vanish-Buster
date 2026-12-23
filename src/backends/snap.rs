//! Snap backend.

use crate::backends::RemovalPreview;
use crate::pkg::{Package, RemoveOpts};
use crate::proc::{capture_timeout, which, Cmd};
use crate::safety;

use super::Backend;

/// Read the output of `snap list`.
///
/// The parser is kept apart from the command so a fixture can show that a
/// snap and one of its parallel instances stay two installations.
pub fn parse_list(out: &str) -> Vec<Package> {
    let mut packages = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // The header is "Name Version Rev Tracking Publisher Notes". A
        // warning line before it must not hide the rows below it.
        if line.starts_with("Name") && line.contains("Version") {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let name = f[0];
        if name == "No" || !valid_snap_name(name) {
            continue;
        }
        let mut pkg = Package::new("snap", name);
        pkg.version = f[1].to_string();
        pkg.origin = f.get(4).copied().unwrap_or("").to_string();
        // The file snap keeps on the disk carries the size of the package,
        // compressed as it was installed.
        pkg.size_kb = f.get(2).map(|rev| snap_size_kb(name, rev)).unwrap_or(0);

        if let Some((protection, reason)) = safety::protection_of("snap", name) {
            pkg.protection = Some(protection);
            pkg.protected_reason = Some(reason);
        }
        packages.push(pkg);
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Snap backend.
pub struct SnapBackend;

/// One command removes every chosen snap.
///
/// Snap has no per-package transaction of the kind dnf or apt has: `snap
/// remove` takes several names and removes all of them. `--purge` suppresses
/// the automatic snapshot that snap would otherwise keep; the revisions and
/// the data of the snap are removed either way, so the interface does not
/// offer a purge checkbox for this backend.
fn remove_cmds_for(packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    let mut args: Vec<String> = vec!["remove".to_string()];
    if opts.purge {
        args.push("--purge".to_string());
    }
    for package in packages {
        args.push(package.removal_spec().to_string());
    }
    vec![Cmd::new("snap", &args, true)]
}

impl Backend for SnapBackend {
    fn id(&self) -> &'static str {
        "snap"
    }

    fn label(&self) -> &'static str {
        "SNAP (canonical packages)"
    }

    fn available(&self) -> bool {
        which("snap").is_some()
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        // `snap list` talks to snapd and waits for it when the socket is
        // absent or the daemon is still starting; without a limit that
        // wait is unbounded and the whole list never finishes loading.
        Ok(parse_list(&capture_timeout(
            "snap",
            &["list"],
            std::time::Duration::from_secs(30),
        )?))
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

    /// Snap has no dry-run.
    ///
    /// The command is exact, but the list of what snapd also deletes (all
    /// revisions and the data of the snap) cannot be resolved without doing
    /// it. The preview is therefore marked incomplete instead of claiming
    /// that nothing else changes.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        Ok(RemovalPreview {
            commands: remove_cmds_for(packages, opts)
                .iter()
                .map(|command| command.display_full())
                .collect(),
            affected: packages
                .iter()
                .map(|package| package.name.clone())
                .collect(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: false,
        })
    }

    fn simulate(&self, pkg: &Package, _opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(vec![pkg.name.clone()])
    }

    /// `snap remove` always deletes the revisions and the data of the snap;
    /// `--purge` only suppresses the automatic snapshot. A checkbox that
    /// promises to delete settings and data would describe the default as an
    /// option, so this backend does not offer one.
    fn supports_purge(&self) -> bool {
        false
    }

    /// Snap removes all revisions and the data of a snap by itself: the home
    /// folders are not moved a second time.
    fn handles_home_data(&self) -> bool {
        true
    }

    fn purge_scope(&self) -> super::PurgeScope {
        super::PurgeScope::Snap
    }

    /// Snap has no autoremove and no dependency cleanup.
    fn supports_clean_deps(&self) -> bool {
        false
    }
}

fn valid_snap_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The size of the snap file of a package, in KiB.
fn snap_size_kb(name: &str, revision: &str) -> u64 {
    let path = format!("/var/lib/snapd/snaps/{name}_{revision}.snap");
    std::fs::metadata(path)
        .map(|meta| meta.len() / 1024)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removal_of_one_snap_is_the_plain_command() {
        let package = Package::new("snap", "firefox");

        let plain = SnapBackend.remove_cmds(&package, RemoveOpts::default());
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].program, "snap");
        assert_eq!(plain[0].args, vec!["remove", "firefox"]);

        let purge = SnapBackend.remove_cmds(
            &package,
            RemoveOpts {
                purge: true,
                ..RemoveOpts::default()
            },
        );
        assert_eq!(purge[0].args, vec!["remove", "--purge", "firefox"]);
    }

    #[test]
    fn every_chosen_snap_is_removed_by_one_command() {
        let packages = vec![Package::new("snap", "firefox"), Package::new("snap", "vlc")];
        let commands = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].args, vec!["remove", "firefox", "vlc"]);
    }

    #[test]
    fn the_snap_preview_is_marked_incomplete() {
        let packages = vec![Package::new("snap", "firefox")];
        let preview = SnapBackend
            .removal_preview(&packages, RemoveOpts::default())
            .unwrap();
        assert!(!preview.complete);
        assert_eq!(preview.affected, vec!["firefox".to_string()]);
        assert!(preview.cleanup.is_empty());
    }

    #[test]
    fn snap_offers_no_purge_checkbox_and_no_dependency_cleanup() {
        assert!(!SnapBackend.supports_purge());
        assert!(!SnapBackend.supports_clean_deps());
    }

    #[test]
    fn the_header_and_warning_lines_of_snap_list_are_not_packages() {
        let out = "\
warning: a refresh is in progress
Name    Version  Rev   Tracking       Publisher   Notes
firefox 128.0    4500  latest/stable  mozilla**   -
";
        let names: Vec<String> = parse_list(out).iter().map(|pkg| pkg.name.clone()).collect();
        assert_eq!(names, vec!["firefox".to_string()]);
    }

    /// A parallel instance carries a suffix in its name. It is a separate
    /// installation and one command names both.
    #[test]
    fn parallel_instances_are_separate_installations() {
        let out = "\
Name            Version  Rev  Tracking       Publisher  Notes
firefox         128.0    1    latest/stable  mozilla**  -
firefox_beta    129.0    2    latest/edge    mozilla**  -
";
        let packages = parse_list(out);
        assert_eq!(packages.len(), 2);
        assert_ne!(packages[0].identity(), packages[1].identity());

        let names: Vec<String> = packages.iter().map(|pkg| pkg.name.clone()).collect();
        assert!(names.contains(&"firefox".to_string()));
        assert!(names.contains(&"firefox_beta".to_string()));

        let commands = remove_cmds_for(&packages, RemoveOpts::default());
        assert_eq!(commands.len(), 1);
        assert!(commands[0].args.iter().any(|arg| arg == "firefox"));
        assert!(commands[0].args.iter().any(|arg| arg == "firefox_beta"));
    }
}

//! Backend registry: one module per package ecosystem.

pub mod apk;
pub mod appimage;
pub mod apt;
pub mod flatpak;
pub mod manual;
pub mod pacman;
pub mod rpm;
pub mod rpmdb;
pub mod snap;
pub mod zypper;

use crate::pkg::{Package, RemoveOpts};
use crate::proc::Cmd;
use crate::safety;

/// What a removal would do, before anything runs.
///
/// The package manager is asked, not trusted: `commands` is what would run,
/// `affected` is every package this program names in the removal, and
/// `cleanup` is the part of it that is removed because the chosen package
/// leaves it unused.
///
/// A package that merely depends on the chosen one is never listed: it is a
/// different program, not a dependency of the choice. The package manager
/// takes care of whatever it needs to take; the preview names only what the
/// user asked for and the dependencies that belong to it.
#[derive(Clone, Debug)]
pub struct RemovalPreview {
    /// The commands as they would be typed in a terminal.
    pub commands: Vec<String>,
    /// Every package this program asks the package manager to remove.
    pub affected: Vec<String>,
    /// Packages that are cleaned because the removal leaves them unused.
    pub cleanup: Vec<String>,
    /// False when the package manager cannot say exactly what else changes.
    ///
    /// A backend that cannot answer must not let the interface promise that
    /// nothing else will be touched.
    pub complete: bool,
}

impl Default for RemovalPreview {
    fn default() -> Self {
        RemovalPreview {
            commands: Vec::new(),
            affected: Vec::new(),
            cleanup: Vec::new(),
            complete: true,
        }
    }
}

/// A package ecosystem that can be listed and uninstalled.
///
/// The trait is `Send` so that a backend can be used from a worker thread:
/// the graphical interface lists the packages in the background.
pub trait Backend: Send {
    /// Stable identifier, used by `--backend`.
    fn id(&self) -> &'static str;
    /// Human readable name shown in the UI.
    fn label(&self) -> &'static str;
    /// Whether the ecosystem tools exist on this machine.
    fn available(&self) -> bool;
    /// List every installed package of this ecosystem.
    fn list(&self) -> Result<Vec<Package>, String>;
    /// Commands that remove the package. Executed in order.
    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd>;
    /// Commands that remove orphaned / unused packages, when supported.
    fn cleanup_cmds(&self) -> Vec<Cmd> {
        Vec::new()
    }
    /// Confirm that the packages are really gone after the commands ran.
    ///
    /// Almost every package manager exits with a failing status when it
    /// refuses a removal. apk prints a warning, leaves the package in place
    /// and still exits 0, so it overrides this check instead of letting the
    /// interface report a removal that did not happen.
    fn verify_removal(&self, _packages: &[Package]) -> Result<(), String> {
        Ok(())
    }
    /// Whether this backend has a meaningful "purge settings" option.
    ///
    /// dnf, yum, zypper and snap do not: a package manager that owns only
    /// the files it installed must not be offered a checkbox that claims to
    /// delete user data it never owned.
    fn supports_purge(&self) -> bool {
        true
    }
    /// Whether this backend can clean dependencies that become unused.
    fn supports_clean_deps(&self) -> bool {
        true
    }
    /// Preview of what a removal would affect, for the confirmation screen.
    fn simulate(&self, _pkg: &Package, _opts: RemoveOpts) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    /// Preview of what removing several packages at once would affect.
    ///
    /// A package manager that can answer in one call overrides this: asking
    /// it once for every package turns a confirmation of many packages into
    /// a long wait. The default keeps the same answer, one package at a time.
    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        let mut affected: Vec<String> = Vec::new();
        for package in packages {
            for name in self.simulate(package, opts)? {
                if !affected.contains(&name) {
                    affected.push(name);
                }
            }
        }
        Ok(affected)
    }
    /// Preview of the removal of several packages, as one transaction.
    ///
    /// The default asks the simulator what would go and shows the commands of
    /// each package. A backend that can prove more overrides it.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let affected = self.simulate_many(packages, opts)?;
        // The commands of every package, in the order of the packages, one
        // command of each at a time. The first command of a package is the
        // removal of the package itself; its helpers (the menu entry, the
        // settings) follow. So every chosen package is named near the top of
        // the confirmation, even when a package has several commands.
        let lists: Vec<Vec<String>> = packages
            .iter()
            .map(|package| {
                self.remove_cmds(package, opts)
                    .iter()
                    .map(|command| command.display_full())
                    .collect()
            })
            .collect();
        let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
        let mut commands = Vec::new();
        for i in 0..longest {
            for list in &lists {
                if let Some(command) = list.get(i) {
                    commands.push(command.clone());
                }
            }
        }
        Ok(RemovalPreview {
            commands,
            affected,
            cleanup: Vec::new(),
            complete: true,
        })
    }
    /// The commands that really remove the packages.
    ///
    /// This runs in the worker thread just before the commands. A backend
    /// that has to check something again before removing overrides it; the
    /// default is the commands of every package.
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        let mut cmds = Vec::new();
        for package in packages {
            cmds.extend(self.remove_cmds(package, opts));
        }
        Ok(cmds)
    }
}

/// Every backend, in display order.
pub fn all() -> Vec<Box<dyn Backend>> {
    vec![
        Box::new(apt::AptBackend),
        Box::new(rpm::DnfBackend),
        Box::new(rpm::YumBackend),
        Box::new(pacman::PacmanBackend),
        Box::new(zypper::ZypperBackend),
        Box::new(apk::ApkBackend),
        Box::new(flatpak::FlatpakBackend),
        Box::new(snap::SnapBackend),
        Box::new(appimage::AppImageBackend),
        Box::new(manual::ManualBackend),
    ]
}

/// Only the backends usable on this machine.
pub fn detected() -> Vec<Box<dyn Backend>> {
    all().into_iter().filter(|b| b.available()).collect()
}

/// Check every package of a removal against the safety rules.
///
/// The check lives here, not in the UI, so that no caller — even a
/// hand-crafted one — can remove a system-critical package.
fn check_removal(backend: &dyn Backend, packages: &[Package]) -> Result<(), String> {
    if packages.is_empty() {
        return Err("no package to remove".to_string());
    }
    for pkg in packages {
        safety::validate_package_name(&pkg.name)?;
        if let Some(reason) = safety::protection_reason(backend.id(), &pkg.name) {
            return Err(format!("refusing to remove {reason}"));
        }
    }
    Ok(())
}

/// The commands of a checked removal, or a message that says why it cannot
/// run.
fn checked_removal_cmds(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<Vec<Cmd>, String> {
    check_removal(backend, packages)?;
    let cmds = backend.removal_cmds(packages, opts)?;
    if cmds.is_empty() {
        let names: Vec<&str> = packages.iter().map(|pkg| pkg.name.as_str()).collect();
        return Err(format!("no removal command for '{}'", names.join(", ")));
    }
    Ok(cmds)
}

/// Execute a removal, re-checking the safety rules first.
pub fn execute_removal(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<(), String> {
    for cmd in checked_removal_cmds(backend, packages, opts)? {
        cmd.run()?;
    }
    backend.verify_removal(packages)
}

/// Execute a removal and return what the package manager printed.
///
/// Same safety checks as [`execute_removal`]; the difference is that the
/// output is collected instead of going to the terminal, for the graphical
/// interface.
pub fn execute_removal_captured(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<String, String> {
    let mut log = String::new();
    for cmd in checked_removal_cmds(backend, packages, opts)? {
        let out = cmd.run_captured()?;
        if !out.is_empty() {
            if !log.is_empty() {
                log.push('\n');
            }
            log.push_str(&out);
        }
    }
    backend.verify_removal(packages)?;
    Ok(log)
}

/// Execute a removal, following it line by line.
///
/// Same safety checks as [`execute_removal`]. The difference is that every
/// line the package manager prints is given to `on_line` as it comes, so the
/// graphical interface can show a progress bar that moves with the phases of
/// the removal and time them.
pub fn execute_removal_streaming<F>(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
    mut on_line: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    for cmd in checked_removal_cmds(backend, packages, opts)? {
        cmd.run_streaming(&mut on_line)?;
    }
    backend.verify_removal(packages)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A manager that exits 0 but keeps the package, like apk does when
    /// another package depends on it.
    struct SilentRefusal;

    impl Backend for SilentRefusal {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn label(&self) -> &'static str {
            "Fake"
        }

        fn available(&self) -> bool {
            true
        }

        fn list(&self) -> Result<Vec<Package>, String> {
            Ok(Vec::new())
        }

        fn remove_cmds(&self, _pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
            vec![Cmd::new("true", &[] as &[&str], false)]
        }

        fn verify_removal(&self, _packages: &[Package]) -> Result<(), String> {
            Err("the package manager kept it".to_string())
        }
    }

    #[test]
    fn a_silent_refusal_is_not_reported_as_a_removal() {
        let packages = vec![Package::new("fake", "example")];
        let opts = RemoveOpts::default();

        assert!(execute_removal(&SilentRefusal, &packages, opts).is_err());
        assert!(execute_removal_captured(&SilentRefusal, &packages, opts).is_err());
        assert!(execute_removal_streaming(&SilentRefusal, &packages, opts, |_| {}).is_err());
    }
}

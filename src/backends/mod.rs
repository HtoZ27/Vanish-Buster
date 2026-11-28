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

use crate::lock::RemovalLock;
use crate::pkg::{Package, RemoveOpts};
use crate::proc::Cmd;
use crate::safety;

/// What a removal would do, before anything runs.
///
/// The package manager is asked, not trusted: `commands` is what would run,
/// `affected` is every extra this program names in the removal, and `cleanup`
/// is the part of it that is removed because the chosen package leaves it
/// unused.
///
/// A package that merely depends on the chosen one is never listed as a
/// dependency: it is a different program, not a dependency of the choice.
/// Such a program is a *dependent*: removing the chosen package would take it
/// too. A removal with a dependent is refused, because the user did not
/// choose it. The only way to remove it is to choose it as well.
#[derive(Clone, Debug)]
pub struct RemovalPreview {
    /// The commands as they would be typed in a terminal.
    pub commands: Vec<String>,
    /// Every extra this program asks the package manager to remove.
    pub affected: Vec<String>,
    /// Installed programs that would go only because they depend on the
    /// chosen packages. Any of these refuses the removal.
    pub dependents: Vec<String>,
    /// Programs that stay installed because the user chose to remove only
    /// the selected program and what it provides. They may stop working: the
    /// interface names them and says so before anything runs.
    pub kept_broken: Vec<String>,
    /// Packages that are cleaned because the removal leaves them unused.
    pub cleanup: Vec<String>,
    /// Files and folders of the user that are moved to the trash.
    pub paths: Vec<String>,
    /// False when the package manager cannot say exactly what else changes.
    ///
    /// A backend that cannot answer must not let the interface promise that
    /// nothing else will be touched.
    pub complete: bool,
}

impl RemovalPreview {
    /// True when the removal would take a program the user did not choose.
    ///
    /// The interface refuses such a removal and names the dependents. The
    /// backend refuses it again just before running, so no caller can slip
    /// past the check.
    pub fn blocked(&self) -> bool {
        !self.dependents.is_empty()
    }
}

impl Default for RemovalPreview {
    fn default() -> Self {
        RemovalPreview {
            commands: Vec::new(),
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: true,
        }
    }
}

/// What the purge option of a backend really removes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PurgeScope {
    /// The configuration files of the package manager and the data of the
    /// user in the home.
    ConfigAndHome,
    /// Only the data of the user in the home: the package manager has no
    /// purge step of its own.
    Home,
    /// The settings flatpak keeps for the application.
    AppData,
    /// All revisions and the data of the snap; the option only skips the
    /// automatic snapshot.
    Snap,
}

/// What a cleanup would remove, before anything runs.
///
/// `packages` is the exact list the backend read from the package manager.
/// The interface shows it and keeps it: when the list has changed by the time
/// the cleanup runs, nothing is removed and the question is asked again.
#[derive(Clone, Debug, Default)]
pub struct CleanupPlan {
    /// The commands as they would be typed in a terminal.
    pub commands: Vec<String>,
    /// The packages the cleanup would remove.
    pub packages: Vec<String>,
    /// False when the backend can only describe the cleanup, not name every
    /// package it takes.
    pub complete: bool,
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
    /// Commands that remove exactly the chosen packages of a cleanup.
    ///
    /// The interface lists the packages of [`Backend::cleanup_plan`] and lets
    /// the user keep any of them. A backend that can remove a subset overrides
    /// this; the empty answer means that the backend can only run its whole
    /// cleanup, and the interface then offers no choice.
    fn cleanup_cmds_for(&self, _packages: &[String]) -> Vec<Cmd> {
        Vec::new()
    }
    /// The commands that run a cleanup the backend alone knows how to choose.
    ///
    /// Most backends remove exactly the packages named in the plan. Flatpak
    /// cannot name the runtimes `--unused` will take, so it overrides this
    /// with the command that asks Flatpak itself, and the plan names no
    /// package at all.
    fn cleanup_actions(&self, packages: &[String]) -> Vec<Cmd> {
        self.cleanup_cmds_for(packages)
    }
    /// What the cleanup would remove, for the confirmation.
    ///
    /// A backend that can name the packages overrides this. The default
    /// describes the commands and says that it cannot name what they take;
    /// the interface refuses a cleanup that cannot be shown.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let cmds = self.cleanup_cmds();
        if cmds.is_empty() {
            return Ok(CleanupPlan {
                complete: true,
                ..CleanupPlan::default()
            });
        }
        Ok(CleanupPlan {
            commands: cmds.iter().map(|cmd| cmd.display_full()).collect(),
            packages: Vec::new(),
            complete: false,
        })
    }
    /// Confirm that the packages are really gone after the commands ran.
    ///
    /// The default reads the installed set again and fails closed: a package
    /// that the manager still reports is a removal that did not happen. apk
    /// keeps a targeted query because it exits 0 when it keeps a package.
    fn verify_removal(&self, packages: &[Package]) -> Result<(), String> {
        let installed = self.list().map_err(|e| {
            format!(
                "the removal could not be confirmed because the installed set could not be read again: {e}"
            )
        })?;
        let kept: Vec<String> = packages
            .iter()
            .filter(|package| {
                installed
                    .iter()
                    .any(|candidate| candidate.same_installation(package))
            })
            .map(|package| package.label())
            .collect();
        if kept.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the package manager still reports these packages as installed: {}",
                kept.join(", ")
            ))
        }
    }
    /// Whether this backend has a meaningful "purge settings" option.
    ///
    /// dnf, yum, zypper and snap do not: a package manager that owns only
    /// the files it installed must not be offered a checkbox that claims to
    /// delete user data it never owned.
    fn supports_purge(&self) -> bool {
        true
    }
    /// What the purge option really removes, for the text of the
    /// confirmation and of the command line.
    fn purge_scope(&self) -> PurgeScope {
        PurgeScope::ConfigAndHome
    }
    /// True when the backend removes the data of the user by itself.
    ///
    /// Snap does: `snap remove` deletes the revisions and the data. Every
    /// other backend leaves those folders to this program, which moves them
    /// to the trash.
    fn handles_home_data(&self) -> bool {
        false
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
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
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
        if let Some(reason) =
            safety::protection_reason_versioned(backend.id(), &pkg.name, &pkg.version)
        {
            return Err(format!("refusing to remove {reason}"));
        }
    }
    Ok(())
}

/// Refuse a removal before any command is prepared or run.
///
/// This is the rule both interfaces use: the window marks the same packages
/// as protected when it lists them, and this check runs again in the engine
/// after the question was answered, whatever `--yes` said.
pub fn validate_removal(backend: &dyn Backend, packages: &[Package]) -> Result<(), String> {
    check_removal(backend, packages)
}

/// The message of a removal that would take programs the user did not choose.
///
/// The package manager cannot remove a package that another installed
/// program needs without removing that program too. The removal is refused
/// instead of silently taking the other program; the user can choose it as
/// well if that is really wanted.
#[allow(dead_code)] // still used by the unit test of the refusal message
pub(crate) fn dependents_refusal(requested: &[Package], dependents: &[String]) -> String {
    let chosen: Vec<&str> = requested
        .iter()
        .map(|package| package.name.as_str())
        .collect();
    format!(
        "removing {} would also remove these installed programs, which need it: {}. Nothing was removed; select those programs too if you really want to remove them",
        chosen.join(", "),
        dependents.join(", ")
    )
}

/// The commands that move the home data of the packages to the trash.
///
/// Only the folders the backend leaves behind are taken: a backend that
/// removes the data itself (snap) returns nothing. A path that another
/// package manager already reported is moved once.
fn home_data_cmds(backend: &dyn Backend, packages: &[Package], opts: RemoveOpts) -> Vec<Cmd> {
    if !opts.purge || backend.handles_home_data() {
        return Vec::new();
    }
    let mut cmds: Vec<Cmd> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for package in packages {
        for dir in crate::leftovers::user_data_dirs(package) {
            let path = dir.to_string_lossy().to_string();
            if seen.contains(&path) {
                continue;
            }
            seen.push(path.clone());
            cmds.push(Cmd::to_trash(&path));
        }
    }
    cmds
}

/// The frames of a removal: the package manager's commands, then the move of
/// the user data to the trash.
fn all_removal_cmds(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<Vec<Cmd>, String> {
    check_removal(backend, packages)?;
    let mut cmds = backend.removal_cmds(packages, opts)?;
    if opts.purge && !backend.handles_home_data() {
        // The program must be closed before its folder is moved: the check
        // runs here, in the worker, after the question was answered and just
        // before anything is touched.
        for package in packages {
            crate::leftovers::check_user_data(package)?;
        }
    }
    cmds.extend(home_data_cmds(backend, packages, opts));
    if cmds.is_empty() {
        let names: Vec<&str> = packages.iter().map(|pkg| pkg.name.as_str()).collect();
        return Err(format!("no removal command for '{}'", names.join(", ")));
    }
    Ok(cmds)
}

/// The preview of a removal, including the home data that will be moved.
///
/// Every caller that draws the confirmation uses this: a path that is not in
/// the preview is a path the user did not agree to lose.
pub fn preview_with_data(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<RemovalPreview, String> {
    let mut preview = backend.removal_preview(packages, opts)?;
    if opts.purge && !backend.handles_home_data() {
        let mut seen: Vec<String> = Vec::new();
        for package in packages {
            for dir in crate::leftovers::user_data_dirs(package) {
                let path = dir.to_string_lossy().to_string();
                if seen.contains(&path) || preview.paths.contains(&path) {
                    continue;
                }
                seen.push(path.clone());
                preview.commands.push(Cmd::to_trash(&path).display_full());
                preview.paths.push(path);
            }
        }
    }
    Ok(preview)
}

/// The commands of a checked removal, or a message that says why it cannot
/// run.
fn checked_removal_cmds(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<Vec<Cmd>, String> {
    all_removal_cmds(backend, packages, opts)
}

/// The prefix of the error of a plan that changed while the question was
/// open. The interface can tell it apart from a package manager failure.
pub const PLAN_CHANGED: &str = "the removal plan changed";

/// Re-read the installed set and stop when a selected package is no longer
/// the installation the preview showed.
///
/// The question may stay open for minutes. A package can disappear, be
/// upgraded to another identity or be replaced by another installation in
/// that time; sending the old command then would remove something the user
/// never saw.
pub fn recheck_plan(backend: &dyn Backend, packages: &[Package]) -> Result<(), String> {
    let installed = backend
        .list()
        .map_err(|e| format!("{PLAN_CHANGED}: the installed set could not be read again: {e}"))?;
    let changed: Vec<String> = packages
        .iter()
        .filter(|package| {
            !installed
                .iter()
                .any(|candidate| candidate.identity() == package.identity())
        })
        .map(|package| package.label())
        .collect();
    if changed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{PLAN_CHANGED}: these packages are no longer installed as they were shown: {}. Nothing was removed; refresh the list and choose again",
            changed.join(", ")
        ))
    }
}

/// Execute a removal, re-checking the safety rules first.
pub fn execute_removal(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<(), String> {
    let lock = RemovalLock::acquire()?;
    execute_removal_locked(&lock, backend, packages, opts)
}

/// Execute a removal while a lock taken by the caller is held.
///
/// An interface that removes packages from several managers in one answer
/// takes the lock once around the whole loop, then calls this for each group.
/// The package manager never sees a gap in which another process could start
/// a second removal.
pub fn execute_removal_locked(
    _lock: &RemovalLock,
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<(), String> {
    recheck_plan(backend, packages)?;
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
    let _lock = RemovalLock::acquire()?;
    recheck_plan(backend, packages)?;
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
    on_line: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    let lock = RemovalLock::acquire()?;
    execute_removal_streaming_locked(&lock, backend, packages, opts, on_line)
}

/// Follow a removal line by line while a lock taken by the caller is held.
///
/// See [`execute_removal_locked`]: the interface takes the lock once for a
/// selection that spans several package managers.
pub fn execute_removal_streaming_locked<F>(
    _lock: &RemovalLock,
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
    mut on_line: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    recheck_plan(backend, packages)?;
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
            Ok(vec![Package::new("fake", "example")])
        }

        fn remove_cmds(&self, _pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
            vec![Cmd::new("true", &[] as &[&str], false)]
        }

        fn verify_removal(&self, _packages: &[Package]) -> Result<(), String> {
            Err("the package manager kept it".to_string())
        }
    }

    /// The removal tests share one lock file, so they run one after another.
    static REMOVAL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A backend whose installed set can change between the calls.
    struct ChangingBackend {
        rounds: std::sync::Mutex<Vec<Vec<Package>>>,
    }

    impl ChangingBackend {
        fn new(rounds: Vec<Vec<Package>>) -> Self {
            assert!(!rounds.is_empty());
            ChangingBackend {
                rounds: std::sync::Mutex::new(rounds),
            }
        }
    }

    impl Backend for ChangingBackend {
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
            let mut rounds = self.rounds.lock().unwrap();
            if rounds.len() > 1 {
                Ok(rounds.remove(0))
            } else {
                Ok(rounds[0].clone())
            }
        }

        fn remove_cmds(&self, _pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
            vec![Cmd::new("true", &[] as &[&str], false)]
        }
    }

    #[test]
    fn a_silent_refusal_is_not_reported_as_a_removal() {
        let _guard = REMOVAL_TEST_LOCK.lock().unwrap();
        let packages = vec![Package::new("fake", "example")];
        let opts = RemoveOpts::default();

        assert!(execute_removal(&SilentRefusal, &packages, opts).is_err());
        assert!(execute_removal_captured(&SilentRefusal, &packages, opts).is_err());
        assert!(execute_removal_streaming(&SilentRefusal, &packages, opts, |_| {}).is_err());
    }

    #[test]
    fn a_package_that_disappeared_stops_the_removal() {
        let _guard = REMOVAL_TEST_LOCK.lock().unwrap();
        let package = Package::new("fake", "example");
        let backend = ChangingBackend::new(vec![Vec::new()]);

        let error = execute_removal(
            &backend,
            std::slice::from_ref(&package),
            RemoveOpts::default(),
        )
        .expect_err("a missing package must stop the removal");
        assert!(error.contains(PLAN_CHANGED), "{error}");
        assert!(error.contains("example"), "{error}");
    }

    #[test]
    fn a_package_with_another_identity_stops_the_removal() {
        let _guard = REMOVAL_TEST_LOCK.lock().unwrap();
        let package = Package::new("fake", "example");
        let mut changed = Package::new("fake", "example");
        changed.path = Some("/somewhere/else".to_string());
        let backend = ChangingBackend::new(vec![vec![changed]]);

        let error = execute_removal(
            &backend,
            std::slice::from_ref(&package),
            RemoveOpts::default(),
        )
        .expect_err("another installation must stop the removal");
        assert!(error.contains(PLAN_CHANGED), "{error}");
    }

    #[test]
    fn the_default_verification_reports_a_package_that_is_still_installed() {
        let _guard = REMOVAL_TEST_LOCK.lock().unwrap();
        let package = Package::new("fake", "example");
        let backend = ChangingBackend::new(vec![vec![package.clone()], vec![package.clone()]]);

        let error = execute_removal(
            &backend,
            std::slice::from_ref(&package),
            RemoveOpts::default(),
        )
        .expect_err("a package that is still there is a failure");
        assert!(error.contains("still reports"), "{error}");
    }

    #[test]
    fn the_default_verification_accepts_a_package_that_is_gone() {
        let _guard = REMOVAL_TEST_LOCK.lock().unwrap();
        let package = Package::new("fake", "example");
        let backend = ChangingBackend::new(vec![vec![package.clone()], Vec::new()]);

        execute_removal(
            &backend,
            std::slice::from_ref(&package),
            RemoveOpts::default(),
        )
        .expect("the package was removed");
    }

    #[test]
    fn a_preview_that_takes_another_program_is_blocked() {
        let mut preview = RemovalPreview::default();
        assert!(!preview.blocked());

        preview.dependents.push("another-program".to_string());
        assert!(preview.blocked(), "a dependent must refuse the removal");
    }

    #[test]
    fn the_refusal_names_the_chosen_program_and_the_dependent() {
        let requested = vec![Package::new("apt", "mousepad")];
        let dependents = vec!["xfce4-goodies".to_string()];
        let message = dependents_refusal(&requested, &dependents);

        assert!(message.contains("mousepad"));
        assert!(message.contains("xfce4-goodies"));
        assert!(message.contains("select those programs too"));
    }
}

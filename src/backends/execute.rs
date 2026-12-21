//! Running a checked removal: the commands in order, the verification at
//! the end, and the cooperative stop between commands.
//!
//! The stop is checked only where it is safe: before the next command
//! starts. A package manager transaction that is already running is never
//! interrupted, because killing it halfway can leave the package database
//! inconsistent. When the stop is taken, the verification is skipped: the
//! packages that are still installed are the ones that were not started,
//! and the result says so instead of calling them a failure.

use crate::cancel::CancelToken;
use crate::lock::RemovalLock;
use crate::pkg::{Package, RemoveOpts};

use super::{checked_removal_cmds, recheck_plan, Backend};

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
    let lock = RemovalLock::acquire()?;
    execute_removal_captured_locked(&lock, backend, packages, opts)
}

/// Execute a removal and return what the package manager printed, while a
/// lock taken by the caller is held.
///
/// See [`execute_removal_locked`]: the caller that already holds the lock
/// must not see a second acquisition of the same file from inside the call.
pub fn execute_removal_captured_locked(
    _lock: &RemovalLock,
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
) -> Result<String, String> {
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

/// Execute a removal, following it line by line, stopping between commands
/// when `token` was cancelled.
///
/// See [`execute_removal_streaming`]: the difference is only the stop. The
/// error of a stopped removal starts with [`crate::cancel::CANCELLED`], so
/// the interface can tell a request of the user apart from a failure.
pub fn execute_removal_streaming_cancellable<F>(
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
    token: &CancelToken,
    on_line: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    let lock = RemovalLock::acquire()?;
    execute_removal_streaming_locked_cancellable(&lock, backend, packages, opts, token, on_line)
}

/// Follow a removal line by line while a lock taken by the caller is held,
/// stopping between commands when `token` was cancelled.
pub fn execute_removal_streaming_locked_cancellable<F>(
    _lock: &RemovalLock,
    backend: &dyn Backend,
    packages: &[Package],
    opts: RemoveOpts,
    token: &CancelToken,
    mut on_line: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    recheck_plan(backend, packages)?;
    for cmd in checked_removal_cmds(backend, packages, opts)? {
        if token.is_cancelled() {
            return Err(token.stopped_error());
        }
        cmd.run_streaming(&mut on_line)?;
    }
    backend.verify_removal(packages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::CANCELLED;
    use crate::proc::Cmd;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    /// A removal lock in this test's own folder, so parallel tests never
    /// contend for the one lock file of the session.
    fn test_lock(dir: &Path) -> RemovalLock {
        RemovalLock::acquire_at_path(&dir.join("removal.lock")).expect("the test lock")
    }

    /// A manager whose commands are a shell script the test wrote, so the
    /// test can count how many commands ran and make them fail on purpose.
    struct ScriptedBackend {
        script: PathBuf,
        commands: usize,
        verified: Arc<AtomicBool>,
    }

    impl Backend for ScriptedBackend {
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
            // The script goes through the shell: executing a script that was
            // just written can fail with ETXTBSY when another test forks while
            // the file is still open for writing.
            let script = self.script.to_string_lossy().to_string();
            (0..self.commands)
                .map(|_| Cmd::new("/bin/sh", &[script.as_str()], false))
                .collect()
        }

        fn verify_removal(&self, _packages: &[Package]) -> Result<(), String> {
            self.verified.store(true, Ordering::Relaxed);
            Ok(())
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vanish-exec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn script_in(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("manager.sh");
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn count_runs(dir: &Path) -> usize {
        std::fs::read_to_string(dir.join("runs"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    fn opts() -> RemoveOpts {
        RemoveOpts {
            purge: false,
            deps: false,
            assume_yes: true,
        }
    }

    #[test]
    fn a_cancelled_token_runs_no_command() {
        let dir = temp("precancelled");
        let lock = test_lock(&dir);
        let script = script_in(
            &dir,
            &format!("#!/bin/sh\necho run >> '{}'\n", dir.join("runs").display()),
        );
        let backend = ScriptedBackend {
            script,
            commands: 2,
            verified: Arc::new(AtomicBool::new(false)),
        };
        let token = CancelToken::new();
        token.cancel();
        let packages = vec![Package::new("fake", "example")];
        let error = execute_removal_streaming_locked_cancellable(
            &lock,
            &backend,
            &packages,
            opts(),
            &token,
            |_| {},
        )
        .expect_err("a cancelled removal must not run");
        assert!(error.starts_with(CANCELLED), "{error}");
        assert_eq!(count_runs(&dir), 0, "a command ran although cancelled");
        assert!(!backend.verified.load(Ordering::Relaxed));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_cancel_during_a_command_stops_before_the_next_one() {
        let dir = temp("midway");
        let lock = test_lock(&dir);
        let script = script_in(
            &dir,
            &format!(
                "#!/bin/sh\necho run >> '{}'\necho Removing example ...\n",
                dir.join("runs").display()
            ),
        );
        let backend = ScriptedBackend {
            script,
            commands: 3,
            verified: Arc::new(AtomicBool::new(false)),
        };
        let token = CancelToken::new();
        let asked = token.clone();
        let packages = vec![Package::new("fake", "example")];
        let error = execute_removal_streaming_locked_cancellable(
            &lock,
            &backend,
            &packages,
            opts(),
            &token,
            move |line| {
                if line.contains("Removing") {
                    asked.cancel();
                }
            },
        )
        .expect_err("the stop must end the removal");
        assert!(error.starts_with(CANCELLED), "{error}");
        assert_eq!(count_runs(&dir), 1, "a later command ran after the stop");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failing_manager_reports_its_words_and_skips_the_verification() {
        let dir = temp("failing");
        let lock = test_lock(&dir);
        let script = script_in(
            &dir,
            "#!/bin/sh\necho 'E: simulated locked database' >&2\nexit 3\n",
        );
        let backend = ScriptedBackend {
            script,
            commands: 1,
            verified: Arc::new(AtomicBool::new(false)),
        };
        let packages = vec![Package::new("fake", "example")];
        let error = execute_removal_streaming_locked_cancellable(
            &lock,
            &backend,
            &packages,
            opts(),
            &CancelToken::new(),
            |_| {},
        )
        .expect_err("a manager that fails must be reported");
        assert!(error.contains("simulated locked database"), "{error}");
        assert!(
            !backend.verified.load(Ordering::Relaxed),
            "the removal was verified although its command failed"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_manager_killed_hard_is_reported_instead_of_verified() {
        let dir = temp("killed");
        let lock = test_lock(&dir);
        let script = script_in(&dir, "#!/bin/sh\necho Removing example ...\nkill -9 $$\n");
        let backend = ScriptedBackend {
            script,
            commands: 1,
            verified: Arc::new(AtomicBool::new(false)),
        };
        let packages = vec![Package::new("fake", "example")];
        let error = execute_removal_streaming_locked_cancellable(
            &lock,
            &backend,
            &packages,
            opts(),
            &CancelToken::new(),
            |_| {},
        )
        .expect_err("a manager that dies must be reported");
        assert!(error.contains("exited with status -1"), "{error}");
        assert!(error.contains("Removing example"), "{error}");
        assert!(
            !backend.verified.load(Ordering::Relaxed),
            "the removal was verified although its command died"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_dismissed_password_dialog_is_not_a_manager_failure() {
        assert_eq!(
            crate::proc::streaming_failure_message("pkexec", 126),
            "the removal was cancelled: no password was given"
        );
        assert_eq!(
            crate::proc::streaming_failure_message("pkexec", 127),
            "authorization failed: the removal did not run"
        );
        assert_eq!(
            crate::proc::streaming_failure_message("dnf", 1),
            "dnf exited with status 1"
        );
    }
}

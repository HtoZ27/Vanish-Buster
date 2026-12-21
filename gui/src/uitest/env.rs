//! A scratch home for the checks of the window.
//!
//! The checks exercise removals, cleanups, settings and the history dialog:
//! without a home and XDG folders of their own they would write the state of
//! the person running the tests. The history test used to leave fake
//! removals in the real `history.log`, which made a cleared history look as
//! if it had come back after the next test run.
//!
//! The checks therefore run in a child process of the test binary, to which
//! the scratch folders are given before its harness starts. Changing the
//! variables of this process instead would change them under the unit tests
//! that run beside the checks, and the scratch folder is removed only after
//! the child has exited, when its workers are gone too.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

/// The check the child runs, as the harness lists it.
const CHECK: &str = "uitest::the_window_works_without_a_desktop";
/// Set in the child, so it runs the checks instead of starting another one.
const MARKER: &str = "VB_WINDOW_TEST_CHILD";

/// Run the checks of the window under a scratch home and XDG folders, and
/// delete the scratch folder when they finish.
///
/// The checks are one test of the harness, so the child runs only it: the
/// unit tests of the binary never see the scratch environment.
pub fn run() {
    if std::env::var_os(MARKER).is_some() {
        super::window_checks();
        return;
    }
    let root = scratch();
    let exe = std::env::current_exe().expect("the test binary has a path");
    let output = Command::new(exe)
        .args(["--exact", CHECK, "--test-threads=1"])
        .env(MARKER, "1")
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        // Under sudo the core follows SUDO_USER to the home of that account
        // even when HOME was changed; drop it so the scratch home wins.
        .env_remove("SUDO_USER")
        .env_remove("PKEXEC_UID")
        .output();
    let _ = std::fs::remove_dir_all(&root);
    let output = output.expect("the child of the window checks runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "the window checks failed ({})\n{stdout}\n{stderr}",
        output.status
    );
}

/// Make the home and XDG folders of one child process.
fn scratch() -> PathBuf {
    let root = std::env::temp_dir().join(format!("vb-window-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run = root.join("run");
    for dir in [
        root.join("home"),
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("state"),
        run.clone(),
    ] {
        std::fs::create_dir_all(&dir).expect("the scratch folder is writable");
    }
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700))
        .expect("the scratch runtime folder is private");
    root
}

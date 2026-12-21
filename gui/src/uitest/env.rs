//! A scratch home for the checks of the window.
//!
//! The checks exercise removals, cleanups, settings and the history dialog:
//! without a home and XDG folders of their own they would write the state of
//! the person running the tests. The history test used to leave fake
//! removals in the real `history.log`, which made a cleared history look as
//! if it had come back after the next test run.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Put the home and the XDG folders of the window under a folder of this
/// test process.
///
/// The folders stay for the whole run of the test process: a worker that
/// finishes late still writes there and never to the files of the user.
pub fn isolate() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("vb-window-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let config = root.join("config");
        let data = root.join("data");
        let cache = root.join("cache");
        let state = root.join("state");
        let run = root.join("run");
        for dir in [&home, &config, &data, &cache, &state, &run] {
            std::fs::create_dir_all(dir).expect("the scratch folder is writable");
        }
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700))
            .expect("the scratch runtime folder is private");
        // Under sudo the core follows SUDO_USER to the home of that account
        // even when HOME was changed; drop it so the scratch home wins.
        std::env::remove_var("SUDO_USER");
        std::env::remove_var("PKEXEC_UID");
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        std::env::set_var("XDG_CACHE_HOME", &cache);
        std::env::set_var("XDG_STATE_HOME", &state);
        std::env::set_var("XDG_RUNTIME_DIR", &run);
        root
    })
}

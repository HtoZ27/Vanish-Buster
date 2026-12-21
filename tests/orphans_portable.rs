//! The portable leftovers of an AppImage, from the scan to the final check,
//! under a home of the test alone.

use std::path::PathBuf;

use vanish_buster_core::orphans::{self, Installed};

fn restore(key: &str, value: Option<std::ffi::OsString>) {
    match value {
        Some(value) => std::env::set_var(key, value),
        None => std::env::remove_var(key),
    }
}

/// A house of an AppImage whose file is gone is offered by the scan and
/// accepted by the final check. An ordinary folder of a portable place is
/// never accepted, and the house is refused again when the AppImage file
/// comes back and claims its name.
#[test]
fn a_portable_leftover_passes_the_scan_and_the_final_check() {
    if vanish_buster_core::proc::is_root() {
        // Under root the home of the account that invoked the program is
        // read from `/etc/passwd` instead of `HOME`.
        eprintln!("skipped: a root account ignores the temporary home");
        return;
    }
    let home = std::env::temp_dir().join(format!("vanish-portable-exp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let house = home.join("Applications/ZyzzyvaQ7.AppImage.home");
    std::fs::create_dir_all(&house).unwrap();
    std::fs::create_dir_all(home.join("Downloads/notes")).unwrap();

    let saved_home = std::env::var_os("HOME");
    let saved_xdg: Vec<(&str, Option<std::ffi::OsString>)> = [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
    ]
    .into_iter()
    .map(|key| (key, std::env::var_os(key)))
    .collect();
    std::env::set_var("HOME", &home);
    for (key, _) in &saved_xdg {
        std::env::remove_var(key);
    }

    let scan = orphans::scan(&[]);
    let found: Vec<(String, PathBuf)> = scan
        .leftovers
        .iter()
        .map(|leftover| (leftover.app.clone(), leftover.path.clone()))
        .collect();
    assert!(
        found
            .iter()
            .any(|(app, path)| app == "ZyzzyvaQ7.AppImage" && *path == house),
        "the portable leftover was not offered: {found:?}"
    );

    let installed = Installed::new(&[]);
    assert!(
        orphans::still_leftover(&house, &installed).is_ok(),
        "a portable leftover must pass the final check"
    );
    let ordinary = home.join("Downloads/notes");
    let refused = orphans::still_leftover(&ordinary, &installed);
    assert!(
        refused.is_err(),
        "an ordinary folder of a portable place must be refused: {refused:?}"
    );

    std::fs::write(home.join("Applications/ZyzzyvaQ7.AppImage"), b"app").unwrap();
    let installed = Installed::new(&[]);
    let refused = orphans::still_leftover(&house, &installed);
    assert!(
        refused.is_err(),
        "the house of a present AppImage must be refused: {refused:?}"
    );

    restore("HOME", saved_home);
    for (key, value) in saved_xdg {
        restore(key, value);
    }
    let _ = std::fs::remove_dir_all(&home);
}

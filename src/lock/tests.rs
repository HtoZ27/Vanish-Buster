use super::*;
use std::ffi::OsStr;

fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vb-lock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder of the test");
    dir
}

#[test]
fn an_empty_runtime_variable_is_not_a_relative_path() {
    assert_eq!(
        preferred_path(Some(OsStr::new("")), 1000, Path::new("/tmp")),
        PathBuf::from("/tmp/vanish-buster-1000/removal.lock")
    );
    assert!(fallback_path().is_absolute());
}

#[test]
fn a_runtime_directory_is_used_when_it_is_set() {
    assert_eq!(
        preferred_path(Some(OsStr::new("/run/user/1000")), 1000, Path::new("/tmp")),
        PathBuf::from("/run/user/1000/vanish-buster/removal.lock")
    );
}

/// The window has XDG_RUNTIME_DIR, while a terminal under sudo has lost it;
/// both must try the standard runtime folder of the invoking account first.
#[test]
fn the_terminal_under_sudo_and_the_window_use_the_same_lock_path() {
    let standard = Path::new("/run/user/1000");
    let expected = PathBuf::from("/run/user/1000/vanish-buster/removal.lock");
    let window = lock_paths(
        Some(OsStr::new("/run/user/1000")),
        1000,
        Path::new("/tmp"),
        Some(standard),
    );
    let terminal = lock_paths(None, 1000, Path::new("/tmp"), Some(standard));
    assert_eq!(window.first(), Some(&expected));
    assert_eq!(terminal.first(), Some(&expected));
    assert_eq!(
        terminal.last(),
        Some(&PathBuf::from("/tmp/vanish-buster-1000/removal.lock"))
    );
}

/// The lock belongs to the account that asked, never to root through sudo
/// or pkexec, while a normal user ignores the variables.
#[test]
fn the_invoking_account_is_used_only_when_root() {
    assert_eq!(
        invoking_uid_from(1000, Some("0"), Some("42")).expect("a normal uid"),
        1000
    );
    assert_eq!(
        invoking_uid_from(0, Some("1000"), None).expect("the sudo uid"),
        1000
    );
    assert_eq!(
        invoking_uid_from(0, None, Some("1000")).expect("the pkexec uid"),
        1000
    );
    assert_eq!(invoking_uid_from(0, None, None).expect("plain root"), 0);
}

#[test]
fn a_second_removal_is_refused_until_the_first_is_done() {
    let dir = test_dir("second");
    let path = dir.join("removal.lock");

    let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
    let second = RemovalLock::acquire_at(&path);
    assert!(second.is_err(), "a second removal took the lock");

    drop(first);
    // A child forked by a parallel test can briefly hold the dropped
    // description open until it execs, so the release can lag a moment.
    let mut third = None;
    for _ in 0..50 {
        match RemovalLock::acquire_at(&path) {
            Ok(lock) => {
                third = Some(lock);
                break;
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
    let third = third.expect("the lock was not released");
    drop(third);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lock_says_which_process_holds_it() {
    let dir = test_dir("pid");
    let path = dir.join("removal.lock");

    let first = RemovalLock::acquire_at(&path).expect("the first removal must take the lock");
    let error = RemovalLock::acquire_at(&path).expect_err("the second removal must fail");
    assert!(
        error.message().contains(&std::process::id().to_string()),
        "the message does not name the holder: {}",
        error.message()
    );

    drop(first);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stale runtime directory must not stop a removal or a cleanup.
#[test]
fn an_unusable_runtime_path_falls_back_to_the_private_folder() {
    let dir = test_dir("fallback");
    let good = dir.join("removal.lock");
    let bad = PathBuf::from("/proc/no-such-vanish-buster/vanish-buster/removal.lock");

    let lock = RemovalLock::acquire_from(&[bad, good]).expect("the second path is usable");
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A held lock is a refusal, not an invitation to use a different file.
#[test]
fn a_held_lock_is_not_fallen_back() {
    let first_dir = test_dir("held-first");
    let second_dir = test_dir("held-second");
    let first = first_dir.join("removal.lock");
    let second = second_dir.join("removal.lock");

    let held = RemovalLock::acquire_at(&first).expect("the first path is usable");
    let error = RemovalLock::acquire_from(&[first.clone(), second])
        .expect_err("a held lock must not be bypassed");
    assert!(
        error.contains("another removal is already running"),
        "{error}"
    );

    drop(held);
    let _ = std::fs::remove_dir_all(&first_dir);
    let _ = std::fs::remove_dir_all(&second_dir);
}

/// A symbolic link of the folder is refused and nothing is created through it.
#[test]
fn a_symlinked_folder_is_refused() {
    use std::os::unix::fs::symlink;
    let dir = test_dir("symlink-dir");
    let real = dir.join("real");
    std::fs::create_dir(&real).expect("the real folder");
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700))
        .expect("the private mode");
    let link = dir.join("link");
    symlink(&real, &link).expect("the link");

    let error = RemovalLock::acquire_at(&link.join("removal.lock"))
        .expect_err("a symlinked folder must not hold the lock");
    assert!(
        error.message().contains("could not open"),
        "{}",
        error.message()
    );
    assert!(
        !real.join("removal.lock").exists(),
        "the lock was created through the link"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A symbolic link of the lock file is refused and the target is untouched.
#[test]
fn a_symlinked_lock_file_is_refused_and_left_alone() {
    use std::os::unix::fs::symlink;
    let dir = test_dir("symlink-file");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
        .expect("the private mode");
    let victim = dir.join("victim");
    std::fs::write(&victim, "keep me").expect("the victim file");
    let path = dir.join("removal.lock");
    symlink(&victim, &path).expect("the link");

    let error = RemovalLock::acquire_at(&path).expect_err("a symlinked lock file must be refused");
    assert!(
        error.message().contains("could not open"),
        "{}",
        error.message()
    );
    assert_eq!(
        std::fs::read_to_string(&victim).expect("the victim is still readable"),
        "keep me",
        "the lock truncated or wrote through the link"
    );
    assert!(std::fs::symlink_metadata(&path)
        .expect("the link still exists")
        .file_type()
        .is_symlink());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A loose mode of the user's own folder and file is tightened and verified.
#[test]
fn a_loose_folder_and_file_are_made_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = test_dir("modes");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
        .expect("the loose folder mode");
    let path = dir.join("removal.lock");
    std::fs::write(&path, "old").expect("the old file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
        .expect("the loose file mode");

    let lock = RemovalLock::acquire_at(&path).expect("the user's own path is usable");
    let dir_mode = std::fs::metadata(&dir)
        .expect("the folder")
        .permissions()
        .mode()
        & 0o777;
    let file_mode = std::fs::metadata(&path)
        .expect("the file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
    assert_eq!(file_mode, 0o600);
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder or file of another owner is refused, never taken over.
#[test]
fn a_folder_or_file_of_another_owner_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let uid = current_uid().expect("the user id");
    let other = uid.wrapping_add(1);
    let dir = test_dir("owner");
    let path = dir.join("removal.lock");

    let error = RemovalLock::acquire_at_for(&path, other)
        .expect_err("a folder of another owner must be refused");
    assert!(error.message().contains("owned by"), "{}", error.message());
    assert!(
        !path.exists(),
        "a lock was created in a folder of another owner"
    );

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
        .expect("the private mode");
    std::fs::write(&path, "").expect("the file");
    let error =
        open_lock_file(&path, other).expect_err("a lock file of another owner must be refused");
    assert!(error.message().contains("owned by"), "{}", error.message());
    let _ = std::fs::remove_dir_all(&dir);
}

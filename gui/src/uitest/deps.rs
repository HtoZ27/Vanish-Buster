//! Tests of the remembered cleanup tick and the shared-library refusal.
//!
//! A saved tick may be restored only when the real preview reports no shared
//! library, and a box the user clears must stay cleared.

use std::ffi::OsString;
use std::path::PathBuf;

use raven::*;
use vanish_buster_core::backends::Backend;
use vanish_buster_core::pkg::{Package, RemoveOpts};
use vanish_buster_core::proc::Cmd;

use super::with_library;

/// A settings folder of its own, restored when the check ends.
struct TempConfig {
    dir: PathBuf,
    saved: Option<OsString>,
}

impl TempConfig {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("vb-deps-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let saved = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        Self { dir, saved }
    }
}

impl Drop for TempConfig {
    fn drop(&mut self) {
        match self.saved.take() {
            Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A manager that names an unused dependency when the cleanup is asked for,
/// and optionally keeps another program because it still needs the choice.
struct SavedDepsBackend {
    shared: bool,
}

impl Backend for SavedDepsBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(&self, _pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            kept_broken: if self.shared {
                vec!["conky-manager — needs libfoo".to_string()]
            } else {
                Vec::new()
            },
            cleanup: if opts.deps {
                vec!["libunused".to_string()]
            } else {
                Vec::new()
            },
            complete: true,
            ..Default::default()
        })
    }
}

/// Open the question for one apt package with the given manager.
fn open_question(shared: bool) -> Rid {
    crate::i18n::register();
    unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
    unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
    let window = crate::build_app_window();
    {
        let mut guard = crate::state::backends().lock().unwrap();
        guard.clear();
        guard.push(Box::new(SavedDepsBackend { shared }));
    }
    {
        let mut guard = crate::state::state().lock().unwrap();
        guard.query.clear();
        guard.source = None;
        guard.kind = crate::state::KindFilter::Any;
        guard.selected = None;
        guard.selected_view = false;
        guard.checked.clear();
        guard.packages = vec![Package::new("apt", "mousepad")];
        let package = guard.packages[0].clone();
        guard.toggle_checked(&package);
        crate::state::rebuild(&mut guard);
    }
    crate::request_remove();
    super::removal::wait_until_ready();
    for _ in 0..4 {
        unsafe { Rwait_frame(0.02) };
    }
    window
}

/// The saved tick is not restored when the answer names a shared library.
fn a_shared_library_blocks_the_saved_tick() {
    with_library(|| {
        let _config = TempConfig::new();
        crate::settings::set_deps("apt", true);
        let window = open_question(true);
        let ui = crate::state::ui();
        match &crate::state::state().lock().unwrap().pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(
                    !*deps,
                    "the saved cleanup tick was restored despite the shared library"
                );
            }
            _ => panic!("the question lost the packages"),
        }
        assert_eq!(
            unsafe { Rcheckbox_is_checked(ui.confirm_deps) },
            0,
            "the cleanup box shows a tick that was refused"
        );
        let note = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            !note.contains("libunused"),
            "the refused cleanup is named on the card: {note}"
        );
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// Without a shared library the saved tick is restored, and clearing the box
/// keeps it off even while the setting remembers it.
fn a_saved_tick_is_restored_and_can_be_cleared() {
    with_library(|| {
        let _config = TempConfig::new();
        crate::settings::set_deps("apt", true);
        let window = open_question(false);
        let ui = crate::state::ui();
        match &crate::state::state().lock().unwrap().pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(*deps, "the saved cleanup tick was not restored");
            }
            _ => panic!("the question lost the packages"),
        }
        assert_eq!(unsafe { Rcheckbox_is_checked(ui.confirm_deps) }, 1);
        let note = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            note.contains("libunused"),
            "the restored cleanup is not named on the card: {note}"
        );

        unsafe { Rcheckbox_set_checked(ui.confirm_deps, 0) };
        crate::change_deps(ui.confirm_deps);
        match &crate::state::state().lock().unwrap().pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(!*deps, "clearing the cleanup box did not reach the state");
            }
            _ => panic!("the question lost the packages"),
        }
        super::removal::wait_until_ready();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        match &crate::state::state().lock().unwrap().pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(!*deps, "the saved tick came back after the user cleared it");
            }
            _ => panic!("the question lost the packages"),
        }
        assert_eq!(unsafe { Rcheckbox_is_checked(ui.confirm_deps) }, 0);
        let note = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            !note.contains("libunused"),
            "the cleared cleanup is still named on the card: {note}"
        );
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// Run both checks from the single window test that starts the library.
pub(super) fn the_saved_cleanup_tick_waits_for_the_shared_check() {
    a_shared_library_blocks_the_saved_tick();
    a_saved_tick_is_restored_and_can_be_cleared();
}

//! Tests of the question when its worker dies.
//!
//! A worker that panics while it prepares the answer used to leave the
//! pending removal in place with `PREPARING` cleared: Enter then ran a
//! removal whose preview and dependency checks were never shown.

use std::sync::atomic::Ordering;
use std::time::Duration;

use raven::*;

use super::with_library;

/// A question is opened by hand so the state under test is exact.
fn open_question() -> Rid {
    crate::i18n::register();
    unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
    unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
    let window = crate::build_app_window();
    {
        let mut guard = crate::state::state().lock().unwrap();
        guard.job = crate::state::Job::Idle;
        guard.pending = Some(crate::state::Pending::Remove {
            packages: vec![vanish_buster_core::pkg::Package::new("no-such", "ghost")],
            purge: false,
            deps: false,
        });
    }
    crate::show_confirm();
    for _ in 0..4 {
        unsafe { Rwait_frame(0.02) };
    }
    window
}

/// A dead worker clears the operation and refuses its confirmation: the
/// card reports the failure, Enter does not start anything, and the card
/// can still be dismissed.
fn a_dead_worker_leaves_no_removal_to_confirm() {
    with_library(|| {
        crate::REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst);
        crate::PREPARING.store(true, Ordering::SeqCst);
        crate::run_control::set_confirm_refused(false);
        let window = open_question();
        let ui = crate::state::ui();
        crate::in_background(|| panic!("a simulated worker failure"));

        let mut failed = false;
        for _ in 0..100 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(10));
            if !crate::PREPARING.load(Ordering::SeqCst)
                && unsafe { text(Rlabel_get_text(ui.confirm_sim)) }
                    == crate::i18n::get("error.failed")
            {
                failed = true;
                break;
            }
        }
        assert!(failed, "the card did not report the failed worker");
        assert!(
            crate::state::state().lock().unwrap().pending.is_none(),
            "the question still holds an operation to run"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.confirm_ok) },
            0,
            "the confirmation button of the failed question is enabled"
        );

        let before = crate::REMOVAL_SEQ.load(Ordering::SeqCst);
        let action = cstr("app.confirm.enter");
        unsafe { Raction_fire(action.as_ptr(), R_INVALID_ID) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            crate::REMOVAL_SEQ.load(Ordering::SeqCst),
            before,
            "Enter started a removal after the worker failed"
        );
        assert_eq!(crate::REMOVING.load(Ordering::Relaxed), 0);
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the failed question closed itself"
        );

        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_COLLAPSED
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// A worker of an older question that dies late must not clear or refuse
/// the newer question that replaced it.
fn a_late_panic_keeps_the_new_question() {
    with_library(|| {
        let (release, wait) = std::sync::mpsc::channel::<()>();
        crate::in_background(move || {
            let _ = wait.recv();
            panic!("a late worker failure");
        });

        crate::REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst);
        crate::PREPARING.store(true, Ordering::SeqCst);
        crate::run_control::set_confirm_refused(false);
        let window = open_question();
        let ui = crate::state::ui();
        crate::set_status("new question".to_string());
        crate::state::set_text(ui.confirm_sim, crate::i18n::get("progress.select"));

        release.send(()).unwrap();
        for _ in 0..40 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            crate::PREPARING.load(Ordering::SeqCst),
            "the late panic cleared the newer question"
        );
        assert!(
            crate::state::state().lock().unwrap().pending.is_some(),
            "the late panic dropped the newer question"
        );
        assert_eq!(
            unsafe { text(Rlabel_get_text(ui.confirm_sim)) },
            crate::i18n::get("progress.select"),
            "the late panic wrote its failure over the newer question"
        );
        assert_eq!(unsafe { text(Rlabel_get_text(ui.status)) }, "new question");

        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// Both checks share one entry so the ceiling of the window test file is
/// not crossed.
pub(super) fn dead_workers_of_the_question() {
    a_dead_worker_leaves_no_removal_to_confirm();
    a_late_panic_keeps_the_new_question();
}

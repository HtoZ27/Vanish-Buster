//! Tests of the removal question while its answer is still being prepared.
//!
//! The package managers are asked in a worker thread. These checks hold that
//! thread at a gate, so the state of the card before and after the answer can
//! be read exactly.

use std::sync::Mutex;
use std::time::Duration;

use raven::*;

use super::{click_at, fake_packages, with_library};

/// Wait for the worker that prepares the answer. A fixed number of frames is
/// not enough on a loaded machine: the answer can arrive much later.
pub(super) fn wait_until_ready() {
    for _ in 0..150 {
        unsafe { Rwait_frame(0.02) };
        std::thread::sleep(Duration::from_millis(20));
        if !crate::PREPARING.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
    }
    panic!("the question never became ready");
}

/// A package manager whose answer waits until the test lets it through.
struct WaitingBackend;

/// The gate of `WaitingBackend`: the answer is held until the test releases
/// it, so the state of the card before the answer can be read exactly.
static WAITING: Mutex<Option<std::sync::mpsc::Receiver<()>>> = Mutex::new(None);

/// When set, the answer of `WaitingBackend` warns about many programs.
static LONG_WARNINGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl vanish_buster_core::backends::Backend for WaitingBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[vanish_buster_core::pkg::Package],
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        if let Some(wait) = WAITING.lock().unwrap().take() {
            let _ = wait.recv();
        }
        let long = LONG_WARNINGS.load(std::sync::atomic::Ordering::SeqCst);
        let kept_broken = if long {
            (0..200)
                .map(|i| format!("program-{i} — needs the removed one"))
                .collect()
        } else {
            Vec::new()
        };
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            kept_broken,
            complete: true,
            ..Default::default()
        })
    }
}

/// A second click that reaches the confirm button while the question is
/// still being prepared must not start a removal over it.
pub(super) fn a_confirm_before_the_question_is_ready_is_ignored() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();
        {
            let mut g = crate::state::state().lock().unwrap();
            g.pending = None;
            g.job = crate::state::Job::Idle;
            g.selected = Some(0);
        }

        crate::request_remove();
        // The worker may already have finished; hold the flag so the state
        // under test is exact: an answer that is not ready is ignored.
        crate::PREPARING.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::confirm_pending();
        assert!(
            crate::state::state().lock().unwrap().pending.is_some(),
            "an early click consumed the question before it was drawn"
        );
        assert_eq!(
            crate::REMOVING.load(std::sync::atomic::Ordering::Relaxed),
            0
        );

        for _ in 0..30 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!crate::PREPARING.load(std::sync::atomic::Ordering::SeqCst));
        crate::confirm_pending();
        assert!(
            crate::state::state().lock().unwrap().pending.is_none(),
            "the ready question was not confirmed"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The card is on the screen before the package manager has answered.
///
/// The answer used to be worked out before the card was drawn, so a package
/// with many dependents left the window looking frozen. The card now opens at
/// once and says that the commands are being prepared. The second half holds
/// that a long list of warnings stays inside a short window without pushing
/// the cleanup options or the buttons out of it.
pub(super) fn the_question_is_drawn_before_the_answer_is_ready() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        let (release, wait) = std::sync::mpsc::channel();
        *WAITING.lock().unwrap() = Some(wait);
        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(WaitingBackend));
        }
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = vec![vanish_buster_core::pkg::Package::new("apt", "mousepad")];
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();

        // The manager is still holding its answer, and the card is drawn.
        let ui = crate::state::ui();
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the question is hidden while its answer is prepared"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.confirm_ok) },
            0,
            "a removal can run before its command is known"
        );
        assert!(
            crate::PREPARING.load(std::sync::atomic::Ordering::SeqCst),
            "the window does not know that an answer is on its way"
        );
        assert_eq!(
            unsafe { text(Rlabel_get_text(ui.confirm_sim)) },
            crate::i18n::get("progress.select"),
            "the card does not say that the commands are being prepared"
        );

        release.send(()).unwrap();
        let mut ready = false;
        for _ in 0..80 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
            if unsafe { Rwidget_is_enabled(ui.confirm_ok) } == 1 {
                ready = true;
                break;
            }
        }
        assert!(ready, "the button never woke after the answer arrived");
        assert!(!crate::PREPARING.load(std::sync::atomic::Ordering::SeqCst));
        assert_ne!(
            unsafe { text(Rlabel_get_text(ui.confirm_sim)) },
            crate::i18n::get("progress.select"),
            "the card still says that it is preparing after the answer"
        );
        // A long list of warnings must not push the cleanup options and the
        // buttons out of a window at its smallest height: the list scrolls.
        LONG_WARNINGS.store(true, std::sync::atomic::Ordering::SeqCst);
        unsafe { Rwindow_set_size(window, 1040, 640) };
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        crate::request_remove();
        let mut ready = false;
        for _ in 0..80 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
            if unsafe { Rwidget_is_enabled(ui.confirm_ok) } == 1 {
                ready = true;
                break;
            }
        }
        assert!(ready, "the long question never became ready");
        for widget in [ui.confirm_purge, ui.confirm_ok] {
            let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            unsafe { Rwidget_get_rect(widget, &mut x, &mut y, &mut w, &mut h) };
            assert!(h > 0.0, "a control of the question is not on the screen");
            assert!(
                y + h <= 640.0,
                "a control of the question left the window: {} > 640",
                y + h
            );
        }
        let content = unsafe { Rwidget_find(window, cstr("confirm_content").as_ptr()) };
        let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        unsafe { Rwidget_get_rect(content, &mut x, &mut y, &mut w, &mut h) };
        assert!(
            h <= 291.0,
            "the warning list still takes the place of the options: {h}"
        );
        LONG_WARNINGS.store(false, std::sync::atomic::Ordering::SeqCst);
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// A real click on the box of the cleanup ticks it, keeps the question open,
/// and ticks it again when it is repeated. The same row is tried in Arabic,
/// where the interface is mirrored and the box sits at the right of the row.
pub(super) fn the_mouse_of_the_user_ticks_the_boxes_of_the_question() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // A question that is already prepared: the dialog is the real one,
        // and no package manager has to answer for the hit test.
        {
            let mut guard = crate::state::state().lock().unwrap();
            let package = guard.packages[0].clone();
            guard.pending = Some(crate::state::Pending::Remove {
                packages: vec![package],
                purge: false,
                deps: false,
            });
        }
        crate::show_confirm();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let ui = crate::state::ui();
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        unsafe { Rwidget_get_rect(ui.confirm_deps, &mut x, &mut y, &mut w, &mut h) };
        assert!(
            w > 0.0 && h > 0.0,
            "the box of the cleanup is not on the screen ({x},{y},{w},{h})"
        );

        // Left to right: the box is drawn at the left of the row.
        click_at(window, x + 14.0, y + h / 2.0);
        let guard = crate::state::state().lock().unwrap();
        match &guard.pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(*deps, "the real click did not tick the box of the cleanup");
            }
            _ => panic!("the question lost the packages"),
        }
        drop(guard);
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the click closed the question"
        );
        assert_eq!(
            unsafe { Rcheckbox_is_checked(ui.confirm_deps) },
            1,
            "the box of the cleanup does not show that it was ticked"
        );

        // The answer of that click is being prepared; the box waits for it
        // before it can ask again.
        let mut ready = false;
        for _ in 0..80 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
            if unsafe { Rwidget_is_enabled(ui.confirm_deps) } == 1 {
                ready = true;
                break;
            }
        }
        assert!(ready, "the box of the cleanup never woke after the answer");

        // The answer added its lines to the card, so the row has moved: the
        // box is read again where it is now.
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwidget_get_rect(ui.confirm_deps, &mut x, &mut y, &mut w, &mut h) };

        // A second click turns it off again.
        click_at(window, x + 14.0, y + h / 2.0);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { deps, .. }) => {
                    assert!(
                        !*deps,
                        "the real click did not clear the box of the cleanup"
                    );
                }
                _ => panic!("the question lost the packages"),
            }
        }

        // Arabic is read from the right to the left: the row is drawn the
        // other way round, and the box is now at its right.
        unsafe { Rlocale_set_language(cstr("ar").as_ptr()) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(unsafe { Rget_layout_direction() }, R_DIRECTION_RTL);
        // The second click asked for a new answer: the box waits for it
        // before it can be clicked in the mirrored row.
        let mut ready = false;
        for _ in 0..80 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
            if unsafe { Rwidget_is_enabled(ui.confirm_deps) } == 1 {
                ready = true;
                break;
            }
        }
        assert!(ready, "the box of the cleanup never woke in Arabic");
        unsafe { Rwidget_get_rect(ui.confirm_deps, &mut x, &mut y, &mut w, &mut h) };
        click_at(window, x + w - 14.0, y + h / 2.0);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { deps, .. }) => {
                    assert!(
                        *deps,
                        "the mirrored click did not tick the box of the cleanup"
                    );
                }
                _ => panic!("the question lost the packages"),
            }
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the mirrored click closed the question"
        );

        // The other checks of the window read the words of English.
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

//! Test of the buttons of the history dialog.

use raven::*;

use super::with_library;

/// The history dialog offers the restore of the last cleanup and a button
/// that opens the trash, with the texts of the translation table.
pub(super) fn the_history_dialog_has_restore_and_trash_buttons() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        crate::open_history();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_ne!(widget_find(window, "history_restore"), R_INVALID_ID);
        assert_ne!(widget_find(window, "history_open_trash"), R_INVALID_ID);
        assert_eq!(
            crate::i18n::get("history.restore"),
            "Restore the last cleanup"
        );
        assert_eq!(crate::i18n::get("history.open_trash"), "Open the Trash");
        assert_ne!(crate::i18n::get("history.nothing_to_restore"), "");
        crate::hide_history();
        unsafe { Rwindow_destroy(window) };
    });
}

/// A click on the dimmed background closes the history, like its Close
/// button does: the background is not a dead surface.
pub(super) fn a_click_on_the_dimmed_background_closes_the_history() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        crate::open_history();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let ui = crate::state::ui();
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "the history did not come up"
        );
        // A right or middle click on the background must leave it open.
        for button in [R_MOUSE_RIGHT, R_MOUSE_MIDDLE] {
            unsafe {
                Rwindow_inject_mouse_move(window, 30.0, 30.0);
                Rwindow_inject_mouse_button(window, button, 1);
                Rwindow_inject_mouse_button(window, button, 0);
            }
        }
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "a button other than the left one closed the history"
        );
        super::click_at(window, 30.0, 30.0);
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_COLLAPSED,
            "a click on the background did not close the history"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The release of the click that opened the dialog must not close it: a
/// double click activates on the second press, the dialog appears, and
/// the release of that same press lands on the dimmed background. Only a
/// click that both starts and ends on the background closes it.
pub(super) fn a_click_that_opens_the_dialog_does_not_close_it() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        let ui = crate::state::ui();
        unsafe {
            Rwindow_inject_mouse_move(window, 30.0, 30.0);
            Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 1);
        }
        // The press activates what is under it: the history opens.
        crate::open_history();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "the history did not come up"
        );
        // The release of that same press lands on the background.
        unsafe { Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 0) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "the release that opened the dialog closed it again"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// A press on the background that ends on the dialog card must be forgotten.
/// A release without a fresh press on the background can never close the
/// dialog, and a later double click that opens a dialog stays open.
pub(super) fn a_press_that_ends_elsewhere_leaves_no_click_behind() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        crate::open_history();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let ui = crate::state::ui();
        unsafe {
            Rwindow_inject_mouse_move(window, 30.0, 30.0);
            Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 1);
        }
        // The release lands on the card, not on the background.
        let dialog = widget_find(window, "history_dialog");
        let (mut x, mut y, mut width, mut height) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        unsafe { Rwidget_get_rect(dialog, &mut x, &mut y, &mut width, &mut height) };
        unsafe {
            Rwindow_inject_mouse_move(window, x + width / 2.0, y + height / 2.0);
            Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 0);
            Rwindow_inject_mouse_move(window, 30.0, 30.0);
            Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 0);
        }
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "a stale press closed the history"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The button of the dialog deletes the log, and closing and opening the
/// dialog again leaves it empty: the cleared history never comes back.
pub(super) fn clearing_the_history_survives_reopening() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        let log = vanish_buster_core::history::path().expect("the scratch state folder");
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        std::fs::write(&log, "2026-12-21 10:00:00Z\tremove\tapt\thtop\tok\t\n").unwrap();

        crate::open_history();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
        }
        let ui = crate::state::ui();
        assert_eq!(
            unsafe { Rwidget_get_child_count(ui.history_list) },
            1,
            "the history line was not shown"
        );
        let clear = widget_find(window, "history_clear");
        assert_ne!(clear, R_INVALID_ID, "the clear button is missing");
        let (mut x, mut y, mut width, mut height) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        unsafe { Rwidget_get_rect(clear, &mut x, &mut y, &mut width, &mut height) };
        assert!(width > 0.0 && height > 0.0, "the clear button has no rect");
        super::click_at(window, x + width / 2.0, y + height / 2.0);
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
        }
        assert!(!log.exists(), "the click did not delete the history file");
        assert_eq!(
            unsafe { Rwidget_get_child_count(ui.history_list) },
            0,
            "the cleared dialog still shows lines"
        );
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_no) },
            R_VISIBLE,
            "the cleared dialog has no empty message"
        );

        crate::hide_history();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        crate::open_history();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_child_count(ui.history_list) },
            0,
            "the cleared history came back after reopening"
        );
        assert!(
            !log.exists(),
            "reopening the history created the cleared file again"
        );
        crate::hide_history();
        unsafe { Rwindow_destroy(window) };
    });
}

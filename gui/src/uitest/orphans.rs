//! Tests of the grouped list of leftover folders.

use std::path::PathBuf;

use raven::*;

use super::with_library;

fn orphan(app: &str, path: &str, size_kb: u64) -> crate::state::Orphan {
    crate::state::Orphan {
        app: app.to_string(),
        path: PathBuf::from(path),
        size_kb,
        size_known: true,
        kept: false,
        possible: false,
        reason: None,
    }
}

fn draw(list: Vec<crate::state::Orphan>) {
    {
        let mut guard = crate::state::state().lock().unwrap();
        guard.orphans = Some(crate::state::Orphans { list });
    }
    crate::fill_orphans();
    for _ in 0..8 {
        unsafe { Rwait_frame(0.02) };
    }
}

fn group_title(expander: Rid) -> String {
    unsafe { text(Rexpander_get_title(expander)) }
}

fn group_rows(expander: Rid) -> Vec<Rid> {
    let group = unsafe { Rwidget_get_child(expander, 0) };
    let count = unsafe { Rwidget_get_child_count(group) };
    (0..count)
        .map(|i| unsafe { Rwidget_get_child(group, i) })
        .collect()
}

/// Folders of one application are drawn together under one expandable
/// heading, even when the scan found them apart.
pub(super) fn a_folder_of_each_application_gets_one_heading() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        draw(vec![
            orphan("alpha", "/home/u/.config/one", 10),
            orphan("beta", "/home/u/.config/two", 20),
            orphan("alpha", "/home/u/.cache/three", 30),
        ]);

        let ui = crate::state::ui();
        let count = unsafe { Rwidget_get_child_count(ui.orphan_list) };
        assert_eq!(count, 2, "two groups were expected: {count}");
        let alpha = unsafe { Rwidget_get_child(ui.orphan_list, 0) };
        let beta = unsafe { Rwidget_get_child(ui.orphan_list, 1) };
        assert_eq!(group_title(alpha), "alpha");
        assert_eq!(group_title(beta), "beta");
        let rows = group_rows(alpha);
        assert_eq!(rows.len(), 2, "alpha owns two folders");
        let first = unsafe { text(Rcheckbox_get_text(rows[0])) };
        assert!(
            first.contains("/home/u/.config/one"),
            "scan order kept: {first}"
        );
        assert_eq!(group_rows(beta).len(), 1);
        assert_eq!(
            unsafe { Rexpander_is_expanded(alpha) },
            1,
            "groups open by default"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The size sort puts the group with the largest folder first, and the
/// largest folder first inside it; unmeasured folders stay last.
pub(super) fn the_sort_by_size_puts_the_largest_first() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        draw(vec![
            orphan("alpha", "/home/u/small", 5),
            orphan("beta", "/home/u/big", 900),
            orphan("alpha", "/home/u/mid", 100),
        ]);
        crate::orphans_view::toggle_sort();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let ui = crate::state::ui();
        let first = unsafe { Rwidget_get_child(ui.orphan_list, 0) };
        assert_eq!(group_title(first), "beta", "the largest group comes first");
        crate::orphans_view::toggle_sort();
        draw(vec![
            orphan("alpha", "/home/u/small", 5),
            orphan("beta", "/home/u/big", 900),
            orphan("alpha", "/home/u/mid", 100),
        ]);
        crate::orphans_view::toggle_sort();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let alpha = unsafe { Rwidget_get_child(ui.orphan_list, 1) };
        assert_eq!(group_title(alpha), "alpha");
        let rows = group_rows(alpha);
        let first = unsafe { text(Rcheckbox_get_text(rows[0])) };
        assert!(
            first.contains("/home/u/mid"),
            "largest first inside the group: {first}"
        );
        crate::orphans_view::toggle_sort();
        unsafe { Rwindow_destroy(window) };
    });
}

/// The Enter key answers the cleanup question that is open, exactly like
/// its button: the card comes up, Enter takes it, and the operation ends
/// on the result card with the folder reported.
pub(super) fn enter_answers_the_cleanup_question() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        draw(vec![orphan("alpha", "/home/u/.config/one", 10)]);
        let ui = crate::state::ui();
        let action = cstr("app.orphans.ok");
        unsafe { Raction_fire(action.as_ptr(), R_INVALID_ID) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the question did not come up"
        );
        let action = cstr("app.confirm.enter");
        unsafe { Raction_fire(action.as_ptr(), R_INVALID_ID) };
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_COLLAPSED,
            "Enter did not take the question"
        );
        // The folder does not exist on this machine, so the re-check
        // refuses it and the result card reports the failure.
        // The worker re-checks the folder against the installed set of
        // this machine, which takes as long as it takes; wait for the card
        // the way the removal checks wait for their answer.
        let mut shown = false;
        for _ in 0..600 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(std::time::Duration::from_millis(10));
            if unsafe { Rwidget_get_visibility(ui.result_root) } == R_VISIBLE {
                shown = true;
                break;
            }
        }
        let status = unsafe { text(Rlabel_get_text(ui.status)) };
        let body0 = unsafe { text(Rlabel_get_text(ui.result_body)) };
        assert!(
            shown,
            "the result card never came up; status={status:?} body={body0:?} run_cancel={} job={:?}",
            unsafe { Rwidget_get_visibility(ui.run_cancel) },
            crate::state::state().lock().unwrap().job
        );
        let body = unsafe { text(Rlabel_get_text(ui.result_body)) };
        assert!(body.contains("/home/u/.config/one"), "{body}");
        unsafe { Rwindow_destroy(window) };
    });
}

/// A click on the dimmed background closes the cleanup dialog, like its
/// Cancel button does, and moves nothing.
pub(super) fn a_click_on_the_dimmed_background_closes_the_cleanup() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        draw(vec![orphan("alpha", "/home/u/.config/one", 10)]);
        let ui = crate::state::ui();
        unsafe { Rwidget_set_visibility(ui.orphans_root, R_VISIBLE) };
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        super::click_at(window, 30.0, 30.0);
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.orphans_root) },
            R_COLLAPSED,
            "a click on the background did not close the cleanup"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

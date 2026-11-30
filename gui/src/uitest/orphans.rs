//! Test of the grouped list of leftover folders.

use std::path::PathBuf;

use raven::*;

use super::with_library;

fn orphan(app: &str, path: &str) -> crate::state::Orphan {
    crate::state::Orphan {
        app: app.to_string(),
        path: PathBuf::from(path),
        size_kb: 1,
        size_known: true,
        kept: false,
        possible: false,
        reason: None,
    }
}

/// Folders of one application are drawn together under one heading, even
/// when the scan found them apart.
pub(super) fn a_folder_of_each_application_gets_one_heading() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.orphans = Some(crate::state::Orphans {
                list: vec![
                    orphan("alpha", "/home/u/.config/one"),
                    orphan("beta", "/home/u/.config/two"),
                    orphan("alpha", "/home/u/.cache/three"),
                ],
            });
        }
        crate::fill_orphans();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let ui = crate::state::ui();
        let count = unsafe { Rwidget_get_child_count(ui.orphan_list) };
        assert_eq!(
            count, 5,
            "two headings and three folders were expected: {count}"
        );
        for (child, expected) in [(0, "alpha"), (3, "beta")] {
            let label = unsafe { Rwidget_get_child(ui.orphan_list, child) };
            let shown = unsafe { text(Rlabel_get_text(label)) };
            assert_eq!(shown, expected, "the heading of a group is wrong");
        }
        unsafe { Rwindow_destroy(window) };
    });
}

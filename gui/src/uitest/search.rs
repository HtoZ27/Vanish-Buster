//! Tests of the search bar against the columns of the table.

use raven::*;

use super::{fake_packages, focus_search, press, type_text, with_library};

/// The search keeps only rows whose visible columns match. A word that only
/// appears in the summary (not a column of the table) used to keep three
/// rows for "program" even though no name showed it.
pub(super) fn the_search_only_matches_visible_columns() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();
        focus_search(window);
        type_text(window, "program");
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        {
            let guard = crate::state::state().lock().unwrap();
            assert_eq!(guard.query, "program");
            assert!(
                guard.rows.is_empty(),
                "rows with only a summary match are still shown: {:?}",
                guard
                    .rows
                    .iter()
                    .map(|&index| guard.packages[index].name.as_str())
                    .collect::<Vec<_>>()
            );
        }

        // Clear the box and search a name that is shown.
        for _ in 0..7 {
            press(window, R_KEY_BACKSPACE, 0);
        }
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        focus_search(window);
        type_text(window, "TUX");
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let guard = crate::state::state().lock().unwrap();
        let names: Vec<&str> = guard
            .rows
            .iter()
            .map(|&index| guard.packages[index].name.as_str())
            .collect();
        assert_eq!(names, vec!["tuxpaint"], "the visible name did not match");
        drop(guard);
        unsafe { Rwindow_destroy(window) };
    });
}

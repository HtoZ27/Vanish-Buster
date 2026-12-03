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

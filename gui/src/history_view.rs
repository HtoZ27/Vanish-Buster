//! The actions of the history dialog: the restore of the last cleanup and
//! the button that opens the Trash of the desktop.
//!
//! The restore moves files out of the Trash, so it runs in the background and
//! refuses to start while another operation is busy. The core also takes the
//! removal lock for the move itself, which keeps a terminal removal away from
//! the same Trash even when the window is idle.

use crate::{fill_history, i18n, post_to_ui, set_busy, set_status, state};

/// Bring back the folders of the last cleanup from the trash.
pub(crate) fn restore_last_cleanup() {
    if state::state().lock().unwrap().job != state::Job::Idle {
        set_status(i18n::get("error.advice.running").to_string());
        return;
    }
    set_busy(true);
    crate::in_background(|| {
        let message = match vanish_buster_core::trash::restore_last() {
            Ok(0) => i18n::get("history.nothing_to_restore").to_string(),
            Ok(count) => i18n::get("history.restored").replacen("{}", &count.to_string(), 1),
            Err(error) => i18n::get("history.restore.failed").replacen("{}", &error, 1),
        };
        let entries = vanish_buster_core::history::entries(200).unwrap_or_default();
        post_to_ui(move || {
            set_busy(false);
            fill_history(&entries);
            set_status(message);
        });
    });
}

/// Open the Trash of the desktop in the file manager of the desktop.
///
/// `gio` takes its verb first, `xdg-open` takes only the target. The URI is
/// the Trash view of the desktop; the folder under the data directory would
/// show the internal `files` and `info` folders instead.
pub(crate) fn open_trash_folder() {
    crate::in_background(|| {
        for tool in ["gio", "xdg-open"] {
            if vanish_buster_core::proc::which(tool).is_none() {
                continue;
            }
            let mut command = std::process::Command::new(tool);
            if tool == "gio" {
                command.arg("open");
            }
            let _ = command.arg("trash:///").spawn();
            return;
        }
    });
}

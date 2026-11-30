//! The leftover folders of the cleanup dialog, one group per application.
//!
//! A flat list of folders asked the user to work out which application each
//! one belonged to. The application now has a heading above its folders. The
//! folders keep the order of the scan inside the group, and their state index
//! is unchanged, so a tick still belongs to the same folder.

use std::os::raw::c_void;

use raven::*;

use crate::state;

/// Draw the folders, with a heading the first time each application appears.
pub fn fill(list: &[state::Orphan]) {
    let ui = state::ui();
    crate::clear_children(ui.orphan_list);

    // The order of first appearance is the order of the scan. Folders of one
    // application are drawn together even when the scan found them apart.
    let mut apps: Vec<&str> = Vec::new();
    for orphan in list {
        if !apps.contains(&orphan.app.as_str()) {
            apps.push(orphan.app.as_str());
        }
    }
    for app in apps {
        let heading = cstr(app);
        let label = unsafe { Rlabel_create(heading.as_ptr()) };
        if label != R_INVALID_ID {
            unsafe {
                Rwidget_add_class(label, cstr("eyebrow").as_ptr());
                Rwidget_add_child(ui.orphan_list, label);
            }
        }
        for (index, orphan) in list.iter().enumerate() {
            if orphan.app != app {
                continue;
            }
            let text = cstr(&crate::orphan_row_text(orphan));
            let checkbox = unsafe { Rcheckbox_create(text.as_ptr()) };
            if checkbox == R_INVALID_ID {
                continue;
            }
            unsafe {
                Rwidget_add_class(checkbox, cstr("row").as_ptr());
                Rcheckbox_set_checked(checkbox, if orphan.kept { 0 } else { 1 });
                Rcheckbox_set_changed_callback(
                    checkbox,
                    Some(crate::on_orphan_toggled),
                    (index + 1) as *mut c_void,
                );
                Rwidget_add_child(ui.orphan_list, checkbox);
            }
        }
    }

    unsafe {
        Rwidget_set_visibility(
            ui.orphan_no,
            if list.is_empty() {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
    let mut note = if list.is_empty() {
        String::new()
    } else {
        crate::i18n::get("orphans.note").replacen("{}", &list.len().to_string(), 1)
    };
    if list.iter().any(|orphan| orphan.possible) {
        note.push('\n');
        note.push_str(crate::i18n::get("orphans.possible"));
    }
    state::set_text(ui.orphan_note, &note);
    crate::refresh_orphan_summary();
    crate::refresh_maintenance_buttons();
}

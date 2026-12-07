//! The leftover folders of the cleanup dialog, one group per application.
//!
//! A flat list of folders asked the user to work out which application each
//! one belonged to. Every application now has an expandable heading above
//! its folders: the group opens and closes without losing the ticks, and the
//! folders can be sorted by size inside it. The state index of a folder is
//! unchanged, so a tick still belongs to the same folder.

use std::collections::HashMap;
use std::os::raw::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use raven::*;

use crate::state;

/// True when the folders are sorted by size, largest first.
static SORT_BY_SIZE: AtomicBool = AtomicBool::new(false);

/// The expanded state of every group, kept while the sizes arrive.
static EXPANDED: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// The checkbox of every state index, so a measured size can rewrite its own
/// row without redrawing the groups.
static ROWS: Mutex<Option<HashMap<usize, Rid>>> = Mutex::new(None);

/// The checkbox of one folder, when the list is drawn.
pub fn row(index: usize) -> Option<Rid> {
    ROWS.lock().unwrap().as_ref()?.get(&index).copied()
}

/// Flip the size sort and redraw the list.
pub fn toggle_sort() {
    let on = !SORT_BY_SIZE.load(Ordering::Relaxed);
    SORT_BY_SIZE.store(on, Ordering::Relaxed);
    update_sort_button(on);
    crate::fill_orphans();
}

/// The label of the sort button carries the direction while the sort is on,
/// so the choice is visible and not only remembered.
fn update_sort_button(on: bool) {
    let ui = state::ui();
    let window = unsafe { Rwidget_get_window(ui.orphan_list) };
    if window == R_INVALID_ID {
        return;
    }
    let button = unsafe { Rwidget_find(window, cstr("orphan_sort").as_ptr()) };
    if button == R_INVALID_ID {
        return;
    }
    let label = crate::i18n::get("orphans.sort_size");
    let text = sort_label(label, on);
    unsafe { Rbutton_set_text(button, cstr(&text).as_ptr()) };
}

/// The label of the button: the direction is shown only while the sort is on.
fn sort_label(label: &str, on: bool) -> String {
    if on {
        format!("{label} \u{2193}")
    } else {
        label.to_string()
    }
}

/// Draw the folders, one expandable group per application.
pub fn fill(list: &[state::Orphan]) {
    let ui = state::ui();
    update_sort_button(SORT_BY_SIZE.load(Ordering::Relaxed));
    crate::clear_children(ui.orphan_list);
    *ROWS.lock().unwrap() = Some(HashMap::new());

    let sort_by_size = SORT_BY_SIZE.load(Ordering::Relaxed);
    // The order of first appearance is the order of the scan. Folders of one
    // application are drawn together even when the scan found them apart.
    let mut apps: Vec<&str> = Vec::new();
    for orphan in list {
        if !apps.contains(&orphan.app.as_str()) {
            apps.push(orphan.app.as_str());
        }
    }
    if sort_by_size {
        // The group with the largest folder comes first.
        apps.sort_by_key(|app| {
            list.iter()
                .filter(|orphan| orphan.app == *app)
                .map(|orphan| rank(orphan))
                .max()
                .unwrap_or((0, 0))
        });
        apps.reverse();
    }

    for app in apps {
        let mut indices: Vec<usize> = list
            .iter()
            .enumerate()
            .filter(|(_, orphan)| orphan.app == app)
            .map(|(index, _)| index)
            .collect();
        if sort_by_size {
            indices.sort_by(|&a, &b| rank(&list[b]).cmp(&rank(&list[a])));
        }
        let expanded = EXPANDED
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .get(app)
            .copied()
            .unwrap_or(true);
        let title = cstr(app);
        let expander = unsafe { Rwidget_create(R_WIDGET_EXPANDER) };
        if expander == R_INVALID_ID {
            continue;
        }
        unsafe {
            Rexpander_set_title(expander, title.as_ptr());
            Rexpander_set_expanded(expander, if expanded { 1 } else { 0 });
            Rexpander_set_changed_callback(expander, Some(on_group_changed), std::ptr::null_mut());
            Rwidget_add_child(ui.orphan_list, expander);
        }
        let group = unsafe { Rwidget_create(R_WIDGET_VBOX) };
        if group == R_INVALID_ID {
            continue;
        }
        for index in indices {
            let orphan = &list[index];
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
                Rwidget_add_child(group, checkbox);
            }
            if let Some(rows) = ROWS.lock().unwrap().as_mut() {
                rows.insert(index, checkbox);
            }
        }
        unsafe { Rwidget_add_child(expander, group) };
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

/// The sort key of a folder: measured folders by size, unmeasured last.
fn rank(orphan: &state::Orphan) -> (u8, u64) {
    if orphan.size_known {
        (1, orphan.size_kb)
    } else {
        (0, 0)
    }
}

/// Remember whether a group was opened or closed.
unsafe extern "C" fn on_group_changed(expander: Rid, expanded: i32, _user: *mut c_void) {
    let title = unsafe { text(Rexpander_get_title(expander)) };
    EXPANDED
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(title, expanded != 0);
}

#[cfg(test)]
mod tests {
    use super::sort_label;

    #[test]
    fn the_sort_button_says_the_direction_only_while_it_is_on() {
        assert_eq!(sort_label("Sort by size", false), "Sort by size");
        assert_eq!(sort_label("Sort by size", true), "Sort by size \u{2193}");
    }
}

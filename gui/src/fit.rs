//! The scrollable part of a dialog follows the height of the window.
//!
//! A long list must never push the options and the buttons under it outside
//! the screen: the list scrolls, the rest of the dialog stays in place.

use raven::*;

use crate::state;

/// Cap the scroll area of `widget` so the rest of its dialog keeps `reserved`
/// logical units, between `least` and `most`.
fn cap(widget: Rid, height: i32, reserved: i32, least: i32, most: i32) {
    let max = (height - reserved).clamp(least, most);
    let name = cstr("MaxHeight");
    let value = cstr(&max.to_string());
    unsafe { Rwidget_set_attribute(widget, name.as_ptr(), value.as_ptr()) };
}

/// The folders of the cleanup dialog: its heading, footer and margins keep
/// about 230 logical units.
pub fn orphans(height: i32) {
    cap(state::ui().orphans_content, height, 230, 120, 520);
}

/// The removal question: the cleanup options and the two buttons keep about
/// 350 logical units, enough for the note under the boxes.
pub fn confirm(height: i32) {
    let widget = unsafe { Rwidget_find(state::ui().window, cstr("confirm_content").as_ptr()) };
    cap(widget, height, 350, 120, 430);
}

/// Fit the removal question to the window as it is now.
pub fn confirm_now() {
    let (mut width, mut height) = (0, 0);
    unsafe { Rwindow_get_size(state::ui().window, &mut width, &mut height) };
    confirm(height);
}

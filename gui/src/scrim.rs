//! A click on the dimmed background of a dialog closes it like its Cancel
//! button.
//!
//! The background is a Border, which fires no click action, so an event
//! callback is registered instead. The look of the background is unchanged.
//! Only a left press that starts and ends on the same visible background,
//! inside its bounds, closes the dialog. The window event hook forgets a
//! press whose release lands anywhere else, so a stale press can never close
//! a dialog that opens later, such as on a double click in the list.

use std::os::raw::{c_char, c_void};
use std::sync::{Mutex, OnceLock};

use raven::*;

/// The left press waiting for its release.
#[derive(Clone, Copy)]
struct Press {
    widget: Rid,
    window: Rid,
}

fn pending() -> &'static Mutex<Option<Press>> {
    static PENDING: OnceLock<Mutex<Option<Press>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}

/// Forget a press that did not end in a click on its own background.
pub(crate) fn clear() {
    if let Ok(mut slot) = pending().lock() {
        *slot = None;
    }
}

/// Whether a window point lies inside the laid-out rectangle of the widget.
fn inside(widget: Rid, x: f32, y: f32) -> bool {
    let (mut rect_x, mut rect_y, mut width, mut height) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    unsafe { Rwidget_get_rect(widget, &mut rect_x, &mut rect_y, &mut width, &mut height) };
    width > 0.0
        && height > 0.0
        && x >= rect_x
        && y >= rect_y
        && x < rect_x + width
        && y < rect_y + height
}

/// Watch every input event of the window before the widgets receive it.
///
/// Each new press or key starts a new gesture, and a release that lands on
/// anything other than the pressed background clears the pending press at
/// once. The callback of the background itself sees the release only when
/// it really falls on that background.
unsafe extern "C" fn on_window_event(window: Rid, event: *const REvent, _data: *mut c_void) -> i32 {
    if event.is_null() {
        return 0;
    }
    let event = unsafe { &*event };
    match event.type_ {
        R_EVENT_MOUSE_DOWN | R_EVENT_KEY_DOWN => clear(),
        R_EVENT_MOUSE_UP => {
            let press = pending().lock().ok().and_then(|slot| *slot);
            if let Some(press) = press {
                let root = unsafe { Rwindow_get_content(window) };
                let hit = if root == R_INVALID_ID {
                    R_INVALID_ID
                } else {
                    unsafe { Rwidget_hit_test(root, event.x, event.y) }
                };
                if event.button != R_MOUSE_LEFT || press.window != window || hit != press.widget {
                    clear();
                }
            }
        }
        _ => {}
    }
    0
}

/// The click callback of one dimmed background.
///
/// `action` is the Cancel action of the dialog, kept in the user data.
unsafe extern "C" fn on_scrim_event(widget: Rid, event: *const REvent, action: *mut c_void) -> i32 {
    if event.is_null() || action.is_null() {
        return 0;
    }
    let event = unsafe { &*event };
    if event.button != R_MOUSE_LEFT || event.clicks < 1 || !inside(widget, event.x, event.y) {
        return 0;
    }
    if event.type_ == R_EVENT_MOUSE_DOWN {
        if let Ok(mut slot) = pending().lock() {
            *slot = Some(Press {
                widget,
                window: event.window,
            });
        }
        return 0;
    }
    if event.type_ != R_EVENT_MOUSE_UP {
        return 0;
    }
    let matched = match pending().lock() {
        Ok(mut slot) => match *slot {
            Some(press) if press.widget == widget && press.window == event.window => {
                *slot = None;
                true
            }
            _ => false,
        },
        Err(_) => false,
    };
    if matched {
        unsafe { Raction_fire(action as *const c_char, R_INVALID_ID) };
        return 1;
    }
    0
}

/// Give the dimmed background of one dialog the click of its Cancel action.
///
/// The name is the bytes of the action with one trailing zero, not a `c"..."`
/// literal: the declared minimum Rust version is 1.70, and `c"..."` needs 1.77.
pub(crate) fn bind(window: Rid, name: &str, action: &'static [u8]) {
    let widget = widget_find(window, name);
    if widget == R_INVALID_ID {
        return;
    }
    let action =
        std::ffi::CStr::from_bytes_with_nul(action).expect("an action name with one trailing zero");
    unsafe {
        Rwidget_set_event_callback(widget, Some(on_scrim_event), action.as_ptr() as *mut c_void)
    };
}

/// Clear presses left by an earlier window and install the event hook.
pub(crate) fn watch(window: Rid) {
    clear();
    unsafe { Rwindow_set_event_hook(window, Some(on_window_event), std::ptr::null_mut()) };
}

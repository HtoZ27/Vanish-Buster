//! The control of a running operation: the token that stops it at the next
//! step, the button that asks for the stop, and the Enter key of the
//! dialogs.
//!
//! Stopping is cooperative (see `vanish_buster_core::cancel`): the token is
//! checked between commands, and a package manager transaction that is
//! already running finishes. The button says exactly that in its tooltip,
//! so asking for a stop never promises an interruption the program cannot
//! safely make.

use std::sync::{Mutex, OnceLock};

use raven::*;
use vanish_buster_core::cancel::CancelToken;

use crate::{i18n, set_status, state};

/// The token of the operation that runs now, and whether the question that
/// is open would be refused if it were answered.
struct Control {
    token: Option<CancelToken>,
    confirm_refused: bool,
}

fn control() -> &'static Mutex<Control> {
    static CONTROL: OnceLock<Mutex<Control>> = OnceLock::new();
    CONTROL.get_or_init(|| {
        Mutex::new(Control {
            token: None,
            confirm_refused: false,
        })
    })
}

/// Begin an operation: a fresh token replaces the one of the last run, so a
/// stop asked for during an earlier removal cannot stop this one. A token
/// still active would belong to a running operation; it is cancelled before
/// the new one takes its place, so the older worker cannot keep running
/// unnoticed.
pub(crate) fn begin() -> CancelToken {
    begin_in(control())
}

fn begin_in(control: &Mutex<Control>) -> CancelToken {
    let token = CancelToken::new();
    let mut guard = control.lock().unwrap();
    if let Some(previous) = guard.token.take() {
        previous.cancel();
    }
    guard.token = Some(token.clone());
    guard.confirm_refused = false;
    token
}

/// True while an operation holds a token.
pub(crate) fn is_active() -> bool {
    control().lock().unwrap().token.is_some()
}

/// Forget the token of the finished operation.
pub(crate) fn clear() {
    control().lock().unwrap().token = None;
}

/// Remember whether the open question refuses its own confirmation, so the
/// Enter key cannot do what the disabled button does not.
pub(crate) fn set_confirm_refused(refused: bool) {
    control().lock().unwrap().confirm_refused = refused;
}

/// Ask the running operation to stop at its next step.
pub(crate) fn request_cancel() {
    let active = {
        let guard = control().lock().unwrap();
        if let Some(token) = &guard.token {
            token.cancel();
        }
        guard.token.is_some()
    };
    if active {
        set_status(i18n::get("run.cancel.requested").to_string());
    }
}

/// Show the stop button of the bottom bar.
pub(crate) fn show_button() {
    unsafe { Rwidget_set_visibility(state::ui().run_cancel, R_VISIBLE) };
}

/// Take the stop button of the bottom bar away.
pub(crate) fn hide_button() {
    unsafe { Rwidget_set_visibility(state::ui().run_cancel, R_COLLAPSED) };
}

/// The Enter key: answer the dialog that is open, nothing else.
///
/// Enter outside a dialog keeps its meaning in the list and in the search
/// field. Inside the confirmation card it confirms only when the button
/// could be clicked: not while the answer is being prepared, and not when
/// the removal is refused.
pub(crate) fn activate_enter() {
    let ui = state::ui();
    let confirm_open = unsafe { Rwidget_get_visibility(ui.confirm_root) } == R_VISIBLE;
    if confirm_open {
        let refused = control().lock().unwrap().confirm_refused;
        let is_remove = {
            let guard = state::state().lock().unwrap();
            matches!(guard.pending, Some(crate::state::Pending::Remove { .. }))
        };
        if is_remove && refused {
            return;
        }
        crate::confirm_pending();
        return;
    }
    if unsafe { Rwidget_get_visibility(ui.kernels_root) } == R_VISIBLE {
        crate::confirm_kernels();
        return;
    }
    if unsafe { Rwidget_get_visibility(ui.orphans_root) } == R_VISIBLE {
        crate::confirm_orphans();
    }
}

/// The Escape key: close the question of a removal, or empty the search.
///
/// Nothing dangerous is ever behind the key: it only takes the program a
/// step back.
pub(crate) fn escape() {
    let (pending, kernels, orphans) = {
        let guard = crate::state::state().lock().unwrap();
        (
            guard.pending.is_some(),
            guard.kernels.is_some(),
            guard.orphans.is_some(),
        )
    };
    if pending {
        crate::cancel_pending();
        return;
    }
    if crate::run_control::is_active() {
        crate::run_control::request_cancel();
        return;
    }
    if kernels {
        crate::cancel_kernels();
        return;
    }
    if orphans {
        crate::cancel_orphans();
        return;
    }
    {
        let ui = crate::state::ui();
        if unsafe { Rwidget_get_visibility(ui.history_root) } == R_VISIBLE {
            crate::hide_history();
            return;
        }
    }
    let ui = crate::state::ui();
    if unsafe { Rwidget_get_visibility(ui.lang_root) } == R_VISIBLE {
        crate::hide_languages();
        return;
    }
    let text = unsafe { text(Rtext_input_get_text(ui.search)) };
    if text.is_empty() {
        return;
    }
    let empty = cstr("");
    unsafe { Rtext_input_set_text(ui.search, empty.as_ptr()) };
    {
        let mut guard = crate::state::state().lock().unwrap();
        guard.query.clear();
        crate::state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(ui.table, -1) };
    crate::refresh_sources();
    crate::refresh_table();
    crate::refresh_details();
    crate::refresh_status();
}

/// Show the panel that asks for a confirmation.
pub(crate) fn show_confirm() {
    crate::scrim::clear();
    let ui = crate::state::ui();
    crate::fit::confirm_now();
    unsafe {
        Rwidget_set_visibility(ui.confirm_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        Rwidget_focus(ui.confirm_cancel);
        // The words of the question are written while the panel is hidden.
        // A fresh layout and paint are needed or a control whose place
        // changes with the language keeps the pixels of its old place.
        Rwidget_invalidate(ui.confirm_root);
    }
}

/// Hide the panel that asks for a confirmation.
pub(crate) fn hide_confirm() {
    crate::scrim::clear();
    let ui = crate::state::ui();
    unsafe {
        Rwidget_set_visibility(ui.confirm_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
        Rwidget_focus(ui.search);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second operation replaces the token of the first, and the older
    /// token is stopped instead of being left behind unnoticed.
    #[test]
    fn a_new_operation_cancels_the_previous_token() {
        let control = Mutex::new(Control {
            token: None,
            confirm_refused: false,
        });
        let first = begin_in(&control);
        assert!(!first.is_cancelled());
        assert!(control.lock().unwrap().token.is_some());
        let second = begin_in(&control);
        assert!(first.is_cancelled(), "the older operation was left running");
        assert!(!second.is_cancelled());
        assert!(!control
            .lock()
            .unwrap()
            .token
            .as_ref()
            .unwrap()
            .is_cancelled());
    }
}

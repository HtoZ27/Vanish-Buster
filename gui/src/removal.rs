//! The question that asks for a removal.
//!
//! The card is drawn at once; the package managers answer in a thread of
//! their own, and the window never waits for them.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use raven::*;
use vanish_buster_core::backends::Backend;
use vanish_buster_core::pkg::{Package, RemoveOpts};

use crate::confirm;
use crate::i18n;
use crate::settings;
use crate::state::{self, Pending};
use crate::{
    estimate_freed_kb, hide_confirm_cmd, in_background, post_to_ui, purge_note, set_busy,
    show_confirm, PREPARING, REMOVAL_SEQ,
};

mod preview;
use preview::Preview;

/// What each package manager can do, as last read while the managers were
/// free. The snapshot is kept because a worker holding them must not make
/// the cleanup options vanish for one click.
static CAPS: Mutex<Option<HashMap<String, (bool, bool)>>> = Mutex::new(None);

/// Read what the managers can do from the backends loaded now, without
/// waiting for a worker. `None` while the managers are busy.
fn read_capabilities(
    backends: &Mutex<Vec<Box<dyn Backend>>>,
) -> Option<HashMap<String, (bool, bool)>> {
    let guard = backends.try_lock().ok()?;
    let mut caps = HashMap::new();
    for backend in guard.iter() {
        caps.insert(
            backend.id().to_string(),
            (backend.supports_purge(), backend.supports_clean_deps()),
        );
    }
    Some(caps)
}

/// What each package manager can do, following the loaded backends.
fn capabilities() -> HashMap<String, (bool, bool)> {
    if let Some(fresh) = read_capabilities(state::backends()) {
        *CAPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
        return fresh;
    }
    CAPS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Read what the managers can do while no worker holds them.
pub(crate) fn warm() {
    capabilities();
}

/// Ask the user to confirm the removal of these packages.
///
/// `restore` allows the saved cleanup tick of the backend to be restored,
/// and is true only when the question is opened afresh: toggling a box asks
/// for the same question again and must keep the choice of the user.
pub(crate) fn show(packages: Vec<Package>, purge: bool, deps: bool, restore: bool) {
    let backends = state::backends().clone();
    let caps = capabilities();
    let mut purge_supported = true;
    let mut deps_supported = true;
    for package in &packages {
        if let Some((purge, deps)) = caps.get(package.backend) {
            purge_supported &= *purge;
            deps_supported &= *deps;
        }
    }
    let purge = purge && purge_supported;
    let deps = deps && deps_supported;

    let seq = REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    PREPARING.store(true, Ordering::SeqCst);
    state::state().lock().unwrap().pending = Some(Pending::Remove {
        packages: packages.clone(),
        purge,
        deps,
    });
    // The card is drawn at once; Cancel works while the answer is prepared.
    let ui = state::ui();
    let count = packages.len();
    state::set_text(ui.confirm_title, i18n::get("confirm.title"));
    state::set_text(ui.confirm_selected, i18n::get("confirm.selected"));
    let body = match (count > 1, purge) {
        (false, false) => i18n::get("confirm.body.remove").to_string(),
        (false, true) => i18n::get("confirm.body.purge").to_string(),
        (true, false) => i18n::get("confirm.body.many").replace("{count}", &count.to_string()),
        (true, true) => i18n::get("confirm.body.many.purge").replace("{count}", &count.to_string()),
    };
    state::set_text(ui.confirm_body, &body);
    state::set_text(ui.confirm_sim, i18n::get("progress.select"));
    let cleanup_visible = if purge_supported || deps_supported {
        R_VISIBLE
    } else {
        R_COLLAPSED
    };
    let purge_visible = if purge_supported {
        R_VISIBLE
    } else {
        R_COLLAPSED
    };
    let deps_visible = if deps_supported {
        R_VISIBLE
    } else {
        R_COLLAPSED
    };
    unsafe {
        Rwidget_set_enabled(ui.confirm_ok, 0);
        // A box waits for the answer before it can ask another one.
        Rwidget_set_enabled(ui.confirm_purge, 0);
        Rwidget_set_enabled(ui.confirm_deps, 0);
        Rwidget_set_visibility(ui.confirm_freed_row, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_cleanup, cleanup_visible);
        Rwidget_set_visibility(ui.confirm_note, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_purge, purge_visible);
        Rwidget_set_visibility(ui.confirm_deps, deps_visible);
        Rwidget_set_visibility(ui.confirm_warn_box, R_COLLAPSED);
    }
    hide_confirm_cmd();
    show_confirm();
    set_busy(true);
    let purge_changes = purge_supported;
    let deps_changes = deps_supported;
    in_background(move || {
        let mut deps = deps;
        let mut preview = preview::gather(
            &backends,
            &packages,
            RemoveOpts {
                purge,
                deps,
                assume_yes: true,
            },
        );
        // A saved tick is restored only when the question opens afresh and
        // only when the answer reports no shared library. The plan decides
        // what the flag can see: once it names a kept library the tick stays
        // off, even if the backend remembers it.
        if restore
            && !deps
            && deps_supported
            && packages
                .iter()
                .any(|p| settings::deps_for(p.backend, &preview.kept_broken))
        {
            let restored = preview::gather(
                &backends,
                &packages,
                RemoveOpts {
                    purge,
                    deps: true,
                    assume_yes: true,
                },
            );
            if restored.kept_broken.is_empty() {
                deps = true;
                preview = restored;
            }
        }

        // The reported size is used; an unknown size is measured on disk.
        // The measurement can walk a folder, so it is done here and not on
        // the thread that draws the window.
        let freed_kb: u64 = packages.iter().map(estimate_freed_kb).sum();
        post_to_ui(move || {
            // A newer question is being prepared, and it owns the dialog now.
            if REMOVAL_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            PREPARING.store(false, Ordering::SeqCst);
            set_busy(false);
            if let Some(Pending::Remove { deps: saved, .. }) =
                state::state().lock().unwrap().pending.as_mut()
            {
                *saved = deps;
            }

            let Preview {
                commands,
                affected,
                dependents,
                kept_broken,
                cleanup,
                paths,
                scopes,
                errors,
                complete,
            } = preview;
            let ui = state::ui();
            if !dependents.is_empty() {
                // The title and the first line must not ask to confirm a
                // removal that is refused: the card says at once that the
                // removal will not run and why.
                state::set_text(ui.confirm_title, i18n::get("confirm.dependents.title"));
                state::set_text(ui.confirm_body, i18n::get("confirm.dependents.body"));
            }
            let freed_text = confirm::freed(freed_kb, &cleanup, &paths, &packages, deps);
            state::set_text(ui.confirm_freed, &freed_text);
            unsafe {
                Rwidget_set_visibility(
                    ui.confirm_freed_row,
                    if freed_text.is_empty() {
                        R_COLLAPSED
                    } else {
                        R_VISIBLE
                    },
                );
            }
            // Every command is written, wrapped to its box and kept whole
            // for a right-to-left window; the list scrolls when it is long.
            let commands_text = if commands.is_empty() {
                i18n::get("confirm.none").to_string()
            } else {
                confirm::command_block(&commands)
            };
            state::set_text(ui.confirm_cmd, &commands_text);

            let (simulation, warning) = confirm::texts(confirm::Texts {
                packages: &packages,
                affected: &affected,
                dependents: &dependents,
                kept_broken: &kept_broken,
                cleanup: &cleanup,
                paths: &paths,
                complete,
                errors: &errors,
                deps,
                backend: packages
                    .first()
                    .map(|package| package.backend)
                    .unwrap_or(""),
            });
            state::set_text(ui.confirm_sim, &simulation);
            state::set_text(ui.confirm_warn, &warning);
            let refused = !errors.is_empty() || commands.is_empty() || !dependents.is_empty();
            crate::run_control::set_confirm_refused(refused);

            // The cleanup options stay where they are: a box is never taken
            // away under the pointer of the user. The command line says what
            // the chosen options really do.
            let cleanup_options = purge_changes || deps_changes;
            // The note tells what the options really do: a backend without a
            // purge option must not be told that settings and data would be
            // removed. When the cleanup of the dependencies is ticked, the
            // note names every dependency that goes with the removal, so the
            // user sees the list next to the option that asks for it.
            let mut note_parts: Vec<String> = Vec::new();
            if purge && purge_changes {
                note_parts.push(purge_note(&scopes).to_string());
            }
            if deps && deps_changes {
                if cleanup.is_empty() {
                    note_parts.push(i18n::get("confirm.note.deps.none").to_string());
                } else {
                    note_parts.push(format!(
                        "{} {}",
                        i18n::get("confirm.note.deps.list"),
                        cleanup.join(", ")
                    ));
                }
            }
            let note = note_parts.join("\n");
            state::set_text(ui.confirm_note, &note);
            unsafe {
                Rwidget_set_visibility(
                    ui.confirm_cleanup,
                    if cleanup_options {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_note,
                    if !note.is_empty() {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_purge,
                    if purge_changes {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_deps,
                    if deps_changes { R_VISIBLE } else { R_COLLAPSED },
                );
                Rwidget_set_visibility(
                    ui.confirm_warn_box,
                    if warning.is_empty() {
                        R_COLLAPSED
                    } else {
                        R_VISIBLE
                    },
                );
                Rwidget_set_enabled(ui.confirm_ok, if refused { 0 } else { 1 });
                Rwidget_set_enabled(ui.confirm_purge, if purge_changes { 1 } else { 0 });
                Rwidget_set_enabled(ui.confirm_deps, if deps_changes { 1 } else { 0 });
                Rcheckbox_set_checked(ui.confirm_purge, if purge_changes && purge { 1 } else { 0 });
                Rcheckbox_set_checked(ui.confirm_deps, if deps_changes && deps { 1 } else { 0 });
            }
            hide_confirm_cmd();
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use vanish_buster_core::proc::Cmd;

    struct Fake {
        id: &'static str,
        purge: bool,
        deps: bool,
    }

    impl Backend for Fake {
        fn id(&self) -> &'static str {
            self.id
        }
        fn label(&self) -> &'static str {
            "Fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn list(&self) -> Result<Vec<Package>, String> {
            Ok(Vec::new())
        }
        fn remove_cmds(&self, _pkg: &Package, _opts: RemoveOpts) -> Vec<Cmd> {
            Vec::new()
        }
        fn supports_purge(&self) -> bool {
            self.purge
        }
        fn supports_clean_deps(&self) -> bool {
            self.deps
        }
    }

    /// The capabilities follow the backends that are loaded now, and the
    /// last snapshot is used while a worker holds them.
    #[test]
    fn capabilities_follow_the_loaded_backends() {
        let backends: Mutex<Vec<Box<dyn Backend>>> = Mutex::new(vec![Box::new(Fake {
            id: "fake",
            purge: false,
            deps: true,
        })]);
        let first = read_capabilities(&backends).expect("the managers are free");
        assert_eq!(first.get("fake"), Some(&(false, true)));
        *backends.lock().unwrap() = vec![Box::new(Fake {
            id: "fake",
            purge: true,
            deps: false,
        })];
        let second = read_capabilities(&backends).expect("the managers are free");
        assert_eq!(second.get("fake"), Some(&(true, false)));
        let held = backends.lock().unwrap();
        assert!(read_capabilities(&backends).is_none());
        drop(held);
    }
}

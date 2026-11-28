//! The question that asks for a removal.
//!
//! The card is drawn at once; the package managers answer in a thread of
//! their own, and the window never waits for them.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use raven::*;
use vanish_buster_core::pkg::{Package, RemoveOpts};

use crate::confirm;
use crate::i18n;
use crate::settings;
use crate::state::{self, Pending};
use crate::{
    estimate_freed_kb, hide_confirm_cmd, in_background, post_to_ui, purge_note, set_busy,
    show_confirm, wrap_command, PREPARING, REMOVAL_SEQ,
};

/// What each package manager can do, read once before any worker holds
/// the backends.
fn capabilities() -> &'static HashMap<String, (bool, bool)> {
    static CAPS: OnceLock<HashMap<String, (bool, bool)>> = OnceLock::new();
    CAPS.get_or_init(|| {
        let mut caps = HashMap::new();
        if let Ok(guard) = state::backends().lock() {
            for backend in guard.iter() {
                caps.insert(
                    backend.id().to_string(),
                    (backend.supports_purge(), backend.supports_clean_deps()),
                );
            }
        }
        caps
    })
}

/// Read what the managers can do while no worker holds them.
pub(crate) fn warm() {
    capabilities();
}

/// Ask the user to confirm the removal of these packages.
pub(crate) fn show(packages: Vec<Package>, purge: bool, deps: bool) {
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
    let deps =
        (deps || packages.iter().any(|p| settings::deps_for(p.backend, &[]))) && deps_supported;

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
    in_background(move || {
        let (
            commands,
            affected,
            dependents,
            kept_broken,
            cleanup,
            paths,
            scopes,
            errors,
            purge_changes,
            deps_changes,
            complete,
        ) = {
            let guard = backends.lock().unwrap();
            let mut commands: Vec<String> = Vec::new();
            // The extra files and launchers that a backend names.
            let mut affected: Vec<String> = Vec::new();
            // Programs that would go only because they depend on the choice.
            let mut dependents: Vec<String> = Vec::new();
            // Programs that stay installed but may stop working.
            let mut kept_broken: Vec<String> = Vec::new();
            // Unused dependencies, told apart from the consequences.
            let mut cleanup: Vec<String> = Vec::new();
            // Home folders that move to the trash.
            let mut paths: Vec<String> = Vec::new();
            // What the purge option of every chosen backend really removes.
            let mut scopes: Vec<vanish_buster_core::backends::PurgeScope> = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            let mut complete = true;
            let opts = RemoveOpts {
                purge,
                deps,
                assume_yes: true,
            };
            let purge_changes = purge_supported;
            let deps_changes = deps_supported;

            // One simulation per package manager, not per package.
            let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
            for package in &packages {
                if !guard.iter().any(|backend| backend.id() == package.backend) {
                    errors.push(i18n::get("error.no_backend").to_string());
                    continue;
                }
                match groups.iter_mut().find(|(id, _)| *id == package.backend) {
                    Some((_, list)) => list.push(package.clone()),
                    None => groups.push((package.backend, vec![package.clone()])),
                }
            }

            for (id, group) in &groups {
                let Some(backend) = guard.iter().find(|backend| backend.id() == *id) else {
                    errors.push(i18n::get("error.no_backend").to_string());
                    continue;
                };
                let chosen = match vanish_buster_core::backends::preview_with_data(
                    backend.as_ref(),
                    group,
                    opts,
                ) {
                    Ok(preview) => preview,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                complete &= chosen.complete;
                commands.extend(chosen.commands);
                // One folder is named once, even across two backends.
                for path in chosen.paths {
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                let scope = backend.purge_scope();
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
                let requested: Vec<&str> = group
                    .iter()
                    .flat_map(|pkg| [pkg.name.as_str(), pkg.display.as_str(), pkg.removal_spec()])
                    .collect();
                let paths: Vec<&str> = group.iter().filter_map(|pkg| pkg.path.as_deref()).collect();
                for name in chosen.affected {
                    // The chosen packages are already on the card.
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                        || name.starts_with("everything inside ")
                        || name.starts_with("the launcher ")
                        || name == "unknown"
                    {
                        continue;
                    }
                    if !affected.contains(&name) && !cleanup.contains(&name) {
                        affected.push(name);
                    }
                }
                for name in chosen.dependents {
                    // A dependent is a different program; name it once.
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                        || name.starts_with("everything inside ")
                        || name.starts_with("the launcher ")
                        || name == "unknown"
                    {
                        continue;
                    }
                    if !dependents.contains(&name)
                        && !affected.contains(&name)
                        && !cleanup.contains(&name)
                    {
                        dependents.push(name);
                    }
                }
                for name in chosen.kept_broken {
                    if requested.iter().any(|wanted| *wanted == name)
                        || dependents.contains(&name)
                        || kept_broken.contains(&name)
                    {
                        continue;
                    }
                    kept_broken.push(name);
                }
                for name in chosen.cleanup {
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                    {
                        continue;
                    }
                    if !cleanup.contains(&name) {
                        cleanup.push(name);
                    }
                }
            }
            (
                commands,
                affected,
                dependents,
                kept_broken,
                cleanup,
                paths,
                scopes,
                errors,
                purge_changes,
                deps_changes,
                complete,
            )
        };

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
            // Every command is written; the list scrolls when it is long.
            let commands_text = if commands.is_empty() {
                i18n::get("confirm.none").to_string()
            } else {
                // A command can be longer than the box: its words are put
                // on lines that fit, so no part of it is hidden under an
                // edge. The command itself is untouched.
                commands
                    .iter()
                    .map(|command| wrap_command(command, 72))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            state::set_text(ui.confirm_cmd, &commands_text);

            let (simulation, warning) = confirm::texts(
                &packages,
                &affected,
                &dependents,
                &kept_broken,
                &cleanup,
                &paths,
                complete,
                &errors,
                deps,
                packages
                    .first()
                    .map(|package| package.backend)
                    .unwrap_or(""),
            );
            state::set_text(ui.confirm_sim, &simulation);
            state::set_text(ui.confirm_warn, &warning);
            let refused = !errors.is_empty() || commands.is_empty() || !dependents.is_empty();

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

//! What the package managers would do for the question, gathered away from
//! the thread that draws the window.

use vanish_buster_core::pkg::{Package, RemoveOpts};

use crate::i18n;
use crate::state::BackendSet;

/// The facts of one question, before the card can show its answer.
#[derive(Default)]
pub(super) struct Preview {
    pub commands: Vec<String>,
    pub affected: Vec<String>,
    pub dependents: Vec<String>,
    pub kept_broken: Vec<String>,
    pub cleanup: Vec<String>,
    pub paths: Vec<String>,
    pub scopes: Vec<vanish_buster_core::backends::PurgeScope>,
    pub errors: Vec<String>,
    pub complete: bool,
}

/// Ask every chosen package manager what the removal would do.
pub(super) fn gather(backends: &BackendSet, packages: &[Package], opts: RemoveOpts) -> Preview {
    let guard = backends.lock().unwrap();
    let mut preview = Preview {
        complete: true,
        ..Preview::default()
    };
    // One simulation per package manager, not per package.
    let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
    for package in packages {
        if !guard.iter().any(|backend| backend.id() == package.backend) {
            preview
                .errors
                .push(i18n::get("error.no_backend").to_string());
            continue;
        }
        match groups.iter_mut().find(|(id, _)| *id == package.backend) {
            Some((_, list)) => list.push(package.clone()),
            None => groups.push((package.backend, vec![package.clone()])),
        }
    }

    for (id, group) in &groups {
        let Some(backend) = guard.iter().find(|backend| backend.id() == *id) else {
            preview
                .errors
                .push(i18n::get("error.no_backend").to_string());
            continue;
        };
        let chosen =
            match vanish_buster_core::backends::preview_with_data(backend.as_ref(), group, opts) {
                Ok(preview) => preview,
                Err(error) => {
                    preview.errors.push(error);
                    continue;
                }
            };
        preview.complete &= chosen.complete;
        preview.commands.extend(chosen.commands);
        // One folder is named once, even across two backends.
        for path in chosen.paths {
            if !preview.paths.contains(&path) {
                preview.paths.push(path);
            }
        }
        let scope = backend.purge_scope();
        if !preview.scopes.contains(&scope) {
            preview.scopes.push(scope);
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
            if !preview.affected.contains(&name) && !preview.cleanup.contains(&name) {
                preview.affected.push(name);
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
            if !preview.dependents.contains(&name)
                && !preview.affected.contains(&name)
                && !preview.cleanup.contains(&name)
            {
                preview.dependents.push(name);
            }
        }
        for name in chosen.kept_broken {
            if requested.iter().any(|wanted| *wanted == name)
                || preview.dependents.contains(&name)
                || preview.kept_broken.contains(&name)
            {
                continue;
            }
            preview.kept_broken.push(name);
        }
        for name in chosen.cleanup {
            if requested.iter().any(|wanted| *wanted == name)
                || paths.iter().any(|wanted| *wanted == name)
            {
                continue;
            }
            if !preview.cleanup.contains(&name) {
                preview.cleanup.push(name);
            }
        }
    }
    preview
}

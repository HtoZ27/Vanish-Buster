//! Why a program that stays installed may stop working.
//!
//! A removal question names the programs that stay on the machine but lose
//! a library they need. The reason is read from the dependency fields of the
//! installed packages: one `dpkg-query` read answers for all of them. Asking
//! `apt-cache` once for every dependent costs a fraction of a second each,
//! so a package with two hundred dependents made the question wait for more
//! than a minute before it could be drawn.

use std::collections::HashMap;

use crate::proc::capture;

/// The names the chosen packages provide, such as `p7zip-full` for `7zip`.
pub fn provided_names(name: &str) -> Vec<String> {
    let Ok(out) = capture("dpkg-query", &["-W", "-f=${Provides}", name]) else {
        return Vec::new();
    };
    text_provides(&out)
}

fn text_provides(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|provided| {
            provided
                .split_whitespace()
                .next()
                .unwrap_or(provided)
                .to_string()
        })
        .collect()
}

/// The dependency edges of every installed package, in one read.
///
/// The status is checked so that a package that is only half installed, or
/// removed but still configured, is never taken as installed.
pub fn installed_edges() -> Option<HashMap<String, Vec<String>>> {
    let out = capture(
        "dpkg-query",
        &[
            "-W",
            "-f=${db:Status-Abbrev}\\t${Package}\\t${Depends}\\t${PreDepends}\\n",
        ],
    )
    .ok()?;
    Some(parse_edges(&out))
}

fn parse_edges(out: &str) -> HashMap<String, Vec<String>> {
    let mut edges: HashMap<String, Vec<String>> = HashMap::new();
    for line in out.lines() {
        let mut fields = line.split('\t');
        let status = fields.next().unwrap_or("");
        if !status.starts_with('i') && !status.starts_with('h') {
            continue;
        }
        let name = fields.next().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let mut dependencies: Vec<String> = Vec::new();
        for field in fields {
            for group in field.split(',') {
                // `a | b`: either one may be the package that is installed.
                for alternative in group.split('|') {
                    let alternative = alternative.trim();
                    // The version range is not part of the name, and the
                    // architecture is only a qualifier of it.
                    let alternative = alternative.split('(').next().unwrap_or("").trim();
                    let alternative = alternative.split(':').next().unwrap_or("").trim();
                    if alternative.is_empty() || alternative.starts_with('<') {
                        continue;
                    }
                    if !dependencies.iter().any(|seen| seen == alternative) {
                        dependencies.push(alternative.to_string());
                    }
                }
            }
        }
        edges.insert(name.to_string(), dependencies);
    }
    edges
}

/// The removed program that one installed program needs.
pub fn reason(dependent: &str, removed: &[String], edges: &HashMap<String, Vec<String>>) -> String {
    // With one removed program there is nothing to look up: every dependent
    // needs that one. This is the common case, and it used to cost one
    // `apt-cache` call per dependent.
    if let [only] = removed {
        return only.clone();
    }
    if let Some(dependencies) = edges.get(dependent) {
        for name in removed {
            if dependencies.iter().any(|dependency| dependency == name) {
                return name.clone();
            }
        }
    }
    removed
        .first()
        .cloned()
        .unwrap_or_else(|| "the removed program".to_string())
}

/// Tell the aliases of the choice from the applications that need it.
///
/// An alias is a name the chosen package provides, such as `p7zip-full` for
/// `7zip`: it is the same program under an older name and goes with it. An
/// application that merely needs the choice stays on the machine; it is
/// named so the user knows it may stop working.
pub fn split(
    requested: &[String],
    dependents: &[String],
    scoped: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut provided: Vec<String> = Vec::new();
    for name in requested {
        for alias in provided_names(name) {
            if !provided.contains(&alias) && alias != *name {
                provided.push(alias);
            }
        }
    }
    let (aliases, kept_names) = classify(dependents, scoped, &provided);
    let mut removed = requested.to_vec();
    for name in aliases.iter().chain(scoped.iter()) {
        if !removed.contains(name) {
            removed.push(name.clone());
        }
    }
    // The dependency map is read only when more than one program goes: with
    // one, the reason of every dependent is already known.
    let mut edges: Option<HashMap<String, Vec<String>>> = None;
    let kept = kept_names
        .into_iter()
        .map(|name| {
            let reason = match removed.as_slice() {
                [only] => only.clone(),
                _ => {
                    let map = edges.get_or_insert_with(|| installed_edges().unwrap_or_default());
                    reason(&name, &removed, map)
                }
            };
            format!("{name} — needs {reason}")
        })
        .collect();
    (aliases, kept)
}

/// Tell the aliases of the choice from the applications that need it, with
/// the names the choice provides already known.
fn classify(
    dependents: &[String],
    scoped: &[String],
    provided: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut aliases: Vec<String> = Vec::new();
    let mut kept_names: Vec<String> = Vec::new();
    for name in dependents {
        if scoped.iter().any(|scoped| scoped == name) {
            continue;
        }
        if provided.contains(name) {
            if !aliases.contains(name) {
                aliases.push(name.clone());
            }
        } else if !kept_names.contains(name) {
            kept_names.push(name.clone());
        }
    }
    (aliases, kept_names)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn one_removed_name_is_the_reason_of_every_dependent() {
        let removed = vec!["adwaita-icon-theme".to_string()];
        let reason = reason("xterm", &removed, &HashMap::new());
        assert_eq!(reason, "adwaita-icon-theme");
    }

    #[test]
    fn the_reason_is_the_name_the_program_really_needs() {
        let removed = vec!["liba".to_string(), "libb".to_string()];
        let mut edges = HashMap::new();
        edges.insert("program".to_string(), vec!["libb".to_string()]);
        assert_eq!(reason("program", &removed, &edges), "libb");
    }

    #[test]
    fn an_unknown_edge_falls_back_to_the_first_name() {
        let removed = vec!["liba".to_string(), "libb".to_string()];
        assert_eq!(reason("program", &removed, &HashMap::new()), "liba");
    }

    #[test]
    fn the_edges_are_read_from_the_dependency_fields() {
        let out = "ii \tgit\tlibc6 (>= 2.34), zlib1g | libz\t\n\
                   rc \tgone\tlibc6\n\
                   ii \tgit-man\t\n";
        let edges = parse_edges(out);
        assert_eq!(
            edges.get("git"),
            Some(&vec![
                "libc6".to_string(),
                "zlib1g".to_string(),
                "libz".to_string(),
            ])
        );
        assert!(
            !edges.contains_key("gone"),
            "a removed package is not installed"
        );
        assert_eq!(edges.get("git-man"), Some(&Vec::new()));
    }

    #[test]
    fn the_provided_names_are_split_at_the_comma() {
        assert_eq!(
            text_provides("p7zip-full (= 16.02), 7zip "),
            vec!["p7zip-full".to_string(), "7zip".to_string()]
        );
        assert!(text_provides("").is_empty());
    }

    #[test]
    fn a_provided_name_is_an_alias_and_another_program_stays() {
        let dependents = vec!["p7zip-full".to_string(), "file-roller".to_string()];
        let (aliases, kept) = classify(&dependents, &[], &["p7zip-full".to_string()]);
        assert_eq!(aliases, vec!["p7zip-full".to_string()]);
        assert_eq!(kept, vec!["file-roller".to_string()]);
    }

    #[test]
    fn a_scoped_package_is_neither_an_alias_nor_a_warning() {
        let dependents = vec!["git-man".to_string(), "file-roller".to_string()];
        let scoped = vec!["git-man".to_string()];
        let (aliases, kept) = classify(&dependents, &scoped, &[]);
        assert!(aliases.is_empty());
        assert_eq!(kept, vec!["file-roller".to_string()]);
    }

    /// One package with 220 dependents used to hold the window for 86
    /// seconds. The reason of each one now comes from a single read and is
    /// named in one pass; this check keeps that cost bounded.
    #[test]
    fn two_hundred_dependents_are_named_in_one_pass() {
        let mut query = String::new();
        for i in 0..320 {
            let need = if i < 220 {
                "adwaita-icon-theme"
            } else {
                "libc6"
            };
            query.push_str(&format!("ii \tprogram-{i}\t{need}\t\n"));
        }
        let removed = vec!["adwaita-icon-theme".to_string()];
        let dependents: Vec<String> = (0..220).map(|i| format!("program-{i}")).collect();

        let started = Instant::now();
        let edges = parse_edges(&query);
        let kept: Vec<String> = dependents
            .iter()
            .map(|name| format!("{name} — needs {}", reason(name, &removed, &edges)))
            .collect();
        let elapsed = started.elapsed();

        assert_eq!(edges.len(), 320);
        assert_eq!(kept.len(), 220);
        assert!(
            kept.iter()
                .all(|line| line.ends_with("needs adwaita-icon-theme")),
            "a dependent was given the wrong reason"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "naming 220 dependents took {elapsed:?}"
        );
    }
}

//! The words of the confirmation card.
//!
//! Kept apart from the window so the three dependency groups, the three
//! freed numbers and the library edges can be tested without Raven.

use std::path::Path;

use vanish_buster_core::dependencies::{self, Gap};
use vanish_buster_core::orphans;
use vanish_buster_core::pkg::Package;
use vanish_buster_core::safety;
use vanish_buster_core::ui::human_size;

use crate::i18n;

/// The one line the freed-size row shows: the total and its three parts.
pub fn freed(
    selected_kb: u64,
    cleanup: &[String],
    paths: &[String],
    packages: &[Package],
    deps: bool,
) -> String {
    let dependency_kb = if deps {
        dependencies::kb_of(cleanup, packages)
    } else {
        0
    };
    let home_kb = paths
        .iter()
        .map(|path| orphans::folder_size_kb(Path::new(path)))
        .sum();
    let result = dependencies::Freed::new(selected_kb, dependency_kb, home_kb);
    if result.total_kb() == 0 {
        return String::new();
    }
    let breakdown = i18n::get("confirm.freed.breakdown")
        .replace("{deps}", &human_size(result.dependencies_kb))
        .replace("{home}", &human_size(result.home_kb));
    format!("{} · {}", human_size(result.total_kb()), breakdown)
}

/// Everything the confirmation card says about one removal: what the
/// preview found, the errors it refused with, the cleanup choice and the
/// manager whose words the gap note must speak.
#[derive(Default)]
pub struct Texts<'a> {
    pub packages: &'a [Package],
    pub affected: &'a [String],
    pub dependents: &'a [String],
    pub kept_broken: &'a [String],
    pub cleanup: &'a [String],
    pub paths: &'a [String],
    pub complete: bool,
    pub errors: &'a [String],
    pub deps: bool,
    pub backend: &'a str,
}

/// The simulation list and the warning box, in the language of the moment.
pub fn texts(input: Texts<'_>) -> (String, String) {
    let Texts {
        packages,
        affected,
        dependents,
        kept_broken,
        cleanup,
        paths,
        complete,
        errors,
        deps,
        backend,
    } = input;
    let mut lines: Vec<String> = Vec::new();
    let selected = packages
        .iter()
        .map(|package| package.label())
        .collect::<Vec<_>>()
        .join("   \u{2022} ");
    lines.push(format!("  \u{2022} {selected}"));
    for fact in facts(packages) {
        lines.push(format!("  \u{2022} {fact}"));
    }
    if !affected.is_empty() {
        lines.push(String::new());
        lines.push(i18n::get("confirm.also").to_string());
        for name in affected {
            lines.push(format!("  \u{2022} {name}"));
        }
    }
    if !cleanup.is_empty() {
        lines.push(String::new());
        let key = if deps {
            "confirm.cleanup.list"
        } else {
            "confirm.unused.list"
        };
        lines.push(i18n::get(key).to_string());
        for name in cleanup {
            lines.push(format!("  \u{2022} {name}"));
        }
    }
    if !paths.is_empty() {
        lines.push(String::new());
        lines.push(i18n::get("confirm.data.list").to_string());
        for path in paths {
            lines.push(format!("  \u{2022} {}", crate::bidi::ltr(path)));
        }
    }
    if affected.is_empty()
        && dependents.is_empty()
        && kept_broken.is_empty()
        && cleanup.is_empty()
        && complete
    {
        lines.push(String::new());
        lines.push(i18n::get("confirm.only").to_string());
    }

    let mut warning = String::new();
    if !complete {
        warning.push_str(i18n::get("confirm.incomplete"));
    }
    if !errors.is_empty() {
        if !warning.is_empty() {
            warning.push('\n');
        }
        warning.push_str(i18n::get("confirm.refused"));
        for error in errors {
            warning.push('\n');
            warning.push_str(error);
        }
    }
    let risky = packages
        .iter()
        .filter(|package| safety::removal_warning(package).is_some())
        .count();
    if risky > 0 {
        if !warning.is_empty() {
            warning.push('\n');
        }
        let key = if risky == 1 {
            "confirm.warning.risky.one"
        } else {
            "confirm.warning.risky"
        };
        warning.push_str(&i18n::get(key).replace("{count}", &risky.to_string()));
    }
    if !kept_broken.is_empty() {
        if !warning.is_empty() {
            warning.push('\n');
        }
        warning.push_str(i18n::get("confirm.kept_broken"));
        for name in kept_broken {
            warning.push_str("\n  \u{2022} ");
            warning.push_str(name);
        }
    }
    // The edge is the useful part: a program stays installed because one
    // named library would be needed by another program as well.
    for edge in dependencies::library_users(kept_broken) {
        if !warning.is_empty() {
            warning.push('\n');
        }
        for user in &edge.users {
            let line = i18n::get("confirm.library.edge")
                .replace("{program}", user)
                .replace("{library}", &edge.library);
            warning.push_str(&format!("  \u{2022} {line}"));
            warning.push('\n');
        }
    }
    if !dependents.is_empty() {
        if !warning.is_empty() {
            warning.push('\n');
        }
        warning.push_str(i18n::get("confirm.dependents.list"));
        for name in dependents {
            warning.push_str("\n  \u{2022} ");
            warning.push_str(name);
        }
        warning.push('\n');
        warning.push_str(i18n::get("confirm.dependents.blocked"));
    }
    // Say what this manager can and cannot know. A source without a graph
    // must never look as if it promised the whole consequence.
    let gap_key = match dependencies::gap_of(backend) {
        Gap::Solver => "confirm.gap.solver",
        Gap::ReverseOnly => "confirm.gap.reverse",
        Gap::None => "confirm.gap.none",
    };
    if !warning.is_empty() {
        warning.push('\n');
    }
    warning.push_str(i18n::get(gap_key));

    (lines.join("\n"), warning)
}

/// One fact line per chosen package: its exact name, its version, the
/// manager that owns it and its installed size.
///
/// The confirmation card names what will go; these lines say which
/// installation of it, from where, and how big it is, so two packages with
/// the same name are told apart before anything runs.
pub fn facts(packages: &[Package]) -> Vec<String> {
    packages
        .iter()
        .map(|package| {
            let mut parts = vec![package.label()];
            if !package.version.is_empty() {
                parts.push(package.version.clone());
            }
            parts.push(backend_name(package.backend).to_string());
            parts.push(if package.size_kb > 0 {
                human_size(package.size_kb)
            } else {
                "-".to_string()
            });
            parts.join(" \u{b7} ")
        })
        .collect()
}

/// The name of a package manager as a person reads it. An unknown
/// identifier is shown as it is: inventing a name for it would be worse.
fn backend_name(id: &str) -> &str {
    match id {
        "apt" => "APT",
        "dnf" => "DNF",
        "yum" => "YUM",
        "pacman" => "Pacman",
        "zypper" => "Zypper",
        "apk" => "APK",
        "flatpak" => "Flatpak",
        "snap" => "Snap",
        "appimage" => "AppImage",
        "manual" => "Manual",
        other => other,
    }
}

/// The commands of the card: each wrapped to fit its box and kept whole as
/// one left-to-right run, so a right-to-left window cannot reorder a path
/// or a flag inside it. The command itself is untouched.
pub fn command_block(commands: &[String]) -> String {
    commands
        .iter()
        .map(|command| crate::bidi::ltr(&wrap_command(command, 72)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The sentence that says what the selected purge option really removes.
///
/// A backend with a purge step of its own, a file-based backend whose settings
/// live only in the home and flatpak all purge different things; one sentence
/// that claimed the same for all of them would be false for two.
pub(crate) fn purge_note(scopes: &[vanish_buster_core::backends::PurgeScope]) -> String {
    use vanish_buster_core::backends::PurgeScope;

    fn sentence(scope: PurgeScope) -> &'static str {
        match scope {
            PurgeScope::ConfigAndHome => i18n::get("confirm.note.purge"),
            PurgeScope::Home => i18n::get("confirm.note.home"),
            PurgeScope::AppData => i18n::get("confirm.note.appdata"),
            PurgeScope::Snap => i18n::get("confirm.note.snap"),
        }
    }

    let mut unique: Vec<PurgeScope> = Vec::new();
    for scope in scopes {
        if !unique.contains(scope) {
            unique.push(*scope);
        }
    }
    // A selection that mixes package managers purges different things. Each
    // sentence stays true for its own programs; one sentence for all of them
    // would be wrong for at least one.
    unique
        .iter()
        .map(|scope| sentence(*scope))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Put the words of a command on lines that fit the box of the command.
///
/// The text of the command is not changed: only the places where a line
/// ends. A word that is longer than a line is cut, so it cannot run under
/// the edge of the box.
pub(crate) fn wrap_command(command: &str, max: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in command.split('\n') {
        let mut current = String::new();
        for word in line.split(' ') {
            let mut word = word;
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > max {
                lines.push(std::mem::take(&mut current));
            }
            while word.chars().count() > max {
                let cut = word
                    .char_indices()
                    .nth(max)
                    .map(|(index, _)| index)
                    .unwrap_or(word.len());
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                lines.push(word[..cut].to_string());
                word = &word[cut..];
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        lines.push(current);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unused_group_is_shown_only_without_the_cleanup_option() {
        let cleanup = vec!["libunused".to_string()];
        let packages = [];
        let (off, _) = texts(Texts {
            packages: &packages,
            cleanup: &cleanup,
            complete: true,
            backend: "apt",
            ..Default::default()
        });
        assert!(off.contains(i18n::get("confirm.unused.list")));
        let (on, _) = texts(Texts {
            packages: &packages,
            cleanup: &cleanup,
            complete: true,
            deps: true,
            backend: "apt",
            ..Default::default()
        });
        assert!(on.contains(i18n::get("confirm.cleanup.list")));
    }

    #[test]
    fn an_edge_names_both_the_program_and_the_library() {
        let kept = vec!["app-one — needs libshared".to_string()];
        let (_, warning) = texts(Texts {
            kept_broken: &kept,
            complete: true,
            backend: "dnf",
            ..Default::default()
        });
        assert!(warning.contains("app-one"), "{warning}");
        assert!(warning.contains("libshared"), "{warning}");
        assert!(
            warning.contains(i18n::get("confirm.gap.solver")),
            "{warning}"
        );
    }

    #[test]
    fn the_facts_name_the_version_the_manager_and_the_size() {
        let mut package = Package::new("dnf", "example");
        package.version = "1.2.3-4.fc40".to_string();
        package.size_kb = 2048;
        let facts = facts(std::slice::from_ref(&package));
        assert_eq!(facts.len(), 1);
        assert!(facts[0].contains("example"), "{}", facts[0]);
        assert!(facts[0].contains("1.2.3-4.fc40"), "{}", facts[0]);
        assert!(facts[0].contains("DNF"), "{}", facts[0]);
        assert!(facts[0].contains("2.0 MiB"), "{}", facts[0]);
        // The simulation carries the fact under the name.
        let (sim, _) = texts(Texts {
            packages: std::slice::from_ref(&package),
            complete: true,
            backend: "dnf",
            ..Default::default()
        });
        assert!(sim.contains("1.2.3-4.fc40"), "{sim}");
    }

    #[test]
    fn a_source_without_a_graph_says_so() {
        let (_, warning) = texts(Texts {
            complete: true,
            backend: "flatpak",
            ..Default::default()
        });
        assert!(warning.contains(i18n::get("confirm.gap.none")), "{warning}");
    }
}

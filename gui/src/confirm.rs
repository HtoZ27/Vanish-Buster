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

/// The simulation list and the warning box, in the language of the moment.
pub fn texts(
    packages: &[Package],
    affected: &[String],
    dependents: &[String],
    kept_broken: &[String],
    cleanup: &[String],
    paths: &[String],
    complete: bool,
    errors: &[String],
    deps: bool,
    backend: &str,
) -> (String, String) {
    let mut lines: Vec<String> = Vec::new();
    let selected = packages
        .iter()
        .map(|package| package.label())
        .collect::<Vec<_>>()
        .join("   \u{2022} ");
    lines.push(format!("  \u{2022} {selected}"));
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
            lines.push(format!("  \u{2022} {path}"));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unused_group_is_shown_only_without_the_cleanup_option() {
        let cleanup = vec!["libunused".to_string()];
        let packages = [];
        let (off, _) = texts(
            &packages,
            &[],
            &[],
            &[],
            &cleanup,
            &[],
            true,
            &[],
            false,
            "apt",
        );
        assert!(off.contains(i18n::get("confirm.unused.list")));
        let (on, _) = texts(
            &packages,
            &[],
            &[],
            &[],
            &cleanup,
            &[],
            true,
            &[],
            true,
            "apt",
        );
        assert!(on.contains(i18n::get("confirm.cleanup.list")));
    }

    #[test]
    fn an_edge_names_both_the_program_and_the_library() {
        let kept = vec!["app-one — needs libshared".to_string()];
        let (_, warning) = texts(&[], &[], &[], &kept, &[], &[], true, &[], false, "dnf");
        assert!(warning.contains("app-one"), "{warning}");
        assert!(warning.contains("libshared"), "{warning}");
        assert!(
            warning.contains(i18n::get("confirm.gap.solver")),
            "{warning}"
        );
    }

    #[test]
    fn a_source_without_a_graph_says_so() {
        let (_, warning) = texts(&[], &[], &[], &[], &[], &[], true, &[], false, "flatpak");
        assert!(warning.contains(i18n::get("confirm.gap.none")), "{warning}");
    }
}

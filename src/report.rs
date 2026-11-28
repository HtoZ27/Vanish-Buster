//! The dependency consequence of a removal, in one JSON field.
//!
//! The command line keeps one document per call. This module builds the
//! `report` object of a removal view from the same preview the window uses.

use std::path::Path;

use crate::backends::RemovalPreview;
use crate::dependencies::{self, Gap};
use crate::json;
use crate::orphans;
use crate::pkg::Package;

/// Build the JSON object that describes the three groups, the three freed
/// numbers, the library edges and the honesty note of one backend.
pub fn json(preview: &RemovalPreview, deps: bool, packages: &[Package], backend: &str) -> String {
    let impact = dependencies::Impact::from_preview(preview, deps);
    let selected_kb: u64 = packages.iter().map(|package| package.size_kb).sum();
    let dependency_kb = if deps {
        dependencies::kb_of(&preview.cleanup, packages)
    } else {
        0
    };
    let home_kb = preview
        .paths
        .iter()
        .map(|path| orphans::folder_size_kb(Path::new(path)))
        .sum();
    let freed = dependencies::Freed::new(selected_kb, dependency_kb, home_kb);
    let edges: Vec<String> = dependencies::library_users(&preview.kept_broken)
        .iter()
        .map(|edge| {
            format!(
                "{{\"library\":{},\"users\":{}}}",
                json::string(&edge.library),
                json::string_array(&edge.users)
            )
        })
        .collect();
    let gap = match dependencies::gap_of(backend) {
        Gap::Solver => "solver",
        Gap::ReverseOnly => "reverse",
        Gap::None => "none",
    };
    format!(
        "{{\"removed\":{},\"kept_shared\":{},\"unused\":{},\"blocked\":{},\"freed\":{{\"selected_kb\":{},\"dependencies_kb\":{},\"home_kb\":{},\"total_kb\":{}}},\"edges\":[{}],\"gap\":{}}}",
        json::string_array(&impact.removed),
        json::string_array(&impact.kept_shared),
        json::string_array(&impact.unused),
        json::boolean(impact.blocked),
        freed.selected_kb,
        freed.dependencies_kb,
        freed.home_kb,
        freed.total_kb(),
        edges.join(","),
        json::string(gap)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_groups_numbers_and_the_gap() {
        let mut preview = RemovalPreview {
            affected: vec!["libsingle".to_string()],
            kept_broken: vec!["other — needs libshared".to_string()],
            cleanup: vec!["libunused".to_string()],
            ..RemovalPreview::default()
        };
        let mut chosen = Package::new("apt", "libunused");
        chosen.size_kb = 20;
        let out = json(&preview, false, &[chosen.clone()], "apt");
        assert!(out.contains("\"unused\":[\"libunused\"]"), "{out}");
        assert!(out.contains("\"selected_kb\":20"), "{out}");
        assert!(out.contains("\"dependencies_kb\":0"), "{out}");
        assert!(out.contains("\"gap\":\"solver\""), "{out}");
        assert!(out.contains("libshared"), "{out}");

        let out = json(&preview, true, &[chosen], "apt");
        assert!(out.contains("\"dependencies_kb\":20"), "{out}");
        assert!(
            out.contains("\"removed\":[\"libsingle\",\"libunused\"]"),
            "{out}"
        );

        preview.dependents.push("not-chosen".to_string());
        let out = json(&preview, true, &[], "apk");
        assert!(out.contains("\"blocked\":true"), "{out}");
        assert!(out.contains("\"gap\":\"reverse\""), "{out}");
    }
}

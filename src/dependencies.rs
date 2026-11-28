//! The three groups of the dependency consequence, and the size they free.
//!
//! The package manager supplies the facts in a [`RemovalPreview`]: what it
//! would take with the choice, what it keeps because another program needs
//! it, and what becomes unused. This module only groups those facts for the
//! confirmation. It never guesses an edge the manager did not report.

use crate::backends::RemovalPreview;
use crate::pkg::Package;

/// The consequence of a removal, in the terms of the manager that will run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Impact {
    /// Packages that go with the choice, including the unused dependencies
    /// when the cleanup option is on.
    pub removed: Vec<String>,
    /// Packages that stay installed because another installed program needs
    /// them. They may stop working; the user is told before anything runs.
    pub kept_shared: Vec<String>,
    /// Packages that are unused but were not requested for removal. They are
    /// offered, not taken.
    pub unused: Vec<String>,
    /// True when the manager said the transaction would also take a program
    /// the user did not choose. Nothing may run in that case.
    pub blocked: bool,
}

impl Impact {
    /// Group the facts of a preview for the answer the user gave.
    ///
    /// `deps` is the cleanup checkbox. Turning it on moves the unused list
    /// into the removed list; it never hides a program kept for another user
    /// of the library, and it never turns a refusal into a success.
    pub fn from_preview(preview: &RemovalPreview, deps: bool) -> Impact {
        let mut impact = Impact {
            blocked: preview.blocked(),
            ..Impact::default()
        };
        for name in &preview.affected {
            push_once(&mut impact.removed, name);
        }
        for name in &preview.kept_broken {
            push_once(&mut impact.kept_shared, name);
            // A library can appear in both lists when the solver will keep it
            // for one program and the user asked to remove another. The
            // removed copy is the one that would run; keep the kept edge
            // visible as well, because the warning is about the survivor.
            impact.removed.retain(|removed| removed != name);
        }
        for name in &preview.cleanup {
            if deps {
                push_once(&mut impact.removed, name);
            } else {
                push_once(&mut impact.unused, name);
            }
        }
        impact
    }
}

fn push_once(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|entry| entry == name) {
        list.push(name.to_string());
    }
}

/// The three numbers the confirmation shows separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Freed {
    /// Size of the packages the user selected.
    pub selected_kb: u64,
    /// Size of the dependencies that go with them.
    pub dependencies_kb: u64,
    /// Size of the home folders that move to the trash.
    pub home_kb: u64,
}

impl Freed {
    pub fn new(selected_kb: u64, dependencies_kb: u64, home_kb: u64) -> Freed {
        Freed {
            selected_kb,
            dependencies_kb,
            home_kb,
        }
    }

    pub fn total_kb(&self) -> u64 {
        self.selected_kb + self.dependencies_kb + self.home_kb
    }
}

/// Sum the size of the named installations from an inventory.
///
/// A name that is no longer installed adds nothing: the confirmation must
/// not promise space that a stale preview counted.
pub fn kb_of(names: &[String], packages: &[Package]) -> u64 {
    let mut total = 0;
    for name in names {
        if let Some(package) = packages.iter().find(|package| {
            package.name == *name
                || package.display == *name
                || package.native_id == *name
                || package.label() == *name
        }) {
            total += package.size_kb;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(affected: &[&str], kept: &[&str], cleanup: &[&str]) -> RemovalPreview {
        RemovalPreview {
            affected: affected.iter().map(|name| name.to_string()).collect(),
            kept_broken: kept.iter().map(|name| name.to_string()).collect(),
            cleanup: cleanup.iter().map(|name| name.to_string()).collect(),
            ..RemovalPreview::default()
        }
    }

    #[test]
    fn a_dependency_needed_by_two_programs_is_kept_and_named() {
        // The solver says it will keep libshared for the other application.
        let impact = Impact::from_preview(&preview(&[], &["libshared", "other-app"], &[]), false);
        assert_eq!(impact.kept_shared, vec!["libshared", "other-app"]);
        assert!(impact.removed.is_empty());
        assert!(!impact.blocked);
    }

    #[test]
    fn a_dependency_needed_by_one_program_goes_with_the_choice() {
        let impact = Impact::from_preview(&preview(&["libsingle"], &[], &[]), true);
        assert_eq!(impact.removed, vec!["libsingle"]);
        assert!(impact.kept_shared.is_empty());
    }

    #[test]
    fn an_unused_dependency_is_offered_then_removed_with_the_option() {
        let plan = preview(&[], &[], &["libunused"]);
        let offered = Impact::from_preview(&plan, false);
        assert_eq!(offered.unused, vec!["libunused"]);
        assert!(offered.removed.is_empty());

        let taken = Impact::from_preview(&plan, true);
        assert!(taken.unused.is_empty());
        assert_eq!(taken.removed, vec!["libunused"]);
    }

    #[test]
    fn a_solver_refusal_is_never_hidden_by_the_cleanup_option() {
        let mut plan = preview(&[], &[], &["libunused"]);
        plan.dependents.push("not-chosen-app".to_string());
        for deps in [false, true] {
            let impact = Impact::from_preview(&plan, deps);
            assert!(impact.blocked, "a dependent must stop the transaction");
        }
    }

    #[test]
    fn a_library_in_both_lists_keeps_the_warning() {
        let impact =
            Impact::from_preview(&preview(&["libboth"], &["survivor", "libboth"], &[]), true);
        assert_eq!(impact.kept_shared, vec!["survivor", "libboth"]);
        assert!(!impact.removed.contains(&"libboth".to_string()));
    }

    #[test]
    fn the_same_package_is_counted_once() {
        let impact = Impact::from_preview(&preview(&["lib", "lib"], &[], &["lib"]), true);
        assert_eq!(impact.removed, vec!["lib"]);
    }

    #[test]
    fn freed_space_is_shown_as_three_numbers() {
        let freed = Freed::new(100, 20, 7);
        assert_eq!(freed.selected_kb, 100);
        assert_eq!(freed.dependencies_kb, 20);
        assert_eq!(freed.home_kb, 7);
        assert_eq!(freed.total_kb(), 127);
    }

    #[test]
    fn only_installed_packages_are_counted() {
        let mut chosen = Package::new("apt", "libunused");
        chosen.size_kb = 20;
        let mut other = Package::new("apt", "firefox");
        other.size_kb = 100;
        let names = vec!["libunused".to_string(), "gone".to_string()];

        assert_eq!(kb_of(&names, &[chosen, other]), 20);
    }
}

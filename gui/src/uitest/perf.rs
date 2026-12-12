//! The list at ten thousand rows: the filter, the sort and the cell build
//! stay fast enough that a very large inventory cannot freeze the window.

use std::time::Instant;

use raven::*;
use vanish_buster_core::pkg::Package;

use super::{settle, with_library};

/// Ten thousand packages go through the same rebuild the window runs when
/// the list is read again, and the table takes the resulting row count.
pub(super) fn ten_thousand_rows_rebuild_quickly() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        let packages: Vec<Package> = (0..10_000)
            .map(|index| {
                let mut package = Package::new("apt", format!("pkg-{index:05}"));
                package.version = "1.0-1".to_string();
                package.size_kb = 1024 + index as u64;
                package
            })
            .collect();
        let started = Instant::now();
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.packages = packages;
            crate::state::rebuild(&mut guard);
            assert_eq!(guard.rows.len(), 10_000);
            assert_eq!(guard.cells.len(), 10_000);
        }
        let rebuilt = started.elapsed();
        crate::refresh_table();
        settle();
        println!("10,000 rows rebuilt in {} ms", rebuilt.as_millis());
        assert!(
            rebuilt.as_secs() < 5,
            "rebuilding 10,000 rows took {rebuilt:?}"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

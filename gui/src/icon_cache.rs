//! The memory of the icons already found.
//!
//! Looking for the icon of a package asks its package manager and walks the
//! themes of icons, so a found path is remembered. A package without an icon
//! is not remembered: one can be installed or a theme can change while the
//! window stays open, and the next look should be able to find it.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The icon of `key`, looked for by `resolve` when it is not remembered.
pub(crate) fn cached(key: &str, resolve: impl FnOnce() -> Option<String>) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().unwrap().get(key) {
        return Some(found.clone());
    }
    let found = resolve()?;
    cache.lock().unwrap().insert(key.to_string(), found.clone());
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A package without an icon is asked again, and one that gains an icon
    /// later is not hidden by an old empty answer; a found icon is kept.
    #[test]
    fn a_missing_icon_is_asked_again_and_a_found_one_is_remembered() {
        static MISSING_CALLS: AtomicUsize = AtomicUsize::new(0);
        assert_eq!(
            cached("icon-cache-test-missing", || {
                MISSING_CALLS.fetch_add(1, Ordering::SeqCst);
                None
            }),
            None
        );
        assert_eq!(
            cached("icon-cache-test-missing", || {
                MISSING_CALLS.fetch_add(1, Ordering::SeqCst);
                None
            }),
            None
        );
        assert_eq!(MISSING_CALLS.load(Ordering::SeqCst), 2);
        assert_eq!(cached("icon-cache-test-later", || None), None);
        assert_eq!(
            cached("icon-cache-test-later", || Some(
                "/tmp/later.png".to_string()
            )),
            Some("/tmp/later.png".to_string())
        );
        assert_eq!(
            cached("icon-cache-test-later", || {
                panic!("a found icon was looked for again")
            }),
            Some("/tmp/later.png".to_string())
        );
    }
}

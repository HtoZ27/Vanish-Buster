//! The measured size of the selected package and the picture of its icon:
//! the parts of the details card that need a worker thread or a texture
//! cache, kept out of the window module.

use std::sync::{Mutex, OnceLock};

use raven::*;
use vanish_buster_core::pkg::Package;

use crate::{i18n, in_background, post_to_ui, state};

/// The place the package takes on the disk, measured when it is selected.
///
/// The size of the table is the number the package manager reports; this is
/// what the files really take, blocks and folders included. The measuring is
/// done in a thread of its own, because a package can hold thousands of
/// files, and it is only written when the same package is still selected.
pub(crate) fn show_disk_usage(package: &Package) {
    static MEASURED: OnceLock<Mutex<Option<(String, u64)>>> = OnceLock::new();
    let ui = state::ui();
    let wanted = state::AppState::key(package);

    // A package that was measured a moment ago keeps its number: walking a
    // big package again on every tick of a box would be wasted work. Only
    // the number is kept, never the written line: the line is written again
    // in the language of the moment.
    let measured = MEASURED.get_or_init(|| Mutex::new(None));
    {
        let guard = measured.lock().unwrap();
        if let Some((key, size)) = guard.as_ref() {
            if key == &wanted {
                let text = disk_text(*size);
                drop(guard);
                state::set_text(ui.d_disk, &text);
                return;
            }
        }
    }
    state::set_text(ui.d_disk, "");

    let package = package.clone();
    in_background(move || {
        if !still_selected(&wanted) {
            return;
        }
        let Some(size) = vanish_buster_core::disk::usage_kb(&package) else {
            return;
        };
        if size == 0 {
            return;
        }
        *measured.lock().unwrap() = Some((wanted.clone(), size));
        post_to_ui(move || {
            if !still_selected(&wanted) {
                return;
            }
            state::set_text(state::ui().d_disk, &disk_text(size));
        });
    });
}

/// The line that says how much room the files of a package take.
fn disk_text(size: u64) -> String {
    vanish_buster_core::ui::human_size(size)
}

/// True when the package is the one whose details are on the screen.
fn still_selected(wanted: &str) -> bool {
    let guard = state::state().lock().unwrap();
    guard
        .selected_package()
        .map(state::AppState::key)
        .is_some_and(|key| key == wanted)
}

/// The picture of a file, made once and kept.
///
/// The icons are visited one after the other when the rows are chosen: the
/// texture of an icon that was already read is kept, so that the same file is
/// never decoded twice. The cache is small, and the texture it drops is
/// destroyed, so that walking through a long list of packages does not grow
/// the memory of the program.
///
/// It returns nothing when the library cannot read the file: the card keeps
/// the first letter, which always works.
pub(crate) fn texture_of(path: &str) -> Option<Rid> {
    static CACHE: OnceLock<Mutex<Vec<(String, Rid)>>> = OnceLock::new();
    const KEPT: usize = 24;
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut cache = cache.lock().unwrap();

    // A picture that was read a moment ago is the first one to be used.
    if let Some(position) = cache.iter().position(|(kept, _)| kept == path) {
        let entry = cache.remove(position);
        let texture = entry.1;
        cache.push(entry);
        if unsafe { Rtexture_is_valid(texture) } != 0 {
            return Some(texture);
        }
        unsafe { Rtexture_destroy(texture) };
    }

    let file = cstr(path);
    let texture = unsafe { Rtexture_create_from_file(file.as_ptr()) };
    if texture == R_INVALID_ID || unsafe { Rtexture_is_valid(texture) } == 0 {
        return None;
    }
    if cache.len() >= KEPT {
        let (_, oldest) = cache.remove(0);
        unsafe { Rtexture_destroy(oldest) };
    }
    cache.push((path.to_string(), texture));
    Some(texture)
}

/// Write the numbers of the list: how many rows are shown, how many packages
/// the machine holds, and how many boxes are ticked.
///
/// Every number is written once: the list of the sources says how many
/// packages each package manager holds, and the details of the package say
/// what is ticked.
pub(crate) fn refresh_counts() {
    let ui = state::ui();
    let (shown, total, ticked) = {
        let guard = state::state().lock().unwrap();
        (guard.rows.len(), guard.packages.len(), guard.checked.len())
    };
    let mut text = if shown == total {
        // Every package is shown: the total is the number of the list.
        i18n::get("count.all").replace("{total}", &total.to_string())
    } else {
        i18n::get("count.shown")
            .replace("{shown}", &shown.to_string())
            .replace("{total}", &total.to_string())
    };
    if ticked > 0 {
        text.push_str(" \u{00B7} ");
        text.push_str(&i18n::get("count.ticked").replace("{count}", &ticked.to_string()));
    }
    state::set_text(ui.counts, &text);
}

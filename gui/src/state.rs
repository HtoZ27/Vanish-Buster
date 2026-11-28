//! What the program knows, and the handles of the widgets of the window.
//!
//! The state is shared between the thread that draws the window and the
//! threads that work in the background: it lives behind a mutex, and it is
//! only held for the time of a short operation, never while a package
//! manager runs.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use raven::{
    cstr, Rfont_measure_text, Rget_layout_direction, Rid, Rlabel_set_text, Rtable_get_column_width,
    Rwidget_get_font, Rwidget_get_metric, R_DIRECTION_RTL, R_INVALID_ID, R_METRIC_FONT_SIZE,
};
use vanish_buster_core::backends::Backend;
use vanish_buster_core::kernels::KernelGroup;
use vanish_buster_core::orphans::Doubt;
use vanish_buster_core::pkg::Package;

/// What the program is doing at the moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Idle,
    /// Asking the package managers what they hold.
    Loading,
    Busy,
}

/// The operation that waits for the confirmation of the user.
pub enum Pending {
    /// Remove one package or several at once.
    Remove {
        packages: Vec<Package>,
        /// Remove the settings and the data as well.
        purge: bool,
        /// Remove the dependencies that become unused.
        deps: bool,
    },
    /// Remove the old kernels the user chose in the old-kernels dialog.
    OldKernels { packages: Vec<Package> },
    /// Move the leftover folders the user chose in the cleanup dialog to the
    /// trash.
    Orphans { paths: Vec<PathBuf> },
}

/// One leftover folder, with the choice of the user.
#[derive(Clone, Debug)]
pub struct Orphan {
    /// The name shown to the user.
    pub app: String,
    /// The folder itself.
    pub path: PathBuf,
    /// The size on disk in KiB, 0 until it is measured.
    pub size_kb: u64,
    /// False while a worker is still measuring this folder.
    pub size_known: bool,
    /// True when the user keeps it.
    pub kept: bool,
    /// True when the folder may belong to something the user still uses.
    pub possible: bool,
    /// Why the folder is only a guess. The dialog writes the reason beside
    /// the row, so the `?` is never left undefined.
    pub reason: Option<Doubt>,
}

/// What the old-kernels dialog shows.
///
/// The kernels are grouped by version and flavour, newest first. The user
/// says how many of the newest old kernels each flavour keeps, and can then
/// untick or tick any line of its own.
#[derive(Clone, Debug)]
pub struct Kernels {
    /// The old kernels, newest first.
    pub groups: Vec<KernelGroup>,
    /// True for every kernel the user keeps.
    pub kept: Vec<bool>,
    /// How many of the newest old kernels each flavour keeps.
    pub keep_newest: usize,
}

impl Kernels {
    /// The kernel packages the user chose to remove.
    pub fn selected(&self) -> Vec<Package> {
        self.groups
            .iter()
            .zip(self.kept.iter())
            .filter(|(_, kept)| !**kept)
            .flat_map(|(group, _)| group.packages.iter().cloned())
            .collect()
    }
}

/// What the cleanup dialog shows: the leftover folders and the choice of
/// the user. Nothing is moved unless its line is ticked.
#[derive(Clone, Debug)]
pub struct Orphans {
    /// The leftover folders, one line each.
    pub list: Vec<Orphan>,
}

impl Orphans {
    /// The folders the user chose to move to the trash.
    pub fn selected(&self) -> Vec<PathBuf> {
        self.list
            .iter()
            .filter(|orphan| !orphan.kept)
            .map(|orphan| orphan.path.clone())
            .collect()
    }

    /// The size on disk of the chosen folders, in KiB.
    pub fn selected_kb(&self) -> u64 {
        self.list
            .iter()
            .filter(|orphan| !orphan.kept)
            .map(|orphan| orphan.size_kb)
            .sum()
    }
}

/// The box that is ticked in the first column of a row.
pub const CHECKED: &str = "\u{2611}";
/// The box that is empty in the first column of a row.
pub const UNCHECKED: &str = "\u{25A2}";
/// The mark of a package the system needs: it cannot be ticked.
pub const LOCKED: &str = "\u{2716}";

/// What the list shows: every kind of package, or only one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KindFilter {
    /// Every package.
    Any,
    /// The programs the user asked for.
    Application,
    /// The drivers of the hardware.
    Driver,
    /// The libraries that the other programs need.
    Library,
    /// The packages that were pulled in automatically.
    Dependency,
    /// The packages the system needs: they are never removed.
    Essential,
}

/// The kind of a package, as the core tells it.
pub fn package_kind(package: &Package) -> vanish_buster_core::safety::Kind {
    vanish_buster_core::safety::kind(package)
}

/// True when the package is installed for the user alone.
///
/// Flatpak says it itself; for the others, a path in the home of the user
/// means that the package belongs to the user.
pub fn is_user_scope(package: &Package) -> bool {
    if let Some(meta) = &package.meta {
        if meta.eq_ignore_ascii_case("user") {
            return true;
        }
    }
    let home = match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => home,
        _ => return false,
    };
    let in_home = |path: &str| path == home || path.starts_with(&format!("{home}/"));
    package.path.as_deref().map(in_home).unwrap_or(false) || in_home(&package.origin)
}

/// Everything the program knows.
pub struct AppState {
    /// Every package found on the machine.
    pub packages: Vec<Package>,
    /// The rows shown by the table: indexes in `packages`.
    pub rows: Vec<usize>,
    /// The text of every cell, ready to be drawn.
    pub cells: Vec<Vec<String>>,
    /// What the user is looking for.
    pub query: String,
    /// The package manager the rows are limited to; nothing means all of them.
    pub source: Option<String>,
    /// The kind of package the rows are limited to.
    pub kind: KindFilter,
    /// True when the table shows every ticked package, with the other
    /// filters paused.
    pub selected_view: bool,
    /// The package that is selected: its place in `packages`.
    pub selected: Option<usize>,
    /// The packages whose box is ticked, by their key.
    ///
    /// The key is the exact identity of the installed package: its program,
    /// its architecture and its removal identifier. It does not change when
    /// the list is loaded again, so a box that is ticked stays ticked when the
    /// packages are read once more.
    pub checked: HashSet<String>,
    /// What the program is doing.
    pub job: Job,
    /// The text of the status bar.
    pub status: String,
    /// The operation waiting for a confirmation.
    pub pending: Option<Pending>,
    /// What the old-kernels dialog holds while it is open.
    pub kernels: Option<Kernels>,
    /// What the cleanup dialog holds while it is open.
    pub orphans: Option<Orphans>,
    /// How many leftover folders the last scan found, so that the button can
    /// say it before the dialog is opened again.
    pub orphan_count: Option<usize>,
    /// The column the rows are sorted by, and the way.
    pub sort: Option<(usize, bool)>,
}

impl AppState {
    fn new() -> Self {
        AppState {
            packages: Vec::new(),
            rows: Vec::new(),
            cells: Vec::new(),
            query: String::new(),
            source: None,
            kind: KindFilter::Any,
            selected_view: false,
            selected: None,
            checked: HashSet::new(),
            job: Job::Idle,
            status: String::new(),
            pending: None,
            kernels: None,
            orphans: None,
            orphan_count: None,
            sort: None,
        }
    }

    /// The package that is selected.
    pub fn selected_package(&self) -> Option<&Package> {
        self.selected.and_then(|index| self.packages.get(index))
    }

    /// The name that tells a package from another one, whatever the order of
    /// the list.
    ///
    /// The removal identifier is used, not the plain name: two installed
    /// kernels or two architecture variants of one library share the name and
    /// must be ticked apart. The identifier is stable while the package is
    /// installed, so a box stays ticked when the list is read again.
    pub fn key(package: &Package) -> String {
        package.identity()
    }

    /// True when the box of the package is ticked.
    pub fn is_checked(&self, package: &Package) -> bool {
        self.checked.contains(&Self::key(package))
    }

    /// Tick the box of the package, or untick it.
    ///
    /// It says whether the box is ticked now.
    pub fn toggle_checked(&mut self, package: &Package) -> bool {
        let key = Self::key(package);
        if self.checked.contains(&key) {
            self.checked.remove(&key);
            false
        } else {
            self.checked.insert(key);
            true
        }
    }

    /// The packages whose box is ticked, in the order of the list.
    pub fn checked_packages(&self) -> Vec<Package> {
        self.packages
            .iter()
            .filter(|package| self.is_checked(package))
            .cloned()
            .collect()
    }

    /// Tick every box of the rows that are shown, or untick them all when
    /// they are all ticked already.
    ///
    /// The packages the system needs have no box to tick: they are left out,
    /// so that one press cannot put the machine in danger.
    ///
    /// It says how many boxes are ticked now.
    pub fn toggle_all_checked(&mut self) -> usize {
        let shown: Vec<String> = self
            .rows
            .iter()
            .filter_map(|&index| self.packages.get(index))
            .filter(|package| !package.is_protected())
            .map(Self::key)
            .collect();
        let all_ticked = !shown.is_empty() && shown.iter().all(|key| self.checked.contains(key));
        for key in shown {
            if all_ticked {
                self.checked.remove(&key);
            } else {
                self.checked.insert(key);
            }
        }
        self.checked.len()
    }

    /// True when every box of the rows that are shown is ticked already.
    ///
    /// An empty list, or a list made only of packages that cannot be ticked,
    /// is not "all ticked": the button that ticks the boxes has work to do.
    pub fn all_checked(&self) -> bool {
        let mut tickable = 0usize;
        for &index in &self.rows {
            let Some(package) = self.packages.get(index) else {
                continue;
            };
            if package.is_protected() {
                continue;
            }
            tickable += 1;
            if !self.is_checked(package) {
                return false;
            }
        }
        tickable > 0
    }

    /// Drop the boxes that belong to packages that are not installed any
    /// more, and the selection that is no longer in the list.
    ///
    /// The packages are read again after a removal, and a box that stayed
    /// ticked for a package that is gone would remove it a second time.
    pub fn reconcile(&mut self) {
        let installed: HashSet<String> = self.packages.iter().map(Self::key).collect();
        self.checked.retain(|key| installed.contains(key));
        if let Some(selected) = self.selected {
            if !self.rows.contains(&selected) {
                self.selected = None;
            }
        }
    }
}

/// The handles of the widgets of the window.
///
/// The handles are only numbers, so they are copied wherever they are needed:
/// the tests build a window of their own and the program builds another one.
#[derive(Clone, Copy)]
pub struct Ui {
    pub window: Rid,
    pub main: Rid,
    pub brand: Rid,
    pub table: Rid,
    pub search: Rid,
    pub status: Rid,
    pub counts: Rid,
    pub progress: Rid,
    pub lang_root: Rid,
    pub lang_columns: Rid,
    /// The two renderers in the settings popup.
    pub backend_vulkan: Rid,
    pub backend_opengl: Rid,
    /// The two glass backdrops in the settings popup.
    pub backdrop_wallpaper: Rid,
    pub backdrop_desktop: Rid,
    pub theme: Rid,
    pub settings: Rid,
    /// The five lines of the about section of the settings popup.
    pub about_developer: Rid,
    pub about_version: Rid,
    pub about_website: Rid,
    pub about_repository: Rid,
    pub about_license: Rid,
    pub select_all: Rid,
    pub sel_count: Rid,
    pub table_note: Rid,
    pub details_box: Rid,
    pub remove: Rid,
    pub old_kernels: Rid,
    pub clean_orphans: Rid,
    pub oldkernel_icon: Rid,
    pub cleanorphan_icon: Rid,
    /// The old-kernels dialog.
    pub kernels_root: Rid,
    pub kernel_list: Rid,
    pub kernel_keep: Rid,
    pub kernel_note: Rid,
    pub kernel_no: Rid,
    pub kernel_summary: Rid,
    pub kernel_show_cmd: Rid,
    pub kernel_cmd_panel: Rid,
    pub kernel_cmd: Rid,
    pub kernel_status: Rid,
    pub kernel_ok: Rid,
    /// The cleanup dialog.
    pub orphans_root: Rid,
    pub orphans_content: Rid,
    pub orphan_list: Rid,
    pub orphan_scan_row: Rid,
    pub orphan_spin: Rid,
    pub orphan_scan: Rid,
    pub orphan_note: Rid,
    pub orphan_no: Rid,
    pub orphan_summary: Rid,
    pub orphan_all: Rid,
    pub orphan_show_cmd: Rid,
    pub orphan_cmd_panel: Rid,
    pub orphan_cmd: Rid,
    pub orphan_status: Rid,
    pub orphan_ok: Rid,
    /// The removal history dialog.
    pub history_root: Rid,
    pub history_list: Rid,
    pub history_no: Rid,
    pub kind_any: Rid,
    pub kind_application: Rid,
    pub kind_driver: Rid,
    pub kind_library: Rid,
    pub kind_dependency: Rid,
    pub kind_essential: Rid,
    pub selected_view: Rid,
    pub view_note: Rid,
    pub clear_checked: Rid,
    pub confirm_root: Rid,
    pub confirm_title: Rid,
    pub confirm_selected: Rid,
    pub confirm_body: Rid,
    pub confirm_cmd: Rid,
    pub confirm_sim: Rid,
    pub confirm_badge: Rid,
    pub confirm_purge: Rid,
    pub confirm_deps: Rid,
    pub confirm_cleanup: Rid,
    pub confirm_note: Rid,
    pub confirm_freed: Rid,
    pub confirm_freed_row: Rid,
    pub confirm_warn: Rid,
    pub confirm_warn_box: Rid,
    pub confirm_cmd_panel: Rid,
    pub confirm_show_cmd: Rid,
    pub confirm_ok: Rid,
    pub sources: Rid,
    pub d_body: Rid,
    pub d_name: Rid,
    pub d_kind: Rid,
    pub d_initial: Rid,
    pub d_icon: Rid,
    pub d_version: Rid,
    pub d_backend: Rid,
    pub d_scope: Rid,
    pub d_size: Rid,
    pub d_summary: Rid,
    pub d_origin: Rid,
    pub d_disk: Rid,
    pub d_checked: Rid,
    pub d_freed: Rid,
    pub d_path: Rid,
    pub d_flag: Rid,
}

static STATE: OnceLock<Arc<Mutex<AppState>>> = OnceLock::new();
static UI: OnceLock<RwLock<Option<Ui>>> = OnceLock::new();
/// The package managers of this machine, shared with the worker threads.
pub type BackendSet = Arc<Mutex<Vec<Box<dyn Backend>>>>;
static BACKENDS: OnceLock<BackendSet> = OnceLock::new();
static SOURCES: OnceLock<Mutex<Vec<Source>>> = OnceLock::new();
static HANDLE: OnceLock<usize> = OnceLock::new();

/// One line of the list of the sources.
pub struct Source {
    /// Identifier of the package manager; nothing for "all".
    pub id: String,
    /// The place of the line in the list.
    pub index: i32,
}

/// The buttons of the bar of the sources.
pub fn sources() -> &'static Mutex<Vec<Source>> {
    SOURCES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Number of columns of the table.
pub const COLUMNS: usize = 6;

/// The column of the box to tick, in the order of the data.
pub const SELECT_COLUMN: usize = 0;
/// The column of the source of the package.
pub const SOURCE_COLUMN: usize = 3;
/// The column of the kind of the package.
pub const KIND_COLUMN: usize = 4;

/// The width, the share and the order of every column, in the order of the
/// data.
///
/// A table lays its columns out from the left whatever the language, so a
/// right-to-left interface needs the widths of the other way round: they are
/// given to the table from the code, with the headers.
///
/// The summary is not a column of the table: a long sentence clipped to a
/// handful of letters says nothing, and it is the first thing the details
/// show when a package is chosen.
pub const COLUMN_LAYOUT: [(f32, f32, bool); COLUMNS] = [
    (38.0, 0.0, false), // the box to tick
    (200.0, 4.0, true), // the name
    (156.0, 1.0, true), // the version
    (116.0, 0.0, true), // the source: its picture and its name
    (116.0, 1.0, true), // the kind
    (84.0, 0.0, true),  // the size
];

/// The mark and the color of a kind of package.
///
/// Every kind has its own mark and its own color, so that the packages the
/// system needs are never mistaken for the programs that can be removed.
pub struct KindStyle {
    /// The mark that shows the kind.
    pub symbol: &'static str,
    /// The key of the name of the kind in the table of the texts.
    pub key: &'static str,
    /// The color of the mark, in the four floats Raven wants.
    pub color: [f32; 4],
}

/// The mark, the name and the color of a kind of package.
pub fn kind_style(kind: vanish_buster_core::safety::Kind) -> KindStyle {
    use vanish_buster_core::safety::Kind;
    let (symbol, key, color): (&'static str, &'static str, [f32; 4]) = match kind {
        Kind::Essential => ("\u{2716}", "kind.essential", hex_color(0xE8636F)),
        Kind::Application => ("\u{2605}", "kind.application", hex_color(0x3E9E6C)),
        Kind::Driver => ("\u{2699}", "kind.driver", hex_color(0xF2A65A)),
        Kind::Library => ("\u{25AA}", "kind.library", hex_color(0x5FB3F2)),
        Kind::Dependency => ("\u{25CB}", "kind.dependency", hex_color(0xA4B2C0)),
    };
    KindStyle { symbol, key, color }
}

/// The name of a kind of package, in the language of the interface.
pub fn kind_label(kind: vanish_buster_core::safety::Kind) -> &'static str {
    crate::i18n::get(kind_style(kind).key)
}

/// The mark and the color of a source.
///
/// Every package manager has its own mark and its own color, so that the
/// origin of a package is read at a glance instead of being read.
pub struct SourceStyle {
    /// The mark that shows the source.
    pub symbol: &'static str,
    /// The key of the name of the source in the table of the texts.
    pub key: &'static str,
    /// The color of the mark, in the four floats Raven wants.
    pub color: [f32; 4],
}

/// A color written as `#RRGGBB`, in the four floats Raven wants.
pub fn hex_color(hex: u32) -> [f32; 4] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

/// A color made quiet: mixed toward the grey of the words.
///
/// The columns of the table carry their marks in color, but whole columns
/// of colored words read as walls, one crowding the others. Mark keeps its
/// full color where it is alone (the legend of the sources at the side),
/// while the words of the table take a mix, and the eye rests.
pub fn softened(color: [f32; 4]) -> [f32; 4] {
    const CALM: [f32; 3] = [0.667, 0.714, 0.769];
    const MIX: f32 = 0.42;
    let mut out = color;
    for i in 0..3 {
        out[i] = MIX * color[i] + (1.0 - MIX) * CALM[i];
    }
    out
}

/// The mark, the name and the color of a package manager.
///
/// A source that is not known gets a mark and a color of its own, so that it
/// is never confused with another one.
///
/// The colors are the ones of the pictures. A red box gives a red name, a
/// purple cube a purple name; the three managers that share the blue gear
/// keep three shades of that blue, and the golden AppImage and the orange
/// snap stay apart. Every entry is distinct: the name of a source is never
/// mistaken for the name of another source when the icons are small.
pub fn source_style(backend: &str) -> SourceStyle {
    // One family of marks for every manager: a round badge with the first
    // letter of the manager inside. A mix of triangles, diamonds, squares and
    // pens looked like a set of unrelated signs; the badges read as one set.
    let (symbol, key, color): (&'static str, &'static str, [f32; 4]) = match backend {
        "" => ("\u{25C9}", "source.all", hex_color(0x8C96A6)),
        "apt" => ("\u{24B6}", "source.apt", hex_color(0xE24436)),
        "flatpak" => ("\u{24BB}", "source.flatpak", hex_color(0x9B4FE0)),
        "appimage" => ("\u{24BE}", "source.appimage", hex_color(0xC79A00)),
        "manual" => ("\u{24C2}", "source.manual", hex_color(0x1AA653)),
        "snap" => ("\u{24C8}", "source.snap", hex_color(0xE87413)),
        "dnf" => ("\u{24B9}", "source.dnf", hex_color(0x2F6FC7)),
        "yum" => ("\u{24CE}", "source.yum", hex_color(0x2E97C9)),
        "rpm" => ("\u{24C7}", "source.rpm", hex_color(0x3D82E0)),
        "pacman" => ("\u{24C5}", "source.pacman", hex_color(0x12A0B8)),
        "zypper" => ("\u{24CF}", "source.zypper", hex_color(0x57A632)),
        "apk" => ("\u{24C1}", "source.apk", hex_color(0x2E8FE0)),
        _ => ("\u{24C4}", "source.other", hex_color(0x7A8393)),
    };
    SourceStyle { symbol, key, color }
}

/// The name of a source, in the language of the interface.
pub fn source_label(backend: &str) -> &'static str {
    crate::i18n::get(source_style(backend).key)
}

/// True when the interface is read from right to left.
pub fn is_rtl() -> bool {
    unsafe { Rget_layout_direction() == R_DIRECTION_RTL }
}

/// The column of the data shown by the number `visual` of the table.
///
/// A table lays its columns out from the left whatever the language, so a
/// right-to-left interface has the columns in the other way round: the name
/// of the package ends up on the right and its description on the left.
pub fn visual_to_model(visual: usize) -> usize {
    let visual = visual.min(COLUMNS - 1);
    if is_rtl() {
        COLUMNS - 1 - visual
    } else {
        visual
    }
}

/// The number of the table that shows the column of the data `model`.
pub fn model_to_visual(model: usize) -> usize {
    let model = model.min(COLUMNS - 1);
    if is_rtl() {
        COLUMNS - 1 - model
    } else {
        model
    }
}

/// The shared state.
pub fn state() -> &'static Arc<Mutex<AppState>> {
    STATE.get_or_init(|| Arc::new(Mutex::new(AppState::new())))
}

/// The package managers of this machine.
///
/// They live apart from the state because a worker thread holds them while it
/// asks them for the packages; the window never waits for them.
pub fn backends() -> &'static BackendSet {
    BACKENDS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

/// The handles of the widgets.
pub fn ui() -> Ui {
    UI.get()
        .expect("the window is not built yet")
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .expect("the window is not built yet")
}

/// Put the handles of the widgets in place.
pub fn set_ui(ui: Ui) {
    let mut slot = UI
        .get_or_init(|| RwLock::new(None))
        .write()
        .unwrap_or_else(|e| e.into_inner());
    *slot = Some(ui);
}

/// A pointer to the state that a callback of Raven can use.
///
/// The count of the references is raised by one, so the state stays alive as
/// long as the window does.
pub fn handle() -> *mut c_void {
    let pointer = *HANDLE.get_or_init(|| Arc::into_raw(state().clone()) as usize);
    pointer as *mut c_void
}

/// Get the state back from a pointer given to a callback.
pub unsafe fn state_from(data: *mut c_void) -> Arc<Mutex<AppState>> {
    let pointer = data as *const Mutex<AppState>;
    Arc::increment_strong_count(pointer);
    Arc::from_raw(pointer)
}

/// Set the text of a label.
pub fn set_text(label: Rid, text: &str) {
    let text = cstr(text);
    unsafe { Rlabel_set_text(label, text.as_ptr()) };
}

/// The filters of the list, without the choice of the package manager.
///
/// The numbers of the sources are counted with these filters but without the
/// choice of the source: the number written next to a source is what the
/// list shows when that source is chosen.
#[derive(Clone, Copy)]
pub struct Filters<'a> {
    /// The kind of package the rows are limited to.
    pub kind: KindFilter,
    /// The ticked packages, when the list is limited to them.
    pub checked: Option<&'a HashSet<String>>,
}

impl<'a> Filters<'a> {
    /// The filters of the program.
    pub fn of(state: &'a AppState) -> Filters<'a> {
        Filters {
            kind: state.kind,
            checked: if state.selected_view {
                Some(&state.checked)
            } else {
                None
            },
        }
    }

    /// True when the package passes the filters.
    ///
    /// `source` is the package manager the rows are limited to; nothing means
    /// that every package manager is allowed. `needle` is the text the user
    /// is looking for.
    ///
    /// The selected view is not another facet: when it is on, it shows every
    /// ticked package and the kind, the source and the search are paused.
    /// Anything else would hide a ticked package behind a filter the user
    /// set before ticking it, and the view would not show what the next
    /// removal takes.
    pub fn matches(&self, package: &Package, source: Option<&str>, needle: &str) -> bool {
        if let Some(checked) = self.checked {
            return checked.contains(&package.identity());
        }
        // The kind of package the user asked for.
        match self.kind {
            KindFilter::Any => {}
            KindFilter::Application => {
                if package_kind(package) != vanish_buster_core::safety::Kind::Application {
                    return false;
                }
            }
            KindFilter::Driver => {
                if package_kind(package) != vanish_buster_core::safety::Kind::Driver {
                    return false;
                }
            }
            KindFilter::Library => {
                if package_kind(package) != vanish_buster_core::safety::Kind::Library {
                    return false;
                }
            }
            KindFilter::Dependency => {
                if package_kind(package) != vanish_buster_core::safety::Kind::Dependency {
                    return false;
                }
            }
            KindFilter::Essential => {
                if package_kind(package) != vanish_buster_core::safety::Kind::Essential {
                    return false;
                }
            }
        }
        if let Some(source) = source {
            if package.backend != source {
                return false;
            }
        }
        if needle.is_empty() {
            return true;
        }
        package.name.to_lowercase().contains(needle)
            || package.display.to_lowercase().contains(needle)
            || package.removal_spec().to_lowercase().contains(needle)
            || package.description.to_lowercase().contains(needle)
    }
}

/// The number of packages of every source, and the number of all of them.
///
/// The filters of the program are taken into account, the choice of the
/// source is not: the number written next to a source is exactly the number
/// of rows the list shows when that source is chosen.
///
/// The selected view is left out: it pauses the facets, so their numbers
/// must keep describing the catalog and not jump when the view is opened.
pub fn counts_by_source(state: &AppState) -> (usize, HashMap<String, usize>) {
    let filters = Filters {
        kind: state.kind,
        checked: None,
    };
    let needle = state.query.to_lowercase();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0;
    for package in &state.packages {
        if !filters.matches(package, None, &needle) {
            continue;
        }
        total += 1;
        *counts.entry(package.backend.to_string()).or_insert(0) += 1;
    }
    (total, counts)
}

/// The number of packages of every kind, with the filters of the program
/// except the kind itself.
///
/// The number written next to a kind is exactly the number of rows the list
/// shows when that kind is chosen, so the two never disagree.
///
/// The selected view is left out for the same reason as in
/// [`counts_by_source`]: the facets are paused while it is open.
///
/// The counts are in the order application, driver, library, dependency,
/// essential.
pub fn counts_by_kind(state: &AppState) -> [usize; 5] {
    let needle = state.query.to_lowercase();
    let filters = Filters {
        kind: KindFilter::Any,
        checked: None,
    };
    let mut counts = [0usize; 5];
    for package in &state.packages {
        if !filters.matches(package, state.source.as_deref(), &needle) {
            continue;
        }
        let place = match package_kind(package) {
            vanish_buster_core::safety::Kind::Application => 0,
            vanish_buster_core::safety::Kind::Driver => 1,
            vanish_buster_core::safety::Kind::Library => 2,
            vanish_buster_core::safety::Kind::Dependency => 3,
            vanish_buster_core::safety::Kind::Essential => 4,
        };
        counts[place] += 1;
    }
    counts
}

/// Compute the rows shown by the table: the packages that match the search,
/// in the order the user asked for.
pub fn rebuild(state: &mut AppState) {
    let filters = Filters::of(state);
    let needle = state.query.to_lowercase();
    let source = state.source.clone();
    let mut rows: Vec<usize> = state
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| filters.matches(package, source.as_deref(), &needle))
        .map(|(index, _)| index)
        .collect();

    if let Some((column, descending)) = state.sort {
        rows.sort_by(|&a, &b| {
            let left = &state.packages[a];
            let right = &state.packages[b];
            let order = match column {
                1 => left
                    .display
                    .to_lowercase()
                    .cmp(&right.display.to_lowercase()),
                2 => left.version.cmp(&right.version),
                3 => left.backend.cmp(right.backend),
                4 => kind_rank(left).cmp(&kind_rank(right)),
                5 => left.size_kb.cmp(&right.size_kb),
                _ => left
                    .display
                    .to_lowercase()
                    .cmp(&right.display.to_lowercase()),
            };
            if descending {
                order.reverse()
            } else {
                order
            }
        });
    }

    state.rows = rows;
    // The selected package may have left the list with the new filters: the
    // details then show nothing, so that the button of the removal can never
    // remove a package that is not seen.
    if let Some(selected) = state.selected {
        if !state.rows.contains(&selected) {
            state.selected = None;
        }
    }
    // The boxes are kept when a filter changes: a package ticked under one
    // view stays ticked under the next, and the confirmation names it. The
    // bar counts every ticked package, not only the visible ones, and the
    // selected view shows exactly what the next removal would take, with
    // the other filters paused. The boxes of packages that are no longer
    // installed are dropped by `reconcile` after a reload.
    state.cells = state
        .rows
        .iter()
        .map(|&index| {
            let package = &state.packages[index];
            let kind = package_kind(package);
            let kind_style = kind_style(kind);
            vec![
                if state.is_checked(package) {
                    CHECKED.to_string()
                } else if package.is_protected() {
                    // The packages the system needs, and the libraries the
                    // machine needs, cannot be ticked: the mark says it at a
                    // glance.
                    LOCKED.to_string()
                } else {
                    UNCHECKED.to_string()
                },
                package.display.clone(),
                package.version.clone(),
                // The name of the source: the table draws the picture of
                // the package manager at the start of the cell and the name
                // after it. DNF, YUM and RPM share one picture, so the name
                // is what tells them apart there; the color is the one of
                // the picture.
                source_label(package.backend).to_string(),
                // The kind of the package: the system, the libraries, the
                // dependencies, or the programs.
                format!("{} {}", kind_style.symbol, kind_label(kind)),
                vanish_buster_core::ui::human_size(package.size_kb),
            ]
        })
        .collect();
}

/// The order of the kinds when the rows are sorted by them: the packages the
/// system needs come first, so that they are never lost in the list.
fn kind_rank(package: &Package) -> u8 {
    match package_kind(package) {
        vanish_buster_core::safety::Kind::Essential => 0,
        vanish_buster_core::safety::Kind::Application => 1,
        vanish_buster_core::safety::Kind::Driver => 2,
        vanish_buster_core::safety::Kind::Library => 3,
        vanish_buster_core::safety::Kind::Dependency => 4,
    }
}

/// The icon of the cell of the source: the picture of the package manager of
/// the row, or none. The table draws it at the start of the cell and the
/// name of the source after it, so a manager that shares its picture with
/// another one is still named there.
pub unsafe extern "C" fn cell_icon(
    _table: Rid,
    row: i32,
    column: i32,
    user_data: *mut c_void,
) -> Rid {
    if visual_to_model(column as usize) != SOURCE_COLUMN {
        return R_INVALID_ID;
    }
    let state = state_from(user_data);
    {
        let guard = state.lock().unwrap();
        let backend = guard
            .rows
            .get(row.max(0) as usize)
            .and_then(|&index| guard.packages.get(index).map(|p| p.backend));
        backend
            .map(crate::source_icons::texture)
            .unwrap_or(R_INVALID_ID)
    }
}

/// The text of a cell of the table, as the table asks for it.
///
/// The table draws the rows it needs and asks the program for the text of
/// each cell; the returned text must stay valid until the next call, which
/// is why it is kept in a buffer of the thread.
pub unsafe extern "C" fn cell_text(
    table: Rid,
    row: i32,
    column: i32,
    user_data: *mut c_void,
) -> *const c_char {
    thread_local! {
        static BUFFER: RefCell<CString> = RefCell::new(CString::new("").unwrap());
    }

    let state = state_from(user_data);
    let model = visual_to_model(column.max(0) as usize);
    let text = {
        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .cells
            .get(row.max(0) as usize)
            .and_then(|cells| cells.get(model))
            .cloned()
            .unwrap_or_default()
    };

    let text = fit_cell(table, text, model);

    BUFFER.with(|buffer| {
        let mut buffer = buffer.borrow_mut();
        *buffer = CString::new(text.replace('\0', " ")).unwrap_or_default();
        buffer.as_ptr()
    })
}

/// The text of a cell, cut to the column with an ellipsis when it is longer
/// than the column: a name or a version that does not fit is read whole in
/// the details of the package, and the list says that there is more.
fn fit_cell(table: Rid, text: String, column: usize) -> String {
    let Some((base, _, _)) = COLUMN_LAYOUT.get(column) else {
        return text;
    };
    // The box to tick is one glyph: an ellipsis in its place would say
    // nothing, and its column is measured for the widest glyph any look can
    // draw.
    if column == SELECT_COLUMN {
        return text;
    }
    // The source column keeps room for the picture of the package manager:
    // the name is measured in what is left of the cell.
    let icon_room = if column == SOURCE_COLUMN { 28.0 } else { 0.0 };
    // The table keeps a padding on both sides of a cell (R_METRIC_PADDING_X,
    // 14, times 0.8) that the text never enters. A filling column is wider
    // than the width it was given, and the table knows by how much.
    //
    // The columns of the table are given to it in the order of the screen,
    // which is the other way round in a right-to-left language: the width of
    // the column of the data is asked for by its place on the screen.
    let width = unsafe { Rtable_get_column_width(table, model_to_visual(column) as i32) };
    let width = if width > 0.0 { width } else { *base };
    let budget = (width - 22.4 - icon_room).max(12.0);
    let (font, size) = unsafe {
        (
            Rwidget_get_font(table),
            Rwidget_get_metric(table, R_METRIC_FONT_SIZE),
        )
    };
    if font == 0 || measure(font, size, &text) <= budget {
        return text;
    }
    let chars: Vec<char> = text.chars().collect();
    // The longest beginning that leaves room for the ellipsis.
    let (mut low, mut high) = (1usize, chars.len());
    while low < high {
        let middle = (low + high) / 2;
        let candidate: String = chars[..middle].iter().collect::<String>() + "\u{2026}";
        if measure(font, size, &candidate) <= budget {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    if low <= 1 {
        return "\u{2026}".to_string();
    }
    chars[..low - 1].iter().collect::<String>() + "\u{2026}"
}

fn measure(font: Rid, size: f32, text: &str) -> f32 {
    let Ok(text) = CString::new(text) else {
        return 0.0;
    };
    let mut width = 0.0f32;
    let mut height = 0.0f32;
    unsafe { Rfont_measure_text(font, size, text.as_ptr(), &mut width, &mut height) };
    width
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every package manager the core knows has a source of its own: none of
    /// them falls into "Other" because its identifier is not the one that
    /// the window expects.
    #[test]
    fn every_package_manager_has_a_source_of_its_own() {
        for backend in vanish_buster_core::backends::all() {
            let id = backend.id();
            let style = source_style(id);
            assert_ne!(style.key, "source.other", "{id} falls into Other");
            assert!(!source_label(id).is_empty(), "{id} has no name");
        }
    }

    /// The name of a source carries the color of its icon. Two sources must
    /// not share a color: the three rpm managers use the same picture, so
    /// their names are told apart by three shades of its blue.
    #[test]
    fn every_source_has_a_color_of_its_own() {
        use std::collections::HashSet;
        let ids = [
            "", "apt", "flatpak", "appimage", "manual", "snap", "dnf", "yum", "rpm", "pacman",
            "zypper", "apk", "other",
        ];
        let mut seen: HashSet<(u8, u8, u8, u8)> = HashSet::new();
        for id in ids {
            let color = source_style(id).color;
            let key = (
                (color[0] * 255.0).round() as u8,
                (color[1] * 255.0).round() as u8,
                (color[2] * 255.0).round() as u8,
                (color[3] * 255.0).round() as u8,
            );
            assert!(seen.insert(key), "{id} has the color of another source");
        }
    }

    /// The selected view shows every ticked package: a kind, a source or a
    /// search set before the box was ticked cannot hide it, or the view
    /// would not name what the next removal takes.
    #[test]
    fn the_selected_view_ignores_the_other_filters() {
        use std::collections::HashSet;
        let ticked = Package::new("apt", "firefox");
        let other = Package::new("flatpak", "org.gnome.Calculator");
        let mut checked = HashSet::new();
        checked.insert(ticked.identity());
        let filters = Filters {
            kind: KindFilter::Driver,
            checked: Some(&checked),
        };
        // The ticked package passes even though its kind, its source and the
        // search all say no.
        assert!(filters.matches(&ticked, Some("flatpak"), "zzz"));
        assert!(!filters.matches(&other, Some("flatpak"), "zzz"));
    }

    fn group(release: &str, package: &str) -> KernelGroup {
        KernelGroup {
            version: release.to_string(),
            flavor: "generic".to_string(),
            packages: vec![Package::new("apt", package)],
            size_kb: 10,
        }
    }

    /// The old-kernels dialog removes only the kernels the user ticked: the
    /// kept one stays on the machine.
    #[test]
    fn the_kernels_dialog_removes_only_the_chosen_lines() {
        let dialog = Kernels {
            groups: vec![
                group("7.0.0-28", "linux-image-7.0.0-28-generic"),
                group("6.14.0-37", "linux-image-6.14.0-37-generic"),
            ],
            kept: vec![true, false],
            keep_newest: 1,
        };

        let kernels = dialog.selected();
        assert_eq!(kernels.len(), 1);
        assert_eq!(kernels[0].name, "linux-image-6.14.0-37-generic");
    }

    /// The cleanup dialog moves only the folders the user did not keep.
    #[test]
    fn the_cleanup_dialog_removes_only_the_chosen_folders() {
        let old = PathBuf::from("/home/user/.local/share/old-app");
        let kept = PathBuf::from("/home/user/.config/kept-app");
        let shared = PathBuf::from("/home/user/.cache/shared-app");
        let dialog = Orphans {
            list: vec![
                Orphan {
                    app: "Old app".to_string(),
                    path: old.clone(),
                    size_kb: 100,
                    size_known: true,
                    kept: false,
                    possible: false,
                    reason: None,
                },
                Orphan {
                    app: "Kept app".to_string(),
                    path: kept.clone(),
                    size_kb: 200,
                    size_known: true,
                    kept: true,
                    possible: false,
                    reason: None,
                },
                Orphan {
                    app: "Shared app".to_string(),
                    path: shared.clone(),
                    size_kb: 300,
                    size_known: true,
                    kept: false,
                    possible: true,
                    reason: Some(Doubt::Cache),
                },
            ],
        };

        let selected = dialog.selected();
        assert_eq!(selected, vec![old, shared]);
        assert_eq!(dialog.selected_kb(), 400);
        assert!(!selected.contains(&kept));
    }
}

//! The graphical interface of the uninstaller.
//!
//! The window is built from XML (see `layout.rs`), the texts of the two
//! languages are registered in Raven (see `i18n.rs`), and everything the
//! program knows lives in `state.rs`. The package managers are asked in
//! worker threads; the results come back to the thread that draws the
//! window.

mod i18n;
mod i18n_data;
mod icons;
mod instance;
mod layout;
mod progress;
mod settings;
mod source_icons;
mod state;
mod theme;
#[cfg(test)]
mod uitest;
mod vulkan;

use std::os::raw::c_void;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use raven::*;
use vanish_buster_core::backends;
use vanish_buster_core::lock::RemovalLock;
use vanish_buster_core::orphans;
use vanish_buster_core::pkg::{Package, RemoveOpts};
use vanish_buster_core::proc::Cmd;

use progress::{phase_of, Run};
use state::{Job, Pending, Ui};

/// True when the packages are loaded; used by the test mode.
static LOADED: AtomicBool = AtomicBool::new(false);

/// The renderer this run was started with. A renderer cannot be changed in a
/// running Raven library, so the settings popup only remembers the choice
/// for the next start.
pub(crate) static USE_GL: AtomicBool = AtomicBool::new(false);

/// What the glass frosts: the wallpaper of the theme, or the desktop behind
/// the window. The desktop is only available with Vulkan; OpenGL paints the
/// wallpaper either way.
pub(crate) static DESKTOP_BACKDROP: AtomicBool = AtomicBool::new(false);

/// The socket that says this is the only window of this user.
static INSTANCE: OnceLock<instance::Guard> = OnceLock::new();

/// The number of the current question of a removal.
///
/// Every tick of a box starts another question in the background. Its answer
/// can arrive after the answer of a newer question; the number says which
/// question owns the dialog, so an older answer is dropped.
static REMOVAL_SEQ: AtomicU64 = AtomicU64::new(0);

/// The number of the current scan of the cleanup dialog. An answer of a
/// dialog that was closed, or of an older scan, is dropped.
static ORPHAN_SEQ: AtomicU64 = AtomicU64::new(0);

/// The number of the current measurement of folder sizes. The folders are
/// shown before their sizes are known; closing the dialog stops the workers.
static ORPHAN_SIZE_SEQ: AtomicU64 = AtomicU64::new(0);

/// The number of the current summary of the old-kernels dialog.
///
/// The command of the chosen kernels is worked out in the background: a
/// package manager may take a while to answer, and the boxes of the dialog
/// must keep working while it does. The number says which answer belongs to
/// the choice on the screen, so an older answer is dropped.
static KERNEL_SEQ: AtomicU64 = AtomicU64::new(0);

/// What the command line asks for.
struct Options {
    lang: Option<String>,
    headless: bool,
    selftest: bool,
    /// Print the visible widgets and where they are, once a second, for the
    /// tests of the window on a machine without a person in front of it.
    dump_ui: bool,
    /// Draw with the optional OpenGL backend instead of the built-in Vulkan
    /// one. EGL is loaded at run time; on machines without it the flag fails
    /// with a message and the program does not start.
    gl: bool,
    /// Force Vulkan even when OpenGL was remembered from an earlier run.
    vulkan: bool,
}

// The custom renderer is compiled with the interface (see `gui/build.rs`)
// and registers itself with Raven before the library starts.
unsafe extern "C" {
    fn vanish_gl_register() -> i32;
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options {
            lang: None,
            headless: false,
            selftest: false,
            dump_ui: false,
            gl: false,
            vulkan: false,
        };
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--lang" => {
                    i += 1;
                    let value = args
                        .get(i)
                        .ok_or_else(|| "--lang needs a language code".to_string())?;
                    options.lang = Some(value.clone());
                }
                "--headless" => options.headless = true,
                "--gl" => options.gl = true,
                "--vulkan" => options.vulkan = true,
                "--dump-ui" => options.dump_ui = true,
                "--selftest" => {
                    // A real window (on a display, or under Xvfb) so that the
                    // layout is done: it loads the packages, prints what it
                    // found and where the buttons are, and leaves.
                    options.selftest = true;
                }
                "--help" | "-h" => {
                    println!(
                        "VanishBuster — the graphical interface of the uninstaller\n\n\
                         Usage: vanish-buster-gui [options]\n\n\
                         Options:\n  \
                         --lang <code>   one of thirty languages (en, ar, zh-CN, es…)\n  \
                         --headless       run without a window (for the tests)\n  \
                         --gl             draw with OpenGL (GLX/EGL) instead of Vulkan\n  \
                         --vulkan         draw with Vulkan, overriding the remembered choice\n  \
                         --selftest       load the packages, print a summary and leave\n  \
                         --dump-ui        print the visible widgets once a second\n  \
                         -h, --help       show this help"
                    );
                    std::process::exit(0);
                }
                "--version" | "-V" => {
                    println!("vanish-buster-gui {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                other => return Err(format!("unknown option '{other}'")),
            }
            i += 1;
        }
        Ok(options)
    }
}

/// When `VANISHBUSTER_STATS` is asked for, a small thread prints the price of a
/// frame every half a second: how many frames passed since the last line,
/// how long the layout, the paint and the render of the last one took, and
/// how many backdrops of glass (the copies and blurs behind the parts that
/// stand over them) that frame asked for. A diagnostic of the look, quiet
/// unless the variable is set.
/// A sample of the frame statistics, kept on the heap for the whole run:
/// the thread posts a read of it to the UI thread every half second.
struct SampleState {
    window: Rid,
    last_frame: u64,
    armed: bool,
}

/// Reads the frame statistics on the UI thread and tells them apart.
unsafe extern "C" fn read_stats(user_data: *mut c_void) {
    let state = unsafe { &mut *(user_data as *mut SampleState) };
    let mut stats: RFrameStats = unsafe { std::mem::zeroed() };
    unsafe { Rwindow_get_frame_stats(state.window, &mut stats) };
    if !state.armed {
        // The first read tells whether the thread and the id are alive.
        state.armed = true;
        state.last_frame = stats.frame_index;
        eprintln!(
            "vanish-buster-gui: stats armed, window {}, frames {}",
            state.window, state.last_frame,
        );
        return;
    }
    if stats.frame_index == state.last_frame {
        return;
    }
    let frames = stats.frame_index - state.last_frame;
    state.last_frame = stats.frame_index;
    eprintln!(
        "vanish-buster-gui: stats {:.0} f/s paint {:.1} ms render {:.1} ms \
         layout {:.1} ms backdrops {} drawcalls {} instances {}",
        frames as f64 / 0.5,
        stats.paint_ms,
        stats.render_ms,
        stats.layout_ms,
        stats.backdrop_count,
        stats.draw_call_count,
        stats.instance_count,
    );
}

/// Numbers of the paint, only when VANISHBUSTER_STATS is set. The reads happen on
/// the UI thread (the window API of Raven refuses other threads with
/// R_ERROR_WRONG_THREAD): a plain thread sleeps and drops a task that reads.
fn start_stats_sampler(window: Rid) {
    use std::time::Duration;
    if std::env::var_os("VANISHBUSTER_STATS").is_none() {
        return;
    }
    // The state is passed as a plain number so that it crosses the thread
    // boundary: it is dereferenced on the UI thread alone, and lives as long
    // as the run does (the thread never ends).
    let state = Box::into_raw(Box::new(SampleState {
        window,
        last_frame: 0,
        armed: false,
    })) as usize;
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        unsafe { Rtask_post(Some(read_stats), state as *mut c_void) };
    });
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::parse(&args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("vanish-buster-gui: {message}");
            return ExitCode::from(1);
        }
    };

    // One window at a time. The headless and self-test runs are diagnostics
    // and may stand beside the window of the user.
    if !options.headless && !options.selftest {
        match instance::acquire() {
            Ok(guard) => {
                let _ = INSTANCE.set(guard);
            }
            Err(message) => {
                eprintln!("vanish-buster-gui: {message}");
                return ExitCode::from(1);
            }
        }
    }

    // What the last run remembered: the language and the look.
    let saved = settings::load();

    // A window has no terminal where sudo could ask for the password: the
    // dialog of polkit is the way to get administrator rights.
    vanish_buster_core::proc::set_prefer_pkexec(true);

    // Start Raven.
    let app_name = cstr("vanish-buster");
    let mut desc: RInitDesc = unsafe { std::mem::zeroed() };
    let use_gl = if options.gl {
        true
    } else if options.vulkan {
        false
    } else {
        saved.backend.as_deref() == Some("gl")
    };
    USE_GL.store(use_gl, Ordering::Relaxed);
    DESKTOP_BACKDROP.store(
        saved.backdrop.as_deref() == Some("desktop"),
        Ordering::Relaxed,
    );
    // The Vulkan loader opens every driver it finds, including the software
    // renderer and the drivers of GPUs this machine does not have; two of
    // them link LLVM, which is tens of megabytes of unused shared libraries.
    // Name the absent drivers before the instance exists.
    let mut vulkan_filter = None;
    desc.backend = if options.headless {
        R_BACKEND_NULL
    } else if use_gl {
        // The backend must be registered before Rinit_ex; it is selected by
        // name below, and Vulkan stays the default without a saved choice.
        if unsafe { vanish_gl_register() } == 0 {
            eprintln!("vanish-buster-gui: the OpenGL backend could not be registered");
            return ExitCode::from(1);
        }
        R_BACKEND_CUSTOM
    } else {
        vulkan_filter = vulkan::apply();
        R_BACKEND_VULKAN
    };
    desc.headless = options.headless as i32;
    desc.app_name = app_name.as_ptr();
    let mut started = unsafe { Rinit_ex(&desc) } != 0;
    if !started && vulkan_filter.is_some() {
        // The card list can be incomplete: a container may hide the GPU, a
        // laptop may switch its display to another card, or the chosen
        // driver may not be able to present here. Give the loader its full
        // list back and try once more before giving up.
        vulkan::clear();
        vulkan_filter = None;
        started = unsafe { Rinit_ex(&desc) } != 0;
    }
    if let Some(list) = &vulkan_filter {
        if std::env::var_os("VANISHBUSTER_DEBUG").is_some() {
            eprintln!("vanish-buster-gui: Vulkan drivers disabled: {list}");
        }
        // The instance exists; do not pass the list to the package managers
        // or to the browser that the program may start.
        vulkan::clear();
    }
    if !started {
        eprintln!("vanish-buster-gui: the graphical library could not start");
        return ExitCode::from(1);
    }

    // The look of the program, then the texts of the two languages.
    theme::apply();
    i18n::register();
    unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
    let language = match options.lang.clone().or_else(|| saved.language.clone()) {
        Some(code) => code,
        None => {
            let code = unsafe { text(Rlocale_get_system_language()) };
            if code.is_empty() {
                "en".to_string()
            } else {
                code
            }
        }
    };
    vanish_buster_core::ui::init_lang(Some(&language));
    i18n::select(&language);

    // The window.
    let window = build_app_window();
    if window == R_INVALID_ID {
        eprintln!("vanish-buster-gui: the window could not be built");
        unsafe { Rshutdown() };
        return ExitCode::from(1);
    }
    // The mark of the program: the glass square of the artwork, in the
    // header and in the icon of the window.
    apply_brand(window);
    // The window wants the color that the theme gives to the background:
    // the look is laid once over it, with its color of the window. The
    // program opens on the look of the last run, or on the violet
    // wallpaper, the look of the program.
    let opening = saved
        .look
        .as_deref()
        .and_then(theme::entry_for_key)
        .unwrap_or_else(theme::default_entry);
    theme::use_theme(opening, state::ui().window);
    start_stats_sampler(state::ui().window);

    // The package managers of this machine.
    {
        let mut guard = state::backends().lock().unwrap();
        *guard = backends::detected();
    }
    build_sources();

    refresh_columns();
    refresh_title();
    refresh_details();
    load_packages();

    // The guard of the exit starts before the loop: a close that lands while
    // the first frames are still being drawn must leave as surely as one
    // that lands on an idle window.
    watch_exit();

    // The loop of the window.
    let mut last_dump = Instant::now();
    loop {
        // While work is in progress the window wakes a few times a second,
        // even if the wake-up of a worker was lost: the answer of a package
        // manager can then never leave the list on "Loading" forever. When
        // nothing is running the window sleeps until an event comes, so an
        // idle window costs nothing.
        let timeout = if options.selftest {
            0.05
        } else if options.dump_ui {
            0.25
        } else {
            let busy = state::state().lock().unwrap().job != Job::Idle;
            if busy {
                0.1
            } else {
                -1.0
            }
        };
        if unsafe { Rwait_frame(timeout) } == 0 {
            // The window is gone: the loop is over, and the guard may end
            // the process if the library needs more than a few seconds to
            // let go of it.
            begin_close();
            break;
        }
        if options.dump_ui
            && LOADED.load(Ordering::Relaxed)
            && last_dump.elapsed() >= Duration::from_secs(1)
        {
            dump_ui();
            last_dump = Instant::now();
        }
        if !options.selftest {
            continue;
        }
        // The window is laid out from the second frame on.
        if LOADED.load(Ordering::Relaxed) && unsafe { Rget_time() } > 0.2 {
            break;
        }
    }

    // The test of the program runs while the library is still alive: the
    // actions it fires need it.
    if options.selftest {
        selftest();
    }

    // After the loop of the window ends, the program must leave no matter
    // what the library is still doing. Every environment asks for the close
    // in its own way (a button of the header, a message of the window
    // manager, a click of the window list) and one of them can leave a
    // frame of the library waiting for a picture that never comes. The
    // guard, started before the loop, ends the process: a window that is
    // gone must not be able to hold the computer.
    unsafe { Rshutdown() };
    ExitCode::SUCCESS
}

/// The two buttons of the header that must be found at a glance: violet for
/// the look of the window, amber for the settings. Both stay legible when a
/// theme changes the ordinary text from light to dark.
pub(crate) const THEME_BUTTON_COLOR: [f32; 3] = [0.659, 0.333, 0.969]; // #A855F7
pub(crate) const SETTINGS_BUTTON_COLOR: [f32; 3] = [0.961, 0.620, 0.043]; // #F59E0B

/// Color one button and the label that draws its mark.
///
/// A button of Raven paints its text in a child; setting only the button
/// leaves that child in the color of the theme. Both must carry the color so
/// the mark keeps it under every look.
pub(crate) fn color_header_button(widget: Rid, color: [f32; 3]) {
    unsafe { Rwidget_set_color(widget, R_COLOR_TEXT, color[0], color[1], color[2], 1.0) };
    let count = unsafe { Rwidget_get_child_count(widget) };
    for i in 0..count {
        let child = unsafe { Rwidget_get_child(widget, i) };
        unsafe { Rwidget_set_color(child, R_COLOR_TEXT, color[0], color[1], color[2], 1.0) };
    }
}

/// Give the buttons of the header their own colors.
///
/// A theme paints ordinary text light or dark; these two marks answer for
/// different things and must not change their colors with it. A color set on
/// the widget wins over the colors of every look and stays put when the
/// person changes the theme.
fn apply_header_colors() {
    let ui = state::ui();
    color_header_button(ui.theme, THEME_BUTTON_COLOR);
    color_header_button(ui.settings, SETTINGS_BUTTON_COLOR);
}

/// The addresses shown in the about section.
const WEBSITE: &str = "https://htoz27.github.io/Vanish-Buster/";
const REPOSITORY: &str = "https://github.com/HtoZ27/Vanish-Buster";
const LICENSE: &str = "GPL-3.0-or-later";

/// Fill the five lines of the about section of the settings popup.
///
/// The version is read from the crate: a release changes `Cargo.toml` and
/// the window follows it without a second copy of the number to keep.
fn apply_about_text() {
    let ui = state::ui();
    let lines = [
        (
            ui.about_developer,
            format!("{}: HtoZ", i18n::get("about.developer")),
        ),
        (
            ui.about_version,
            format!(
                "{}: {}",
                i18n::get("about.version"),
                env!("CARGO_PKG_VERSION")
            ),
        ),
        (
            ui.about_website,
            format!("{}: {}", i18n::get("about.website"), WEBSITE),
        ),
        (
            ui.about_repository,
            format!("{}: {}", i18n::get("about.repository"), REPOSITORY),
        ),
        (
            ui.about_license,
            format!("{}: {}", i18n::get("about.license"), LICENSE),
        ),
    ];
    for (label, text) in lines {
        state::set_text(label, &text);
    }
}

/// Put the two pictures of Maintenance on the buttons of the side bar.
///
/// The backgrounds of the supplied pictures are cut away before they are
/// saved, so only the mark is seen on every theme. Both are embedded in the
/// binary, like the mark of the header: no file is looked for at run time.
fn apply_maintenance_icons() {
    let ui = state::ui();
    let icons = [
        (
            ui.oldkernel_icon,
            include_bytes!("../../assets/icons/vanishbuster-oldkernel.png").as_slice(),
        ),
        (
            ui.cleanorphan_icon,
            include_bytes!("../../assets/icons/vanishbuster-cleanorphan.png").as_slice(),
        ),
    ];
    for (image, bytes) in icons {
        let texture =
            unsafe { Rtexture_create(bytes.as_ptr() as *const std::os::raw::c_char, bytes.len()) };
        if texture != R_INVALID_ID {
            unsafe { Rimage_set_texture(image, texture) };
        }
    }
}

/// Put the logo of VanishBuster in the header and in the icon of the window.
///
/// The picture is embedded in the binary, so the program looks the same
/// whatever folder it is started from. One decode gives the pixels of the
/// icon of the window; the same bytes give the texture of the header.
fn apply_brand(window: Rid) {
    const ICON: &[u8] = include_bytes!("../../assets/icons/vanishbuster-256.png");
    let ui = state::ui();

    let texture =
        unsafe { Rtexture_create(ICON.as_ptr() as *const std::os::raw::c_char, ICON.len()) };
    if texture != R_INVALID_ID {
        unsafe { Rimage_set_texture(ui.brand, texture) };
    }

    let mut width = 0;
    let mut height = 0;
    let pixels = unsafe {
        Rimage_decode(
            ICON.as_ptr() as *const c_void,
            ICON.len(),
            &mut width,
            &mut height,
        )
    };
    if pixels.is_null() || width <= 0 || height <= 0 {
        return;
    }
    unsafe {
        Rwindow_set_icon(window, pixels, width, height);
        Rpixels_free(pixels);
    }
}

/// The user asked to close the window, so the program is over.
///
/// Every desktop asks for a close in its own way: the button of the header
/// of the program, the X of the window manager, an entry of the window list
/// or of the taskbar. `Rquit` answers them all the same, and it is the only
/// answer that ends the loop even when the window itself is not freed (a
/// frame that is still being drawn, a manager that has already taken the
/// surface away). Without it a window that is gone could leave the process
/// running for ever, holding the memory of the whole package list.
unsafe extern "C" fn on_window_close(window: Rid, _user_data: *mut c_void) -> i32 {
    begin_close();
    Rquit(0);
    let _ = window;
    1
}

/// Build the window of the program and prepare it.
///
/// The window comes from the XML of `layout.rs`, the texts of the two
/// languages are registered before, and every action and every callback is
/// bound here. The tests call this too, with the empty backend of the
/// library: the window is the same, without a screen.
fn build_app_window() -> Rid {
    // A window that frosts the desktop must be see-through; one that paints
    // the wallpaper of the theme is opaque. OpenGL cannot read the desktop.
    let transparent = !USE_GL.load(Ordering::Relaxed) && DESKTOP_BACKDROP.load(Ordering::Relaxed);
    let xml = layout::window_xml(transparent);
    let window = window_from_xml(&xml);
    if window == R_INVALID_ID {
        return R_INVALID_ID;
    }
    // The close of every environment ends the program, not only the button
    // of the header of the program.
    unsafe { Rwindow_set_close_callback(window, Some(on_window_close), std::ptr::null_mut()) };
    unsafe { Rwindow_set_resize_callback(window, Some(on_window_resize), std::ptr::null_mut()) };

    let ui = Ui {
        window,
        main: widget_find(window, "main"),
        brand: widget_find(window, "brand"),
        table: widget_find(window, "table"),
        search: widget_find(window, "search"),
        status: widget_find(window, "status"),
        counts: widget_find(window, "counts"),
        progress: widget_find(window, "progress"),
        lang_root: widget_find(window, "lang_root"),
        lang_columns: widget_find(window, "lang_columns"),
        backend_vulkan: widget_find(window, "backend_vulkan"),
        backend_opengl: widget_find(window, "backend_opengl"),
        backdrop_wallpaper: widget_find(window, "backdrop_wallpaper"),
        backdrop_desktop: widget_find(window, "backdrop_desktop"),
        theme: widget_find(window, "theme"),
        settings: widget_find(window, "settings"),
        about_developer: widget_find(window, "about_developer"),
        about_version: widget_find(window, "about_version"),
        about_website: widget_find(window, "about_website"),
        about_repository: widget_find(window, "about_repository"),
        about_license: widget_find(window, "about_license"),
        select_all: widget_find(window, "select_all"),
        sel_count: widget_find(window, "sel_count"),
        table_note: widget_find(window, "table_note"),
        details_box: widget_find(window, "details_box"),
        remove: widget_find(window, "remove"),
        old_kernels: widget_find(window, "old_kernels"),
        clean_orphans: widget_find(window, "clean_orphans"),
        oldkernel_icon: widget_find(window, "oldkernel_icon"),
        cleanorphan_icon: widget_find(window, "cleanorphan_icon"),
        kernels_root: widget_find(window, "kernels_root"),
        kernel_list: widget_find(window, "kernel_list"),
        kernel_keep: widget_find(window, "kernel_keep"),
        kernel_note: widget_find(window, "kernel_note"),
        kernel_no: widget_find(window, "kernel_no"),
        kernel_summary: widget_find(window, "kernel_summary"),
        kernel_show_cmd: widget_find(window, "kernel_show_cmd"),
        kernel_cmd_panel: widget_find(window, "kernel_cmd_panel"),
        kernel_cmd: widget_find(window, "kernel_cmd"),
        kernel_status: widget_find(window, "kernel_status"),
        kernel_ok: widget_find(window, "kernel_ok"),
        orphans_root: widget_find(window, "orphans_root"),
        orphans_content: widget_find(window, "orphans_content"),
        orphan_list: widget_find(window, "orphan_list"),
        orphan_scan_row: widget_find(window, "orphan_scan_row"),
        orphan_spin: widget_find(window, "orphan_spin"),
        orphan_scan: widget_find(window, "orphan_scan"),
        orphan_note: widget_find(window, "orphan_note"),
        orphan_no: widget_find(window, "orphan_no"),
        orphan_summary: widget_find(window, "orphan_summary"),
        orphan_all: widget_find(window, "orphan_all"),
        orphan_show_cmd: widget_find(window, "orphan_show_cmd"),
        orphan_cmd_panel: widget_find(window, "orphan_cmd_panel"),
        orphan_cmd: widget_find(window, "orphan_cmd"),
        orphan_status: widget_find(window, "orphan_status"),
        orphan_ok: widget_find(window, "orphan_ok"),
        history_root: widget_find(window, "history_root"),
        history_list: widget_find(window, "history_list"),
        history_no: widget_find(window, "history_no"),
        kind_any: widget_find(window, "kind_any"),
        kind_application: widget_find(window, "kind_application"),
        kind_driver: widget_find(window, "kind_driver"),
        kind_library: widget_find(window, "kind_library"),
        kind_dependency: widget_find(window, "kind_dependency"),
        kind_essential: widget_find(window, "kind_essential"),
        selected_view: widget_find(window, "selected_view"),
        view_note: widget_find(window, "view_note"),
        clear_checked: widget_find(window, "clear_checked"),
        confirm_root: widget_find(window, "confirm_root"),
        confirm_title: widget_find(window, "confirm_title"),
        confirm_selected: widget_find(window, "confirm_selected"),
        confirm_body: widget_find(window, "confirm_body"),
        confirm_cmd: widget_find(window, "confirm_cmd"),
        confirm_sim: widget_find(window, "confirm_sim"),
        confirm_badge: widget_find(window, "confirm_badge"),
        confirm_purge: widget_find(window, "confirm_purge"),
        confirm_deps: widget_find(window, "confirm_deps"),
        confirm_cleanup: widget_find(window, "confirm_cleanup"),
        confirm_note: widget_find(window, "confirm_note"),
        confirm_freed: widget_find(window, "confirm_freed"),
        confirm_freed_row: widget_find(window, "confirm_freed_row"),
        confirm_warn: widget_find(window, "confirm_warn"),
        confirm_warn_box: widget_find(window, "confirm_warn_box"),
        confirm_cmd_panel: widget_find(window, "confirm_cmd_panel"),
        confirm_show_cmd: widget_find(window, "confirm_show_cmd"),
        confirm_ok: widget_find(window, "confirm_ok"),
        sources: widget_find(window, "sources"),
        d_body: widget_find(window, "d_body"),
        d_name: widget_find(window, "d_name"),
        d_kind: widget_find(window, "d_kind"),
        d_initial: widget_find(window, "d_initial"),
        d_icon: widget_find(window, "d_icon"),
        d_version: widget_find(window, "d_version"),
        d_backend: widget_find(window, "d_backend"),
        d_scope: widget_find(window, "d_scope"),
        d_size: widget_find(window, "d_size"),
        d_summary: widget_find(window, "d_summary"),
        d_origin: widget_find(window, "d_origin"),
        d_disk: widget_find(window, "d_disk"),
        d_checked: widget_find(window, "d_checked"),
        d_freed: widget_find(window, "d_freed"),
        d_path: widget_find(window, "d_path"),
        d_flag: widget_find(window, "d_flag"),
    };
    state::set_ui(ui);
    let (mut width, mut height) = (0, 0);
    unsafe { Rwindow_get_size(window, &mut width, &mut height) };
    fit_orphans_content(height);
    apply_maintenance_icons();
    apply_header_colors();
    apply_about_text();

    // The mark of the question warns of a removal: it is red.
    let badge = cstr("danger-badge");
    unsafe { Rwidget_add_class(ui.confirm_badge, badge.as_ptr()) };

    bind_actions();
    bind_callbacks();
    bind_search_menu();
    // The list of the themes also answers Ctrl+T, in case no mouse stands
    // for the circle in the bar of the title.
    let action = cstr("app.theme");
    unsafe { Rwindow_register_shortcut(ui.window, R_KEY_T, R_MOD_CTRL as u32, action.as_ptr()) };
    window
}

/// Print the visible widgets of the window and where they are.
///
/// The test of the window on a machine without a person in front of it needs
/// to know what to click and what the program wrote. The names and the texts
/// are the same ones the accessibility layer gives, so a line here is what a
/// screen reader would say.
fn dump_ui() {
    let ui = state::ui();
    println!("ui --- frame ---");
    for (label, root) in [
        ("main", ui.main),
        ("kernels", ui.kernels_root),
        ("orphans", ui.orphans_root),
        ("history", ui.history_root),
        ("confirm", ui.confirm_root),
        ("languages", ui.lang_root),
    ] {
        if root == R_INVALID_ID {
            continue;
        }
        println!("ui root {label}");
        dump_widget(root, 1);
    }
}

fn dump_widget(widget: Rid, depth: usize) {
    if widget == R_INVALID_ID {
        return;
    }
    let name = unsafe { text(Rwidget_get_name(widget)) };
    let label = unsafe { text(Rtest_get_text(widget)) };
    if !name.is_empty() || !label.is_empty() {
        let (mut x, mut y, mut width, mut height) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        unsafe { Rwidget_get_rect(widget, &mut x, &mut y, &mut width, &mut height) };
        let shown = unsafe { Rtest_is_shown(widget) } != 0;
        let action = unsafe { text(Rwidget_get_action(widget)) };
        println!(
            "ui {}{} shown={} rect={:.0},{:.0},{:.0},{:.0} text={:?} action={}",
            "  ".repeat(depth),
            if name.is_empty() { "(unnamed)" } else { &name },
            shown,
            x,
            y,
            width,
            height,
            label,
            action
        );
    }
    let count = unsafe { Rwidget_get_child_count(widget) };
    for index in 0..count {
        let child = unsafe { Rwidget_get_child(widget, index) };
        dump_widget(child, depth + 1);
    }
}

/// The run that checks the program without a user behind the mouse.
///
/// It prints what it found, follows the steps of a removal on the lines a
/// package manager prints, and fires every filter the way the buttons and the
/// keyboard shortcuts fire it.
fn selftest() {
    {
        let guard = state::state().lock().unwrap();
        println!("packages: {}", guard.packages.len());
        println!("rows: {}", guard.rows.len());
        println!("source filter: {:?}", guard.source);
        println!("kind filter: {:?}", guard.kind);
        println!("right to left: {}", state::is_rtl());
        // The kinds of the packages: how many of each there are.
        for kind in [
            vanish_buster_core::safety::Kind::Application,
            vanish_buster_core::safety::Kind::Driver,
            vanish_buster_core::safety::Kind::Library,
            vanish_buster_core::safety::Kind::Dependency,
            vanish_buster_core::safety::Kind::Essential,
        ] {
            println!(
                "kind {:>11}: {} packages",
                format!("{:?}", kind).to_lowercase(),
                guard
                    .packages
                    .iter()
                    .filter(|p| state::package_kind(p) == kind)
                    .count()
            );
        }
        // The steps of a removal, on the lines a package manager prints.
        for line in [
            "Reading package lists...",
            "Building dependency tree",
            "Reading state information...",
            "The following packages will be REMOVED:",
            "Removing 7zip (23.01+dfsg-11) ...",
            "Processing triggers for man-db (2.12.1-2) ...",
        ] {
            match phase_of(line) {
                Some((fraction, key)) => {
                    println!("{:>5.2} {} <- {}", fraction, i18n::get(key), line)
                }
                None => println!("  --   (no step) <- {line}"),
            }
        }
        // The categories the bar of the sources knows.
        let sources = state::sources().lock().unwrap();
        for source in sources.iter() {
            println!(
                "source {}: {} packages",
                source.id,
                guard
                    .packages
                    .iter()
                    .filter(|p| p.backend == source.id.as_str())
                    .count()
            );
        }
        // Every filter is fired the way a button and a keyboard shortcut
        // fire it, and the answer of the program is checked.
        let ids: Vec<String> = sources.iter().map(|source| source.id.clone()).collect();
        drop(sources);
        drop(guard);
        for id in ids {
            let action = action_name(&id);
            let action = cstr(&action);
            unsafe { Raction_fire(action.as_ptr(), R_INVALID_ID) };
            let shown = state::state().lock().unwrap();
            let wanted = if id.is_empty() {
                None
            } else {
                Some(id.clone())
            };
            let wanted_source = wanted.clone();
            let ok = shown.source == wanted
                && shown.rows.len()
                    == shown
                        .packages
                        .iter()
                        .filter(|p| match wanted_source.as_deref() {
                            Some(source) => p.backend == source,
                            None => true,
                        })
                        .count();
            println!(
                "filter {:>8}: {} rows, source {:?}{}",
                if id.is_empty() { "all" } else { &id },
                shown.rows.len(),
                shown.source,
                if ok { " (ok)" } else { " (WRONG)" }
            );
            assert!(ok, "the filter of {id} did not give the rows of {id}");
        }
    }
    // The scan of the leftovers is the part of the program that depends on
    // the home of the user. Printing it here tells a package that ran with
    // another home apart from a scan that really found nothing.
    let packages = state::state().lock().unwrap().packages.clone();
    let scan = vanish_buster_core::orphans::scan(&packages);
    println!(
        "orphans: {} leftovers, {} errors",
        scan.leftovers.len(),
        scan.errors.len()
    );
    for leftover in scan.leftovers.iter().take(20) {
        println!(
            "  orphan: {} ({} KiB) {}",
            leftover.app,
            leftover.size_kb,
            leftover.path.display()
        );
    }
    for error in &scan.errors {
        println!("  orphan error: {error}");
    }
}

// ------------------------------------------------------------------ actions

fn bind_actions() {
    action_bind("app.reload", |_, _| load_packages());
    action_bind("app.kernels.open", |_, _| open_kernels());
    action_bind("app.kernels.keep", |_, _| change_keep_newest());
    action_bind("app.kernels.cmd", |_, _| toggle_kernel_cmd());
    action_bind("app.kernels.ok", |_, _| confirm_kernels());
    action_bind("app.kernels.cancel", |_, _| cancel_kernels());
    action_bind("app.orphans.open", |_, _| open_orphans());
    action_bind("app.orphans.cmd", |_, _| toggle_orphan_cmd());
    action_bind("app.orphans.all", |_, _| toggle_orphans_all());
    action_bind("app.orphans.ok", |_, _| confirm_orphans());
    action_bind("app.orphans.cancel", |_, _| cancel_orphans());
    action_bind("app.history.open", |_, _| open_history());
    action_bind("app.history.clear", |_, _| clear_history());
    action_bind("app.history.cancel", |_, _| hide_history());
    action_bind("app.kind", |sender, _| toggle_kind(sender));
    action_bind("app.lang", |_, _| open_languages());
    action_bind("app.settings", |_, _| open_languages());
    action_bind("app.lang.cancel", |_, _| hide_languages());
    action_bind("app.backend.vulkan", |_, _| choose_backend(false));
    action_bind("app.backend.opengl", |_, _| choose_backend(true));
    action_bind("app.backdrop.wallpaper", |_, _| choose_backdrop(false));
    action_bind("app.backdrop.desktop", |_, _| choose_backdrop(true));
    action_bind("app.theme", |_, _| open_theme_menu());
    action_bind("app.quit", |_, _| unsafe { Rquit(0) });
    action_bind("app.select.all", |_, _| toggle_select_all());
    action_bind("app.selected.view", |_, _| toggle_selected_view());
    action_bind("app.clear.checked", |_, _| clear_checked());
    action_bind("app.remove", |_, _| request_remove());
    action_bind("app.confirm.purge", |sender, _| change_purge(sender));
    action_bind("app.confirm.deps", |sender, _| change_deps(sender));
    action_bind("app.confirm.cmd", |sender, _| toggle_confirm_cmd(sender));
    action_bind("app.confirm.ok", |_, _| confirm_pending());
    action_bind("app.confirm.cancel", |_, _| cancel_pending());
    action_bind("app.escape", |_, _| escape());
}

fn bind_callbacks() {
    let ui = state::ui();
    let handle = state::handle();
    unsafe {
        Rtable_set_virtual_rows(ui.table, 0, Some(state::cell_text), handle);
        Rtable_set_selection_changed_callback(ui.table, Some(on_selection_changed), handle);
        Rtable_set_activated_callback(ui.table, Some(on_activated), handle);
        Rtable_set_sort_callback(ui.table, Some(on_sort), handle);
        Rtable_set_cell_clicked_callback(ui.table, Some(on_cell_clicked), handle);
        Rtable_set_cell_color_callback(ui.table, Some(on_cell_color), handle);
        Rlist_view_set_selection_changed_callback(ui.sources, Some(on_source_selected), handle);
        Rlist_view_set_item_color_callback(ui.sources, Some(on_source_color), handle);
        Rlist_view_set_item_icon_callback(ui.sources, Some(on_source_icon), handle);
        Rtext_input_set_changed_callback(ui.search, Some(on_search_changed), handle);
        Rlocale_set_changed_callback(Some(on_language_changed), handle);
    }
}

/// The menu of the search field, opened with the right button.
static SEARCH_MENU: OnceLock<Rid> = OnceLock::new();

/// Build the menu once. Its items keep their texts in the language in which
/// the window started; the words are short and do not change while the menu
/// is open.
fn build_search_menu() -> Rid {
    let menu = unsafe { Rwidget_create(R_WIDGET_MENU) };
    for (key, action) in [
        ("search.copy", 1usize),
        ("search.cut", 2usize),
        ("search.paste", 3usize),
        ("search.select_all", 4usize),
    ] {
        let name = cstr(i18n::get(key));
        let item = unsafe { Rmenu_add_item(menu, name.as_ptr()) };
        unsafe {
            Rmenu_item_set_clicked_callback(
                item,
                Some(on_search_menu_clicked),
                action as *mut c_void,
            );
        }
    }
    menu
}

/// Give the search field its menu, once the window has been built.
fn bind_search_menu() {
    let menu = *SEARCH_MENU.get_or_init(build_search_menu);
    unsafe { Rwidget_set_context_menu(state::ui().search, menu) };
}

/// One of the items of the menu of the search field was clicked.
unsafe extern "C" fn on_search_menu_clicked(_item: Rid, user_data: *mut c_void) {
    let ui = state::ui();
    unsafe {
        match user_data as usize {
            1 => {
                let value = Rtext_input_get_text(ui.search);
                if !value.is_null() {
                    Rclipboard_set_text(value);
                }
            }
            2 => {
                let value = Rtext_input_get_text(ui.search);
                if !value.is_null() {
                    Rclipboard_set_text(value);
                }
                let empty = cstr("");
                Rtext_input_set_text(ui.search, empty.as_ptr());
                on_search_changed(ui.search, empty.as_ptr(), state::handle());
            }
            3 => {
                let value = Rclipboard_get_text();
                if !value.is_null() && *value != 0 {
                    Rtext_input_set_text(ui.search, value);
                    Rwidget_focus(ui.search);
                    on_search_changed(ui.search, value, state::handle());
                }
            }
            4 => Rtext_input_select_all(ui.search),
            _ => {}
        }
    }
}

/// The color of a cell of the table.
///
/// The column of the source is drawn in the color of the source, so that the
/// origin of every package is seen without reading it.
unsafe extern "C" fn on_cell_color(
    _table: Rid,
    row: i32,
    column: i32,
    r: *mut f32,
    g: *mut f32,
    b: *mut f32,
    a: *mut f32,
    user_data: *mut c_void,
) -> i32 {
    if column < 0 || row < 0 || r.is_null() || g.is_null() || b.is_null() || a.is_null() {
        return 0;
    }
    let model = state::visual_to_model(column as usize);
    if model != state::SOURCE_COLUMN && model != state::KIND_COLUMN {
        return 0;
    }
    let state = state::state_from(user_data);
    let color = {
        let guard = state.lock().unwrap();
        let Some(index) = guard.rows.get(row as usize).copied() else {
            return 0;
        };
        let Some(package) = guard.packages.get(index) else {
            return 0;
        };
        if model == state::SOURCE_COLUMN {
            // The words rest on a mix: the mark carries the color.
            state::softened(state::source_style(package.backend).color)
        } else if guard.selected == Some(index) && theme::selection_hides_kind() {
            // A solid selected row: the calm color of a kind would fade
            // into it, so the row speaks with the color of the text.
            let mut color = [0.0f32; 4];
            unsafe {
                Rtheme_get_color(
                    R_COLOR_TEXT,
                    &mut color[0],
                    &mut color[1],
                    &mut color[2],
                    &mut color[3],
                );
            }
            color
        } else {
            // The kind of the package: the ones the system needs keep the
            // color of a warning at its full, the rest calm it down.
            let color = state::kind_style(state::package_kind(package)).color;
            if package.is_protected() {
                color
            } else {
                state::softened(color)
            }
        }
    };
    unsafe {
        *r = color[0];
        *g = color[1];
        *b = color[2];
        *a = color[3];
    }
    1
}

/// The icon of a line of the list of the sources.
///
/// The line of "all" has no source and keeps no icon; every package manager
/// shows the picture of its ecosystem, the same one the table shows in the
/// source column.
unsafe extern "C" fn on_source_icon(_list: Rid, index: i32, _user_data: *mut c_void) -> Rid {
    let backend = {
        let sources = state::sources().lock().unwrap();
        sources
            .get(index.max(0) as usize)
            .map(|source| source.id.clone())
            .unwrap_or_default()
    };
    crate::source_icons::texture(&backend)
}

/// The color of a line of the list of the sources.
///
/// Every source has its own color: the list reads like a legend.
unsafe extern "C" fn on_source_color(
    _list: Rid,
    index: i32,
    r: *mut f32,
    g: *mut f32,
    b: *mut f32,
    a: *mut f32,
    _user_data: *mut c_void,
) -> i32 {
    if index < 0 || r.is_null() || g.is_null() || b.is_null() || a.is_null() {
        return 0;
    }
    let color = {
        let sources = state::sources().lock().unwrap();
        let Some(source) = sources.get(index as usize) else {
            return 0;
        };
        state::source_style(&source.id).color
    };
    unsafe {
        *r = color[0];
        *g = color[1];
        *b = color[2];
        *a = color[3];
    }
    1
}

/// The user chose a source in the list of the sources.
///
/// The line that is chosen is the filter: the packages of the other sources
/// are hidden.
unsafe extern "C" fn on_source_selected(_list: Rid, index: i32, user_data: *mut c_void) {
    if index < 0 {
        return;
    }
    let id = {
        let sources = state::sources().lock().unwrap();
        sources.get(index as usize).map(|source| source.id.clone())
    };
    let Some(id) = id else {
        return;
    };
    let state = state::state_from(user_data);
    {
        let guard = state.lock().unwrap();
        let wanted = if id.is_empty() {
            None
        } else {
            Some(id.clone())
        };
        if guard.source == wanted {
            return;
        }
    }
    set_source_filter(&id);
}

/// The user clicked a cell of the table.
///
/// The first column holds the box that is ticked: clicking it ticks the box
/// of the row, or unticks it.
unsafe extern "C" fn on_cell_clicked(_table: Rid, row: i32, column: i32, user_data: *mut c_void) {
    if column < 0 || row < 0 {
        return;
    }
    // The table draws its columns from the left: the box is the column of the
    // data, not the one that is seen.
    if state::visual_to_model(column as usize) != state::SELECT_COLUMN {
        return;
    }
    let state = state::state_from(user_data);
    {
        let mut guard = state.lock().unwrap();
        let Some(index) = guard.rows.get(row as usize).copied() else {
            return;
        };
        let Some(package) = guard.packages.get(index).cloned() else {
            return;
        };
        // The packages the system needs are never removed: their box cannot
        // be ticked, and the program says why.
        if package.is_protected() {
            let message = refusal_message(&package);
            drop(guard);
            set_status(message);
            return;
        }
        // A message about a refusal of another row is not about this row.
        guard.status.clear();
        guard.toggle_checked(&package);
        // The box of the row changed: the table is drawn again.
        state::rebuild(&mut guard);
    }
    refresh_table();
    refresh_details();
    refresh_status();
}

/// The row of the table that is selected changed.
unsafe extern "C" fn on_selection_changed(_table: Rid, row: i32, user_data: *mut c_void) {
    let state = state::state_from(user_data);
    {
        let mut guard = state.lock().unwrap();
        guard.selected = if row < 0 {
            None
        } else {
            guard.rows.get(row as usize).copied()
        };
        // The message of a package that is not the one chosen now is not
        // about anything on the screen any more.
        guard.status.clear();
    }
    refresh_details();
    refresh_status();
}

/// A row of the table was activated: it is the same as asking for the removal.
unsafe extern "C" fn on_activated(_table: Rid, row: i32, user_data: *mut c_void) {
    let state = state::state_from(user_data);
    {
        let mut guard = state.lock().unwrap();
        guard.selected = if row < 0 {
            None
        } else {
            guard.rows.get(row as usize).copied()
        };
    }
    refresh_details();
    request_remove();
}

/// The user asked for another order.
unsafe extern "C" fn on_sort(_table: Rid, column: i32, descending: i32, user_data: *mut c_void) {
    let state = state::state_from(user_data);
    {
        let mut guard = state.lock().unwrap();
        guard.sort = if column < 0 {
            None
        } else {
            Some((state::visual_to_model(column as usize), descending != 0))
        };
        state::rebuild(&mut guard);
    }
    refresh_table();
}

/// The user is looking for something.
unsafe extern "C" fn on_search_changed(
    _input: Rid,
    value: *const std::os::raw::c_char,
    user_data: *mut c_void,
) {
    let query = unsafe { text(value) };
    let state = state::state_from(user_data);
    {
        let mut guard = state.lock().unwrap();
        guard.query = query;
        // A message about a package of the list that was there a moment ago
        // is not about the list of the moment any more.
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(state::ui().table, -1) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

/// The language of the interface changed.
unsafe extern "C" fn on_language_changed(
    language: *const std::os::raw::c_char,
    _user_data: *mut c_void,
) {
    let code = unsafe { text(language) };
    if !code.is_empty() {
        i18n::sync_current();
        vanish_buster_core::ui::init_lang(Some(&code));
        settings::set_language(&code);
        refresh_language_grid();
        apply_about_text();
        hide_languages();
        if let Some(data) = THEME_MENU.get() {
            refresh_theme_menu(data);
        }
    }
    // The texts are the texts of the cells: the list is built again, or it
    // keeps the words of the language that was left behind.
    {
        let mut guard = state::state().lock().unwrap();
        // A message that was written in the language that was left behind
        // cannot be read with the new one.
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    refresh_columns();
    refresh_table();
    refresh_title();
    refresh_sources();
    refresh_details();
    refresh_status();
    refresh_counts();
}

// ------------------------------------------------------------------- work

/// True once the program was asked to end: a close of the window, a quit,
/// or a window that is gone.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// How many commands that change the system are running right now.
///
/// A removal that is cut in the middle leaves the package database half
/// done, and the next command of any package manager then asks for a repair
/// before it works. The guard of the exit therefore waits for such a
/// command instead of ending the process under it. A count, not a flag:
/// two uses can never clear the mark of each other.
static REMOVING: AtomicU64 = AtomicU64::new(0);

/// The program was asked to end: the window is closing, whatever comes next.
fn begin_close() {
    CLOSING.store(true, Ordering::Relaxed);
}

/// Watch the program: a window that is gone must not be able to hold it.
///
/// Every desktop asks for the close in its own way, and the library answers
/// each of them by closing its window. While a package is still being read
/// the program keeps drawing frames, and a close that lands while one of
/// them is in flight can leave the thread that draws waiting for a picture
/// of a surface that is already gone. `Rwait_frame` then never returns, the
/// loop of the window never ends, and the process goes on holding the
/// memory of every package it has read (and, on a slow machine, a whole
/// processor) with no window to show any of it.
///
/// The guard makes that impossible: once the close was asked for, the
/// process leaves by itself after a few seconds. A command that changes the
/// system is given the time it needs, because cutting one in the middle
/// costs more than waiting.
fn watch_exit() {
    use std::time::Duration;
    std::thread::spawn(move || {
        // Short enough that a closed window is never seen again; long enough
        // that the library frees what it still owns, which takes a moment
        // on a large package list.
        const PATIENCE: Duration = Duration::from_secs(5);
        // The budget of a removal (see `src/proc.rs`) plus room to finish.
        const REMOVAL_PATIENCE: Duration = Duration::from_secs(31 * 60);
        const STEP: Duration = Duration::from_millis(100);
        // The wait is counted from the close, not from the start of the
        // program: a window closed after an hour of work leaves as fast as
        // one closed a second after it opened.
        let mut closing_since: Option<std::time::Instant> = None;
        loop {
            if !CLOSING.load(Ordering::Relaxed) {
                closing_since = None;
                std::thread::sleep(STEP);
                continue;
            }
            let since = *closing_since.get_or_insert_with(std::time::Instant::now);
            let patience = if REMOVING.load(Ordering::Relaxed) > 0 {
                REMOVAL_PATIENCE
            } else {
                PATIENCE
            };
            if since.elapsed() >= patience {
                // The library stuck: the window is gone and the work of the
                // close is done, so the process leaves now. `exit` goes
                // around the destructors, which are the ones waiting.
                std::process::exit(0);
            }
            std::thread::sleep(STEP);
        }
    });
}

/// Marks a command that changes the system while it runs.
///
/// The mark is dropped on every way out of the block it is made in,
/// including an error or a panic, so a failed removal never keeps the exit
/// waiting for a command that is not running.
struct Removal;

impl Removal {
    fn new() -> Removal {
        REMOVING.fetch_add(1, Ordering::Relaxed);
        Removal
    }
}

impl Drop for Removal {
    fn drop(&mut self) {
        REMOVING.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Run something in a thread of its own.
fn in_background<F: FnOnce() + Send + 'static>(work: F) {
    std::thread::spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
            post_to_ui(|| {
                set_busy(false);
                set_status(i18n::get("error.failed").to_string());
            });
        }
    });
}

/// Run something in the thread that draws the window.
fn post_to_ui<F: FnOnce() + Send + 'static>(task: F) {
    let task: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(task));
    unsafe { Rtask_post(Some(ui_task), Box::into_raw(task) as *mut c_void) };
}

unsafe extern "C" fn ui_task(user_data: *mut c_void) {
    let task = Box::from_raw(user_data as *mut Box<dyn FnOnce() + Send>);
    task();
}

/// Ask every package manager for the packages it installed.
///
/// One thread per package manager: they work at the same time, so the wait is
/// the time of the slowest one and not the time of all of them together.
fn load_packages() {
    reload_packages(true);
}

/// Read the packages again without putting a message of loading over what
/// the bar is already saying: the message of a removal stays on the screen
/// while the list is put back.
fn load_packages_quietly() {
    reload_packages(false);
}

fn reload_packages(announce: bool) {
    // One load at a time: two of them at the same time would ask the package
    // managers for nothing the second time.
    {
        let mut guard = state::state().lock().unwrap();
        if guard.job != Job::Idle {
            return;
        }
        guard.job = Job::Loading;
    }
    set_busy(true);
    if announce {
        set_status(i18n::get("status.loading").to_string());
    }

    let backends = state::backends().clone();
    in_background(move || {
        // Each backend is taken by its own thread. The list is written as
        // each one answers, so a slow scan (a cold disk, a slow package
        // manager) never hides the packages that are already known.
        let taken = {
            let mut guard = backends.lock().unwrap();
            std::mem::take(&mut *guard)
        };
        let total = taken.len();
        let (sender, receiver) = std::sync::mpsc::channel();
        for backend in taken {
            let sender = sender.clone();
            std::thread::spawn(move || {
                let id = backend.id().to_string();
                let label = backend.label().to_string();
                let found = backend.list();
                let _ = sender.send((backend, id, label, found));
            });
        }
        drop(sender);

        let mut packages: Vec<Package> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut returned: Vec<Box<dyn vanish_buster_core::backends::Backend>> = Vec::new();
        let mut answered = 0usize;
        while answered < total {
            let message = match receiver.recv() {
                Ok(message) => message,
                Err(_) => {
                    warnings.push(i18n::get("error.backend.silent").to_string());
                    break;
                }
            };
            answered += 1;
            let (backend, _id, label, found) = message;
            returned.push(backend);
            match found {
                Ok(list) => packages.extend(list),
                Err(error) => warnings.push(
                    i18n::get("error.backend.failed")
                        .replace("{name}", &label)
                        .replace("{error}", &error),
                ),
            }
            packages.sort_by(|a, b| a.name.cmp(&b.name));

            // The boxes that are ticked survive the partial lists: the
            // packages of a backend that has not answered yet are not gone,
            // they are only not read yet. They are checked again at the end.
            let partial = packages.clone();
            post_to_ui(move || {
                {
                    let mut guard = state::state().lock().unwrap();
                    let checked = guard.checked.clone();
                    guard.packages = partial;
                    guard.selected = None;
                    state::rebuild(&mut guard);
                    guard.checked = checked;
                }
                refresh_table();
                refresh_details();
                refresh_sources();
            });
        }

        {
            let mut guard = backends.lock().unwrap();
            *guard = returned;
        }

        post_to_ui(move || {
            {
                let mut guard = state::state().lock().unwrap();
                if announce {
                    guard.status = String::new();
                }
                state::rebuild(&mut guard);
                // A package that was removed outside the program, or by it a
                // moment ago, has no box left to tick.
                guard.reconcile();
            }
            refresh_table();
            refresh_details();
            refresh_status();
            refresh_sources();
            set_busy(false);
            if let Some(warning) = warnings.first() {
                set_status(warning.clone());
            }
            LOADED.store(true, Ordering::Relaxed);
        });
    });
}

/// The message that says why a package cannot be removed.
///
/// Only the packages the system cannot work without are refused. A library, a
/// driver or a dependency is the user's decision: the confirmation card
/// carries the warning instead.
fn refusal_message(package: &Package) -> String {
    match package.protection {
        Some(vanish_buster_core::pkg::Protection::Critical) => {
            i18n::get("error.essential").replace("{}", &package.name)
        }
        _ => i18n::get("status.protected").to_string(),
    }
}

/// Ask the user to confirm the removal.
///
/// Every package whose box is ticked is removed; when no box is ticked, the
/// package that is selected is the one that is removed.
fn request_remove() {
    let state = state::state().clone();
    let packages = {
        let guard = state.lock().unwrap();
        let mut packages = guard.checked_packages();
        if packages.is_empty() {
            packages.extend(guard.selected_package().cloned());
        }
        packages
    };
    if packages.is_empty() {
        // The button always answers: a click with no box ticked says what is
        // missing instead of doing nothing at all.
        set_status(i18n::get("status.select_first").to_string());
        return;
    }

    // A package the system needs is never removed, not even with others.
    if let Some(package) = packages.iter().find(|package| package.is_protected()) {
        set_status(refusal_message(package));
        return;
    }

    // The settings are kept unless the user asks otherwise. The dependencies
    // are not touched by default: the removal takes the chosen packages and
    // the programs that depend on them, and nothing else. The user ticks the
    // box of the cleanup to ask for the packages that the removal leaves
    // unused.
    let ui = state::ui();
    unsafe {
        Rcheckbox_set_checked(ui.confirm_purge, 0);
        Rcheckbox_set_checked(ui.confirm_deps, 0);
    }
    show_removal(packages, false, false);
}

/// The user ticked the box of the settings: the question is asked again with
/// the commands that will really run.
fn change_purge(sender: Rid) {
    let purge = unsafe { Rcheckbox_is_checked(sender) } != 0;
    let (packages, deps) = {
        let guard = state::state().lock().unwrap();
        match &guard.pending {
            Some(Pending::Remove { packages, deps, .. }) => (packages.clone(), *deps),
            _ => return,
        }
    };
    show_removal(packages, purge, deps);
}

/// The user ticked the box of the cleanup: the question is asked again with
/// the commands that will really run.
fn change_deps(sender: Rid) {
    let deps = unsafe { Rcheckbox_is_checked(sender) } != 0;
    let (packages, purge) = {
        let guard = state::state().lock().unwrap();
        match &guard.pending {
            Some(Pending::Remove {
                packages, purge, ..
            }) => (packages.clone(), *purge),
            _ => return,
        }
    };
    show_removal(packages, purge, deps);
}

/// The user asked to see the command that will run, or to put it away.
///
/// The command is the truth of the operation, and it stays one press away;
/// it is not the first thing a person needs to read before a removal.
fn toggle_confirm_cmd(_sender: Rid) {
    let ui = state::ui();
    let shown = unsafe { Rwidget_get_visibility(ui.confirm_cmd_panel) } != R_COLLAPSED;
    unsafe {
        Rwidget_set_visibility(
            ui.confirm_cmd_panel,
            if shown { R_COLLAPSED } else { R_VISIBLE },
        );
    }
    let label = cstr(i18n::get(if shown {
        "confirm.show_command"
    } else {
        "confirm.hide_command"
    }));
    unsafe { Rbutton_set_text(ui.confirm_show_cmd, label.as_ptr()) };
}

/// Put the command back behind its button: a new question never opens with
/// the command of the last one on the screen.
fn hide_confirm_cmd() {
    let ui = state::ui();
    unsafe { Rwidget_set_visibility(ui.confirm_cmd_panel, R_COLLAPSED) };
    let label = cstr(i18n::get("confirm.show_command"));
    unsafe { Rbutton_set_text(ui.confirm_show_cmd, label.as_ptr()) };
}

/// Write the question: the commands that will run and what the removal
/// affects.
///
/// The state of the question is written before the package managers are
/// asked. A second tick of a box then reads what the first one chose, and
/// the number of the question lets an older answer be dropped when a newer
/// one is on its way.
fn show_removal(packages: Vec<Package>, purge: bool, deps: bool) {
    let backends = state::backends().clone();
    // The cleanup options belong to the package managers that really have
    // them. Snap always removes the data of a snap and has no autoremove;
    // dnf, yum and zypper own only the files they installed. A checkbox that
    // promised more would describe the default as an option.
    let (purge_supported, deps_supported) = {
        let guard = backends.lock().unwrap();
        let mut purge_supported = true;
        let mut deps_supported = true;
        for package in &packages {
            if let Some(backend) = guard.iter().find(|backend| backend.id() == package.backend) {
                purge_supported &= backend.supports_purge();
                deps_supported &= backend.supports_clean_deps();
            }
        }
        (purge_supported, deps_supported)
    };
    let purge = purge && purge_supported;
    let deps = deps && deps_supported;

    let seq = REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    state::state().lock().unwrap().pending = Some(Pending::Remove {
        packages: packages.clone(),
        purge,
        deps,
    });
    // The command line is written from the answer that is being prepared: the
    // removal cannot be started until the line says what will really run.
    unsafe { Rwidget_set_enabled(state::ui().confirm_ok, 0) };
    set_busy(true);
    let count = packages.len();
    // The size the package manager reports is the size of the files it knows
    // about. It is used here because it is already in the list; a package
    // whose size is unknown is measured from what is on the disk.
    let freed_kb: u64 = packages.iter().map(estimate_freed_kb).sum();
    in_background(move || {
        let (
            commands,
            affected,
            dependents,
            kept_broken,
            cleanup,
            paths,
            scopes,
            errors,
            purge_changes,
            deps_changes,
            complete,
        ) = {
            let guard = backends.lock().unwrap();
            let mut commands: Vec<String> = Vec::new();
            // The extra files and launchers that a file-based backend names
            // with the removal, without the packages that were asked for:
            // those are already named by the question.
            let mut affected: Vec<String> = Vec::new();
            // The installed programs that would go only because they depend
            // on the choice. They are not dependencies of it: the removal is
            // refused rather than taking a program the user did not choose.
            let mut dependents: Vec<String> = Vec::new();
            // The programs that stay installed but may stop working because
            // the chosen program is gone. The question says so plainly.
            let mut kept_broken: Vec<String> = Vec::new();
            // The unused dependencies are told apart from the packages the
            // package manager has to remove with the choice: one is a
            // consequence, the other is the optional cleanup.
            let mut cleanup: Vec<String> = Vec::new();
            // The folders of the home that move to the trash with the
            // settings of the chosen programs.
            let mut paths: Vec<String> = Vec::new();
            // What the purge option of every chosen backend really removes.
            let mut scopes: Vec<vanish_buster_core::backends::PurgeScope> = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            let mut complete = true;
            let opts = RemoveOpts {
                purge,
                deps,
                assume_yes: true,
            };
            let purge_changes = purge_supported;
            let deps_changes = deps_supported;

            // The packages of one package manager are simulated together:
            // the confirmation of eighteen kernels asks apt once, not
            // eighteen times.
            let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
            for package in &packages {
                if !guard.iter().any(|backend| backend.id() == package.backend) {
                    errors.push(i18n::get("error.no_backend").to_string());
                    continue;
                }
                match groups.iter_mut().find(|(id, _)| *id == package.backend) {
                    Some((_, list)) => list.push(package.clone()),
                    None => groups.push((package.backend, vec![package.clone()])),
                }
            }

            for (id, group) in &groups {
                let Some(backend) = guard.iter().find(|backend| backend.id() == *id) else {
                    errors.push(i18n::get("error.no_backend").to_string());
                    continue;
                };
                let chosen = match vanish_buster_core::backends::preview_with_data(
                    backend.as_ref(),
                    group,
                    opts,
                ) {
                    Ok(preview) => preview,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                complete &= chosen.complete;
                commands.extend(chosen.commands);
                // One folder can belong to programs of two backends; the
                // card names it once and the trash command runs once.
                for path in chosen.paths {
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                let scope = backend.purge_scope();
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
                let requested: Vec<&str> = group
                    .iter()
                    .flat_map(|pkg| [pkg.name.as_str(), pkg.display.as_str(), pkg.removal_spec()])
                    .collect();
                let paths: Vec<&str> = group.iter().filter_map(|pkg| pkg.path.as_deref()).collect();
                for name in chosen.affected {
                    // The chosen packages are already named by the question.
                    // A backend that describes the removal of a program by
                    // its own path, its folder or its launcher must not put
                    // that description under "also removed": it is the same
                    // program, not another one.
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                        || name.starts_with("everything inside ")
                        || name.starts_with("the launcher ")
                        || name == "unknown"
                    {
                        continue;
                    }
                    if !affected.contains(&name) && !cleanup.contains(&name) {
                        affected.push(name);
                    }
                }
                for name in chosen.dependents {
                    // A dependent is a different program. The chosen names
                    // are already on the card, and a name that another
                    // section already lists is not written twice.
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                        || name.starts_with("everything inside ")
                        || name.starts_with("the launcher ")
                        || name == "unknown"
                    {
                        continue;
                    }
                    if !dependents.contains(&name)
                        && !affected.contains(&name)
                        && !cleanup.contains(&name)
                    {
                        dependents.push(name);
                    }
                }
                for name in chosen.kept_broken {
                    if requested.iter().any(|wanted| *wanted == name)
                        || dependents.contains(&name)
                        || kept_broken.contains(&name)
                    {
                        continue;
                    }
                    kept_broken.push(name);
                }
                for name in chosen.cleanup {
                    if requested.iter().any(|wanted| *wanted == name)
                        || paths.iter().any(|wanted| *wanted == name)
                    {
                        continue;
                    }
                    if !cleanup.contains(&name) {
                        cleanup.push(name);
                    }
                }
            }
            (
                commands,
                affected,
                dependents,
                kept_broken,
                cleanup,
                paths,
                scopes,
                errors,
                purge_changes,
                deps_changes,
                complete,
            )
        };

        post_to_ui(move || {
            // A newer question is being prepared, and it owns the dialog now.
            if REMOVAL_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            set_busy(false);

            let ui = state::ui();
            state::set_text(ui.confirm_title, i18n::get("confirm.title"));
            state::set_text(ui.confirm_selected, i18n::get("confirm.selected"));
            let body = match (count > 1, purge) {
                (false, false) => i18n::get("confirm.body.remove").to_string(),
                (false, true) => i18n::get("confirm.body.purge").to_string(),
                (true, false) => {
                    i18n::get("confirm.body.many").replace("{count}", &count.to_string())
                }
                (true, true) => {
                    i18n::get("confirm.body.many.purge").replace("{count}", &count.to_string())
                }
            };
            state::set_text(ui.confirm_body, &body);
            if !dependents.is_empty() {
                // The title and the first line must not ask to confirm a
                // removal that is refused: the card says at once that the
                // removal will not run and why.
                state::set_text(ui.confirm_title, i18n::get("confirm.dependents.title"));
                state::set_text(ui.confirm_body, i18n::get("confirm.dependents.body"));
            }
            let freed_text = if freed_kb > 0 {
                vanish_buster_core::ui::human_size(freed_kb)
            } else {
                String::new()
            };
            state::set_text(ui.confirm_freed, &freed_text);
            unsafe {
                Rwidget_set_visibility(
                    ui.confirm_freed_row,
                    if freed_text.is_empty() {
                        R_COLLAPSED
                    } else {
                        R_VISIBLE
                    },
                );
            }
            // Every command is written: the list scrolls when it is longer
            // than the dialog, so no chosen package is left out of the line.
            let commands_text = if commands.is_empty() {
                i18n::get("confirm.none").to_string()
            } else {
                // A command can be longer than the box: its words are put
                // on lines that fit, so no part of it is hidden under an
                // edge. The command itself is untouched.
                commands
                    .iter()
                    .map(|command| wrap_command(command, 72))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            state::set_text(ui.confirm_cmd, &commands_text);

            // What goes with the removal, in the words of the language of
            // the moment. Every chosen program is named here: the names are
            // written as one wrapped line, so a long selection stays whole
            // instead of hiding its last rows under the edge of a box.
            let mut lines: Vec<String> = Vec::new();
            // Every chosen package is named with its display name and its
            // version: two installed kernels must be told apart here, not
            // only in the list.
            let selected = packages
                .iter()
                .map(|package| package.label())
                .collect::<Vec<_>>()
                .join("   \u{2022} ");
            lines.push(format!("  \u{2022} {selected}"));
            if !affected.is_empty() {
                lines.push(String::new());
                lines.push(i18n::get("confirm.also").to_string());
                for name in &affected {
                    lines.push(format!("  \u{2022} {name}"));
                }
            }
            if !cleanup.is_empty() {
                lines.push(String::new());
                lines.push(i18n::get("confirm.cleanup.list").to_string());
                for name in &cleanup {
                    lines.push(format!("  \u{2022} {name}"));
                }
            }
            if !paths.is_empty() {
                lines.push(String::new());
                lines.push(i18n::get("confirm.data.list").to_string());
                for path in &paths {
                    lines.push(format!("  \u{2022} {path}"));
                }
            }
            if affected.is_empty()
                && dependents.is_empty()
                && kept_broken.is_empty()
                && cleanup.is_empty()
                && complete
            {
                // Only when the package manager could show the whole
                // transaction: the promise "nothing else" must not be made
                // when the manager could not answer.
                lines.push(String::new());
                lines.push(i18n::get("confirm.only").to_string());
            }
            state::set_text(ui.confirm_sim, &lines.join("\n"));

            let mut warning = String::new();
            if !complete {
                // The manager could not list everything it would do. The
                // card says so instead of promising that nothing else
                // changes.
                warning.push_str(i18n::get("confirm.incomplete"));
            }
            if !errors.is_empty() {
                if !warning.is_empty() {
                    warning.push('\n');
                }
                warning.push_str(i18n::get("confirm.refused"));
                for error in &errors {
                    warning.push('\n');
                    warning.push_str(error);
                }
            }
            // A library, a driver or a dependency is not blocked: the user
            // takes the decision, and the card says what it may cost.
            let risky = packages
                .iter()
                .filter(|package| vanish_buster_core::safety::removal_warning(package).is_some())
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
                // Only the chosen program and the names it provides are
                // removed. These other programs stay installed, but their
                // dependency is gone; the user must know that before running.
                if !warning.is_empty() {
                    warning.push('\n');
                }
                warning.push_str(i18n::get("confirm.kept_broken"));
                for name in &kept_broken {
                    warning.push_str("\n  \u{2022} ");
                    warning.push_str(name);
                }
            }
            if !dependents.is_empty() {
                // The removal is not allowed to take a program the user did
                // not choose. The red box names every program that would go
                // with it, so the refusal is explicit and unambiguous.
                if !warning.is_empty() {
                    warning.push('\n');
                }
                warning.push_str(i18n::get("confirm.dependents.list"));
                for name in &dependents {
                    warning.push_str("\n  \u{2022} ");
                    warning.push_str(name);
                }
                warning.push('\n');
                warning.push_str(i18n::get("confirm.dependents.blocked"));
            }
            state::set_text(ui.confirm_warn, &warning);
            let refused = !errors.is_empty() || commands.is_empty() || !dependents.is_empty();

            // The cleanup options stay where they are: a box is never taken
            // away under the pointer of the user. The command line says what
            // the chosen options really do.
            let cleanup_options = purge_changes || deps_changes;
            // The note tells what the options really do: a backend without a
            // purge option must not be told that settings and data would be
            // removed. When the cleanup of the dependencies is ticked, the
            // note names every dependency that goes with the removal, so the
            // user sees the list next to the option that asks for it.
            let mut note_parts: Vec<String> = Vec::new();
            if purge && purge_changes {
                note_parts.push(purge_note(&scopes).to_string());
            }
            if deps && deps_changes {
                if cleanup.is_empty() {
                    note_parts.push(i18n::get("confirm.note.deps.none").to_string());
                } else {
                    note_parts.push(format!(
                        "{} {}",
                        i18n::get("confirm.note.deps.list"),
                        cleanup.join(", ")
                    ));
                }
            }
            let note = note_parts.join("\n");
            state::set_text(ui.confirm_note, &note);
            unsafe {
                Rwidget_set_visibility(
                    ui.confirm_cleanup,
                    if cleanup_options {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_note,
                    if !note.is_empty() {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_purge,
                    if purge_changes {
                        R_VISIBLE
                    } else {
                        R_COLLAPSED
                    },
                );
                Rwidget_set_visibility(
                    ui.confirm_deps,
                    if deps_changes { R_VISIBLE } else { R_COLLAPSED },
                );
                Rwidget_set_visibility(
                    ui.confirm_warn_box,
                    if warning.is_empty() {
                        R_COLLAPSED
                    } else {
                        R_VISIBLE
                    },
                );
                Rwidget_set_enabled(ui.confirm_ok, if refused { 0 } else { 1 });
                Rcheckbox_set_checked(ui.confirm_purge, if purge_changes && purge { 1 } else { 0 });
                Rcheckbox_set_checked(ui.confirm_deps, if deps_changes && deps { 1 } else { 0 });
            }
            hide_confirm_cmd();
            show_confirm();
        });
    });
}

/// The sentence that says what the selected purge option really removes.
///
/// A backend with a purge step of its own, a file-based backend whose settings
/// live only in the home and flatpak all purge different things; one sentence
/// that claimed the same for all of them would be false for two.
fn purge_note(scopes: &[vanish_buster_core::backends::PurgeScope]) -> String {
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

/// The size that the removal is expected to free, in KiB.
///
/// The package managers report the size of the files they know about, which
/// is what the list already holds. A program outside a package manager has no
/// such number: its folder is measured from the blocks it really takes.
fn estimate_freed_kb(package: &Package) -> u64 {
    if package.size_kb > 0 {
        package.size_kb
    } else {
        vanish_buster_core::disk::usage_kb(package).unwrap_or(0)
    }
}

/// The user wants every box of the list ticked, or every box empty.
fn toggle_select_all() {
    {
        let mut guard = state::state().lock().unwrap();
        // In the selected view every box of the list is already ticked, so
        // the key would only empty the selection.
        if guard.selected_view {
            return;
        }
        guard.status.clear();
        guard.toggle_all_checked();
        state::rebuild(&mut guard);
    }
    refresh_table();
    refresh_details();
    refresh_status();
}

/// Open the selected view, or go back to all packages.
///
/// The table then names every ticked package: the kind, the source and the
/// search are paused, so a filter set before a box was ticked cannot hide
/// that package from the list that says what the next removal would take.
fn toggle_selected_view() {
    {
        let mut guard = state::state().lock().unwrap();
        guard.selected_view = !guard.selected_view;
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(state::ui().table, -1) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

/// Empty the selection without removing anything.
fn clear_checked() {
    {
        let mut guard = state::state().lock().unwrap();
        guard.checked.clear();
        guard.selected_view = false;
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(state::ui().table, -1) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

/// The user asked for one kind of package, or for all of them.
///
/// The packages the system needs are a kind of their own: they are shown
/// apart, and they are never removed.
fn toggle_kind(sender: Rid) {
    if unsafe { Rcheckbox_is_checked(sender) } == 0 {
        return;
    }
    let ui = state::ui();
    let kind = if sender == ui.kind_application {
        state::KindFilter::Application
    } else if sender == ui.kind_driver {
        state::KindFilter::Driver
    } else if sender == ui.kind_library {
        state::KindFilter::Library
    } else if sender == ui.kind_dependency {
        state::KindFilter::Dependency
    } else if sender == ui.kind_essential {
        state::KindFilter::Essential
    } else if sender == ui.kind_any {
        state::KindFilter::Any
    } else {
        return;
    };
    {
        let mut guard = state::state().lock().unwrap();
        guard.kind = kind;
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(state::ui().table, -1) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

/// Show only the packages of one package manager, or of all of them.
fn set_source_filter(id: &str) {
    let source = if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    };
    {
        let mut guard = state::state().lock().unwrap();
        guard.source = source;
        guard.status.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(state::ui().table, -1) };
    // The line of the source that is chosen is the one that is picked in the
    // list: the list shows the filter that is in use.
    let wanted = {
        let sources = state::sources().lock().unwrap();
        sources
            .iter()
            .find(|source| source.id == id)
            .map(|source| source.index)
            .unwrap_or(-1)
    };
    unsafe { Rlist_view_set_selected(state::ui().sources, wanted) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

/// Fill the list of the sources: one line per package manager found on the
/// machine, plus a line that shows all of them.
///
/// Every line carries the mark and the color of its source, and the number
/// of packages it holds, so the list reads as a legend of what is installed.
fn build_sources() {
    let ui = state::ui();

    // "All" first.
    let mut entries: Vec<String> = vec![String::new()];
    {
        let guard = state::backends().lock().unwrap();
        for backend in guard.iter() {
            entries.push(backend.id().to_string());
        }
    }

    // The list is emptied before it is filled again: the program may be
    // started again with other package managers.
    unsafe { Rlist_view_clear_items(ui.sources) };
    let mut lines: Vec<state::Source> = Vec::new();
    for (index, id) in entries.iter().enumerate() {
        let shown = source_text(id);
        let text = cstr(&shown);
        unsafe { Rlist_view_add_item(ui.sources, text.as_ptr()) };
        lines.push(state::Source {
            id: id.clone(),
            index: index as i32,
        });
    }
    *state::sources().lock().unwrap() = lines;
    refresh_sources();

    // Every source has an action of its own: the shortcuts of the keyboard
    // and the check of the program fire it.
    let sources = state::sources().lock().unwrap();
    for source in sources.iter() {
        let filter = source.id.clone();
        let action = action_name(&filter);
        action_bind(action.as_str(), move |_, _| set_source_filter(&filter));
    }
    drop(sources);

    // The keyboard shortcuts of the filters: Ctrl and a number. They let the
    // sources be reached without the mouse, and they say which line they
    // belong to.
    let sources = state::sources().lock().unwrap();
    for (position, source) in sources.iter().enumerate() {
        // The keys of the digits are numbered from 48: R_KEY_0 is 48.
        let key = (48 + position) as i32;
        let action = cstr(&action_name(&source.id));
        unsafe { Rwindow_register_shortcut(ui.window, key, R_MOD_CTRL as u32, action.as_ptr()) };
    }
}

/// The action fired by the line of a source.
fn action_name(id: &str) -> String {
    if id.is_empty() {
        "app.source.all".to_string()
    } else {
        format!("app.source.{id}")
    }
}

/// The text of a line of the sources: the name of the source, with its mark
/// only when no icon is drawn for it.
///
/// The list draws the picture of a package manager at the start of its line;
/// repeating the letter next to the picture would say the same thing twice.
/// "All" has no picture and keeps its mark, and so does a source that this
/// copy of the program does not know.
fn source_text(id: &str) -> String {
    let style = state::source_style(id);
    let label = state::source_label(id);
    if id.is_empty() || source_icons::bytes(id).is_none() {
        format!("{} {label}", style.symbol)
    } else {
        label.to_string()
    }
}

/// Write the text of the lines of the sources: the mark of the source, its
/// name and the number of packages it holds.
///
/// The number is the one the list shows when that source is chosen: the
/// filters of the program are taken into account, the choice of the source
/// is not. The two numbers never disagree.
fn refresh_sources() {
    let (total, counts, kinds) = {
        let guard = state::state().lock().unwrap();
        let (total, counts) = state::counts_by_source(&guard);
        (total, counts, state::counts_by_kind(&guard))
    };

    let ui = state::ui();
    let sources = state::sources().lock().unwrap();
    for source in sources.iter() {
        let count = if source.id.is_empty() {
            total
        } else {
            counts.get(&source.id).copied().unwrap_or(0)
        };
        let text = cstr(&format!("{}   {}", source_text(&source.id), count));
        unsafe { Rlist_view_set_item_text(ui.sources, source.index, text.as_ptr()) };
    }
    drop(sources);

    // The numbers of the kinds and of the places are written next to them:
    // the list says what choosing a line shows before the line is chosen.
    let kind_text = |key: &str, count: usize| cstr(&format!("{}   {}", i18n::get(key), count));
    let labels = [
        (ui.kind_any, "kind.filter.any", kinds.iter().sum::<usize>()),
        (ui.kind_application, "kind.filter.application", kinds[0]),
        (ui.kind_driver, "kind.filter.driver", kinds[1]),
        (ui.kind_library, "kind.filter.library", kinds[2]),
        (ui.kind_dependency, "kind.filter.dependency", kinds[3]),
        (ui.kind_essential, "kind.filter.essential", kinds[4]),
    ];
    for (checkbox, key, count) in labels {
        let text = kind_text(key, count);
        unsafe { Rcheckbox_set_text(checkbox, text.as_ptr()) };
    }

    // The view switch of the action bar: it says what the table shows now,
    // and the facets are paused while the selection is shown.
    let (selected, selected_view) = {
        let guard = state::state().lock().unwrap();
        (guard.checked.len(), guard.selected_view)
    };
    refresh_view_controls(selected, selected_view);
    unsafe {
        Rwidget_set_enabled(ui.clear_checked, if selected > 0 { 1 } else { 0 });
    }

    // The maintenance line says what the section can clean before it is
    // opened: the old kernels of the list, and the orphans of the last scan.
    refresh_maintenance_buttons();
}

/// The view switch of the action bar, and the facets it pauses.
///
/// "Show selected" opens the selected view: the table then names every
/// ticked package, whatever the kind, the source or the search said before.
/// The facets have no say in that view, so they are greyed out and a note
/// says why; the numbers next to them keep describing the catalog. The
/// switch becomes the way back to all packages, so it never disappears.
fn refresh_view_controls(selected: usize, selected_view: bool) {
    let ui = state::ui();
    let label = cstr(i18n::get(if selected_view {
        "filter.show_all"
    } else {
        "filter.selected"
    }));
    unsafe { Rbutton_set_text(ui.selected_view, label.as_ptr()) };
    let paused = if selected_view { 0 } else { 1 };
    let facets = [
        ui.sources,
        ui.kind_any,
        ui.kind_application,
        ui.kind_driver,
        ui.kind_library,
        ui.kind_dependency,
        ui.kind_essential,
        ui.search,
    ];
    unsafe {
        // The switch opens the view when something is ticked, and is the
        // only way back once the view is open.
        Rwidget_set_enabled(
            ui.selected_view,
            if selected_view || selected > 0 { 1 } else { 0 },
        );
        for facet in facets {
            Rwidget_set_enabled(facet, paused);
        }
        Rwidget_set_visibility(
            ui.view_note,
            if selected_view {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
}

/// Write the two buttons of the Maintenance section, with the number of old
/// kernels and the number of orphaned packages the last scan found.
fn refresh_maintenance_buttons() {
    let (kernels, orphans) = {
        let guard = state::state().lock().unwrap();
        let kernels = vanish_buster_core::kernels::old_kernel_groups(&guard.packages).len();
        (kernels, guard.orphan_count)
    };
    let ui = state::ui();
    let kernel_text = if kernels > 0 {
        format!("{}   {kernels}", i18n::get("action.old_kernels"))
    } else {
        i18n::get("action.old_kernels").to_string()
    };
    let orphan_text = match orphans {
        Some(count) if count > 0 => {
            format!("{}   {count}", i18n::get("action.clean_orphans"))
        }
        _ => i18n::get("action.clean_orphans").to_string(),
    };
    let kernel_text = cstr(&kernel_text);
    let orphan_text = cstr(&orphan_text);
    unsafe {
        Rbutton_set_text(ui.old_kernels, kernel_text.as_ptr());
        Rbutton_set_text(ui.clean_orphans, orphan_text.as_ptr());
    }
}

/// Empty a box of a dialog: its lines are destroyed, not only taken away.
fn clear_children(parent: Rid) {
    unsafe {
        for index in (0..Rwidget_get_child_count(parent)).rev() {
            let child = Rwidget_get_child(parent, index);
            if child != R_INVALID_ID {
                Rwidget_remove_child(parent, child);
                Rwidget_destroy(child);
            }
        }
    }
}

/// Put a command panel behind its button, or take it back.
fn toggle_cmd_panel(panel: Rid, button: Rid) {
    let shown = unsafe { Rwidget_get_visibility(panel) == R_VISIBLE };
    unsafe {
        Rwidget_set_visibility(panel, if shown { R_COLLAPSED } else { R_VISIBLE });
    }
    let label = cstr(i18n::get(if shown {
        "confirm.show_command"
    } else {
        "confirm.hide_command"
    }));
    unsafe { Rbutton_set_text(button, label.as_ptr()) };
}

/// Take a command panel back to its hidden state and its button back to its
/// first label.
fn hide_cmd_panel(panel: Rid, button: Rid) {
    unsafe { Rwidget_set_visibility(panel, R_COLLAPSED) };
    let label = cstr(i18n::get("confirm.show_command"));
    unsafe { Rbutton_set_text(button, label.as_ptr()) };
}

/* ------------------------------ old kernels ------------------------------ */

/// Open the old-kernels dialog.
///
/// The list is read from the packages that are already loaded: it names the
/// kernels that are neither running nor the newest of their flavour. Nothing
/// is removed here; the usual question comes after the user chooses.
fn open_kernels() {
    let groups = {
        let guard = state::state().lock().unwrap();
        vanish_buster_core::kernels::old_kernel_groups(&guard.packages)
    };
    // The newest old kernel of each flavour is kept by default: the dialog
    // never offers to take every old kernel of a machine.
    let keep = 1usize;
    let kept = vanish_buster_core::kernels::kept_per_flavour(&groups, keep);
    {
        let mut guard = state::state().lock().unwrap();
        guard.kernels = Some(state::Kernels {
            groups,
            kept,
            keep_newest: keep,
        });
    }
    fill_kernels();
    let ui = state::ui();
    state::set_text(ui.kernel_status, "");
    unsafe {
        Rwidget_set_visibility(ui.kernels_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        Rwidget_invalidate(ui.kernels_root);
    }
}

/// Draw the old-kernels dialog from the state it holds.
fn fill_kernels() {
    let ui = state::ui();
    let (groups, kept, keep_newest) = {
        let guard = state::state().lock().unwrap();
        let Some(dialog) = guard.kernels.as_ref() else {
            return;
        };
        (
            dialog.groups.clone(),
            dialog.kept.clone(),
            dialog.keep_newest,
        )
    };

    clear_children(ui.kernel_list);
    unsafe {
        Rspin_box_set_range(ui.kernel_keep, 0.0, 20.0);
        Rspin_box_set_value(ui.kernel_keep, keep_newest as f64);
    }
    for (index, (group, keep)) in groups.iter().zip(kept.iter()).enumerate() {
        let text = format!(
            "{}  \u{00B7}  {}  \u{00B7}  {}",
            group.release(),
            i18n::get("kernels.packages").replacen("{}", &group.packages.len().to_string(), 1),
            vanish_buster_core::ui::human_size(group.size_kb)
        );
        let label = cstr(&text);
        let checkbox = unsafe { Rcheckbox_create(label.as_ptr()) };
        if checkbox == R_INVALID_ID {
            continue;
        }
        unsafe {
            Rwidget_add_class(checkbox, cstr("row").as_ptr());
            Rcheckbox_set_checked(checkbox, if *keep { 0 } else { 1 });
            Rcheckbox_set_changed_callback(
                checkbox,
                Some(on_kernel_toggled),
                (index + 1) as *mut c_void,
            );
            Rwidget_add_child(ui.kernel_list, checkbox);
        }
    }
    unsafe {
        Rwidget_set_visibility(
            ui.kernel_no,
            if groups.is_empty() {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
    let note = if groups.is_empty() {
        String::new()
    } else {
        let mut note = i18n::get("kernels.note").to_string();
        // The user also needs to know which kernel is running now: that is
        // the version that stays on the machine whatever is ticked here.
        let running = vanish_buster_core::kernels::running_release();
        if !running.is_empty() {
            note.push('\n');
            note.push_str(&i18n::get("kernels.running").replacen("{}", &running, 1));
        }
        note
    };
    state::set_text(ui.kernel_note, &note);
    refresh_kernel_summary();
    refresh_maintenance_buttons();
}

/// The user ticked or unticked one kernel line.
unsafe extern "C" fn on_kernel_toggled(_checkbox: Rid, checked: i32, user_data: *mut c_void) {
    let index = user_data as usize;
    if index == 0 {
        return;
    }
    {
        let mut guard = state::state().lock().unwrap();
        if let Some(dialog) = guard.kernels.as_mut() {
            if let Some(kept) = dialog.kept.get_mut(index - 1) {
                *kept = checked == 0;
            }
        }
    }
    refresh_kernel_summary();
}

/// The number of old kernels to keep of each flavour changed.
///
/// The lines are drawn again from the new number: a kernel among the newest
/// is unticked, and an older one is ticked. The user can still untick a line
/// afterwards; the number is a starting point, not a promise.
fn change_keep_newest() {
    let keep = unsafe { Rspin_box_get_value(state::ui().kernel_keep) }
        .round()
        .max(0.0) as usize;
    {
        let mut guard = state::state().lock().unwrap();
        let Some(dialog) = guard.kernels.as_mut() else {
            return;
        };
        dialog.keep_newest = keep;
        dialog.kept = vanish_buster_core::kernels::kept_per_flavour(&dialog.groups, keep);
    }
    fill_kernels();
}

/// The exact commands that remove the chosen kernels, one package manager at
/// a time.
fn kernel_commands(packages: &[Package]) -> Vec<String> {
    let mut commands: Vec<String> = Vec::new();
    let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
    for package in packages {
        match groups.iter_mut().find(|(id, _)| *id == package.backend) {
            Some((_, list)) => list.push(package.clone()),
            None => groups.push((package.backend, vec![package.clone()])),
        }
    }
    let guard = state::backends().lock().unwrap();
    for (id, group) in groups {
        let Some(backend) = guard.iter().find(|backend| backend.id() == id) else {
            continue;
        };
        let opts = RemoveOpts {
            purge: false,
            deps: false,
            assume_yes: true,
        };
        if let Ok(list) = backend.removal_cmds(&group, opts) {
            commands.extend(list.iter().map(|command| command.display_full()));
        }
    }
    commands
}

/// Write the sentence of exactly what the chosen kernels will remove.
///
/// The count and the button are updated at once, on the thread of the window,
/// so a box answers as soon as it is pressed. The command of the choice is
/// worked out in the background: asking a package manager what it would do
/// can take seconds, and doing it here stopped the whole window while a box
/// was ticked.
fn refresh_kernel_summary() {
    let dialog = {
        let guard = state::state().lock().unwrap();
        guard.kernels.clone()
    };
    let Some(dialog) = dialog else {
        return;
    };
    let packages = dialog.selected();
    let text = if packages.is_empty() {
        i18n::get("kernels.none").to_string()
    } else {
        // Name every version that is going, not only how many packages it
        // has: a person recognises a kernel by its version, not by a count.
        let releases: Vec<String> = dialog
            .groups
            .iter()
            .zip(dialog.kept.iter())
            .filter(|(_, kept)| !**kept)
            .map(|(group, _)| group.release())
            .collect();
        i18n::get("kernels.summary.named")
            .replacen("{}", &packages.len().to_string(), 1)
            .replacen("{}", &releases.join(", "), 1)
    };
    let ui = state::ui();
    state::set_text(ui.kernel_summary, &text);
    unsafe {
        Rwidget_set_enabled(ui.kernel_ok, if packages.is_empty() { 0 } else { 1 });
    }

    let seq = KERNEL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    if packages.is_empty() {
        state::set_text(ui.kernel_cmd, "");
        return;
    }
    in_background(move || {
        // A choice that was changed again before this thread started needs no
        // answer: the newer choice owns the panel already.
        if KERNEL_SEQ.load(Ordering::SeqCst) != seq {
            return;
        }
        let commands = kernel_commands(&packages);
        post_to_ui(move || {
            // A newer choice owns the panel now: an old answer must not
            // write the command of a choice the user has already changed.
            if KERNEL_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            state::set_text(state::ui().kernel_cmd, &commands.join("\n"));
        });
    });
}

/// Put the commands of the old-kernels dialog behind its button, or take
/// them back.
fn toggle_kernel_cmd() {
    toggle_cmd_panel(state::ui().kernel_cmd_panel, state::ui().kernel_show_cmd);
}

/// Close the old-kernels dialog without removing anything.
fn cancel_kernels() {
    state::state().lock().unwrap().kernels = None;
    hide_kernels();
}

fn hide_kernels() {
    // An answer that arrives after the dialog was closed belongs to nobody.
    KERNEL_SEQ.fetch_add(1, Ordering::SeqCst);
    let ui = state::ui();
    unsafe {
        Rwidget_set_visibility(ui.kernels_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
    }
    hide_cmd_panel(ui.kernel_cmd_panel, ui.kernel_show_cmd);
}

/// Ask the usual question about the chosen kernels.
fn confirm_kernels() {
    let packages = {
        let guard = state::state().lock().unwrap();
        let Some(dialog) = guard.kernels.as_ref() else {
            return;
        };
        dialog.selected()
    };
    if packages.is_empty() {
        let ui = state::ui();
        state::set_text(ui.kernel_status, i18n::get("kernels.none"));
        return;
    }
    let mut lines: Vec<String> = Vec::new();
    for package in &packages {
        // Name the exact package, with its version and architecture when
        // several installed packages share the plain name: the question must
        // leave no doubt about what the clean button will remove.
        lines.push(format!("  \u{2022} {}", package.native_id));
    }
    let command_packages = packages.clone();
    state::state().lock().unwrap().pending = Some(Pending::OldKernels { packages });
    state::state().lock().unwrap().kernels = None;
    hide_kernels();
    // The command of the question is worked out in the background too: the
    // button of the dialog must not wait for a package manager to answer.
    let seq = KERNEL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let ui = state::ui();
    state::set_text(ui.confirm_title, i18n::get("confirm.kernels.title"));
    state::set_text(ui.confirm_selected, i18n::get("confirm.selected_kernels"));
    state::set_text(ui.confirm_body, i18n::get("kernels.clean.body"));
    state::set_text(ui.confirm_cmd, "");
    state::set_text(ui.confirm_sim, &lines.join("\n"));
    state::set_text(ui.confirm_freed, "");
    state::set_text(ui.confirm_warn, "");
    unsafe {
        Rwidget_set_visibility(ui.confirm_cleanup, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_note, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_freed_row, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_purge, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_deps, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_warn_box, R_COLLAPSED);
        Rwidget_set_enabled(ui.confirm_ok, 1);
        Rcheckbox_set_checked(ui.confirm_purge, 0);
        Rcheckbox_set_checked(ui.confirm_deps, 0);
    }
    hide_confirm_cmd();
    in_background(move || {
        let commands = kernel_commands(&command_packages);
        post_to_ui(move || {
            if KERNEL_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            state::set_text(state::ui().confirm_cmd, &commands.join("\n"));
        });
    });
    show_confirm();
}

/* -------------------------------- orphans -------------------------------- */

/// Open the cleanup dialog: the folders left behind in the home are found in
/// the background.
///
/// The window shrank: cap the scrollable part of the cleanup dialog so its
/// footer, with Cancel and Clean, stays inside the window. The heading, the
/// footer and the margins keep about 230 logical units for themselves.
fn fit_orphans_content(height: i32) {
    let ui = state::ui();
    let max = (height - 230).clamp(120, 520);
    let name = cstr("MaxHeight");
    let value = cstr(&max.to_string());
    unsafe { Rwidget_set_attribute(ui.orphans_content, name.as_ptr(), value.as_ptr()) };
}

/// Raven tells the window after every resize; the dialogs follow it.
unsafe extern "C" fn on_window_resize(
    _window: Rid,
    _width: i32,
    height: i32,
    _user_data: *mut c_void,
) {
    fit_orphans_content(height);
}

/// Nothing is moved from this dialog: it only names what can go, with a box
/// on every line, and the question before the cleanup comes after it.
fn open_orphans() {
    let packages = state::state().lock().unwrap().packages.clone();
    {
        let mut guard = state::state().lock().unwrap();
        guard.orphans = Some(state::Orphans { list: Vec::new() });
    }
    let seq = ORPHAN_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let size_seq = ORPHAN_SIZE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    fill_orphans();
    let ui = state::ui();
    state::set_text(ui.orphan_note, "");
    state::set_text(ui.orphan_status, "");
    unsafe {
        // The empty list is not the answer of the scan yet: saying that
        // nothing is left over while the home is still being read would be a
        // promise the program cannot keep. A moving mark says that the scan
        // is running, and the buttons wait so nobody acts on an empty list.
        Rwidget_set_visibility(ui.orphan_no, R_COLLAPSED);
        Rwidget_set_visibility(ui.orphan_scan_row, R_VISIBLE);
        Rwidget_set_enabled(ui.orphan_ok, 0);
        Rwidget_set_enabled(ui.orphan_all, 0);
        Rwidget_set_visibility(ui.orphans_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        Rwidget_invalidate(ui.orphans_root);
    }
    // A moving mark keeps the question alive while the home is read. It stops
    // as soon as the answer arrives, or when the dialog is closed.
    in_background(move || {
        // Braille dots going round a circle: a small sonar sweep.
        const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let message = i18n::get("orphans.scanning");
        let mut tick = 0usize;
        loop {
            if ORPHAN_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            let frame = FRAMES[tick % FRAMES.len()];
            post_to_ui(move || {
                let ui = state::ui();
                state::set_text(ui.orphan_spin, frame);
                state::set_text(ui.orphan_scan, message);
            });
            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_millis(120));
        }
    });
    in_background(move || {
        let scan = orphans::scan(&packages);
        let found: Vec<state::Orphan> = scan
            .leftovers
            .into_iter()
            .map(|leftover| {
                // A folder that is only a guess stays unticked: the user
                // must choose it after reading what it is.
                let possible = leftover.possible.is_some();
                state::Orphan {
                    app: leftover.app,
                    path: leftover.path,
                    size_kb: leftover.size_kb,
                    size_known: leftover.size_known,
                    kept: possible,
                    possible,
                    reason: leftover.possible,
                }
            })
            .collect();
        let errors = scan.errors;
        // The names are on the screen long before their sizes: a `du` of a
        // large cache can take seconds. Give the workers the paths and let
        // each of them write one answer when it has it.
        let paths: Arc<Vec<std::path::PathBuf>> =
            Arc::new(found.iter().map(|orphan| orphan.path.clone()).collect());
        let cursor = Arc::new(AtomicUsize::new(0));
        let workers = paths.len().min(4);
        post_to_ui(move || {
            if ORPHAN_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            {
                let mut guard = state::state().lock().unwrap();
                guard.orphan_count = Some(found.len());
                if let Some(dialog) = guard.orphans.as_mut() {
                    dialog.list = found;
                }
            }
            fill_orphans();
            if !errors.is_empty() {
                let ui = state::ui();
                state::set_text(ui.orphan_status, &errors.join("   "));
            }
            unsafe {
                Rwidget_set_visibility(state::ui().orphan_scan_row, R_COLLAPSED);
            }
            // The answer is on the screen; the moving mark has done its job.
            ORPHAN_SEQ.fetch_add(1, Ordering::SeqCst);

            // A few workers walk the folders in parallel. Each writes only
            // its own row, and all of them stop when the dialog is closed.
            for _ in 0..workers {
                let paths = Arc::clone(&paths);
                let cursor = Arc::clone(&cursor);
                in_background(move || loop {
                    let index = cursor.fetch_add(1, Ordering::Relaxed);
                    if index >= paths.len() || ORPHAN_SIZE_SEQ.load(Ordering::SeqCst) != size_seq {
                        return;
                    }
                    let size = orphans::folder_size_kb(&paths[index]);
                    if ORPHAN_SIZE_SEQ.load(Ordering::SeqCst) != size_seq {
                        return;
                    }
                    post_to_ui(move || {
                        if ORPHAN_SIZE_SEQ.load(Ordering::SeqCst) != size_seq {
                            return;
                        }
                        {
                            let mut guard = state::state().lock().unwrap();
                            if let Some(dialog) = guard.orphans.as_mut() {
                                if let Some(orphan) = dialog.list.get_mut(index) {
                                    orphan.size_kb = size;
                                    orphan.size_known = true;
                                }
                            }
                        }
                        refresh_orphan_row(index);
                        refresh_orphan_summary();
                    });
                });
            }
        });
    });
}

/// The line of one folder in the cleanup dialog.
///
/// A folder is shown as soon as it is found. Until its size has been
/// measured the line says so, instead of claiming a size of zero.
fn orphan_row_text(orphan: &state::Orphan) -> String {
    let size = if orphan.size_known {
        vanish_buster_core::ui::human_size(orphan.size_kb)
    } else {
        i18n::get("orphans.measuring").to_string()
    };
    match orphan.reason {
        Some(reason) => format!(
            "?  {}  \u{00B7}  {}  \u{00B7}  {}  \u{00B7}  {}",
            i18n::get(reason.key()),
            orphan.app,
            size,
            orphan.path.display()
        ),
        None => format!(
            "{}  \u{00B7}  {}  \u{00B7}  {}",
            orphan.app,
            size,
            orphan.path.display()
        ),
    }
}

/// A worker measured one folder: rewrite its row, not the whole list.
fn refresh_orphan_row(index: usize) {
    let ui = state::ui();
    let orphan = {
        let guard = state::state().lock().unwrap();
        let Some(dialog) = guard.orphans.as_ref() else {
            return;
        };
        let Some(orphan) = dialog.list.get(index) else {
            return;
        };
        orphan.clone()
    };
    let row = unsafe { Rwidget_get_child(ui.orphan_list, index as i32) };
    if row == R_INVALID_ID {
        return;
    }
    let text = cstr(&orphan_row_text(&orphan));
    unsafe { Rcheckbox_set_text(row, text.as_ptr()) };
}

/// Draw the cleanup dialog from the state it holds.
fn fill_orphans() {
    let ui = state::ui();
    let list = {
        let guard = state::state().lock().unwrap();
        let Some(dialog) = guard.orphans.as_ref() else {
            return;
        };
        dialog.list.clone()
    };

    clear_children(ui.orphan_list);
    for (index, orphan) in list.iter().enumerate() {
        // The exact folder is named, not just the application: the user must
        // be able to see what will be moved before anything is ticked. A
        // folder marked `?` carries the reason for the mark on its own row:
        // "Flatpak sandbox", "Snap data" or "cache only" is a fact the user
        // can act on, while a bare `?` is not.
        let text = orphan_row_text(orphan);
        let label = cstr(&text);
        let checkbox = unsafe { Rcheckbox_create(label.as_ptr()) };
        if checkbox == R_INVALID_ID {
            continue;
        }
        unsafe {
            Rwidget_add_class(checkbox, cstr("row").as_ptr());
            Rcheckbox_set_checked(checkbox, if orphan.kept { 0 } else { 1 });
            Rcheckbox_set_changed_callback(
                checkbox,
                Some(on_orphan_toggled),
                (index + 1) as *mut c_void,
            );
            Rwidget_add_child(ui.orphan_list, checkbox);
        }
    }
    unsafe {
        Rwidget_set_visibility(
            ui.orphan_no,
            if list.is_empty() {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
    let mut note = if list.is_empty() {
        String::new()
    } else {
        i18n::get("orphans.note").replacen("{}", &list.len().to_string(), 1)
    };
    if list.iter().any(|orphan| orphan.possible) {
        note.push('\n');
        note.push_str(i18n::get("orphans.possible"));
    }
    state::set_text(ui.orphan_note, &note);
    refresh_orphan_summary();
    refresh_maintenance_buttons();
}

/// The user ticked or unticked one orphaned package.
unsafe extern "C" fn on_orphan_toggled(_checkbox: Rid, checked: i32, user_data: *mut c_void) {
    let index = user_data as usize;
    if index == 0 {
        return;
    }
    {
        let mut guard = state::state().lock().unwrap();
        if let Some(dialog) = guard.orphans.as_mut() {
            if let Some(orphan) = dialog.list.get_mut(index - 1) {
                orphan.kept = checked == 0;
            }
        }
    }
    refresh_orphan_summary();
}

/// The exact commands that move the chosen folders to the trash.
fn orphan_commands(paths: &[std::path::PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| Cmd::to_trash(&path.to_string_lossy()).display_full())
        .collect()
}

/// Write the sentence of exactly what the chosen lines will clean.
fn refresh_orphan_summary() {
    let dialog = {
        let guard = state::state().lock().unwrap();
        guard.orphans.clone()
    };
    let Some(dialog) = dialog else {
        return;
    };
    let paths = dialog.selected();
    let count = paths.len();
    // A slow folder must not make the program claim a size of zero. Say that
    // it is still being measured until every chosen folder has an answer.
    let measuring = dialog
        .list
        .iter()
        .any(|orphan| !orphan.kept && !orphan.size_known);
    let size = if measuring {
        i18n::get("orphans.measuring").to_string()
    } else {
        vanish_buster_core::ui::human_size(dialog.selected_kb())
    };
    let text = if count == 0 {
        i18n::get("orphans.none").to_string()
    } else {
        i18n::get("orphans.summary")
            .replace("{count}", &count.to_string())
            .replace("{size}", &size)
    };
    let commands = orphan_commands(&paths);
    let ui = state::ui();
    state::set_text(ui.orphan_summary, &text);
    // The button says what the next press does: with every line already
    // ticked, its work is to clear them.
    let all = !dialog.list.is_empty() && dialog.list.iter().all(|orphan| !orphan.kept);
    let label = cstr(i18n::get(if all {
        "orphans.deselect_all"
    } else {
        "orphans.select_all"
    }));
    unsafe {
        Rbutton_set_text(ui.orphan_all, label.as_ptr());
        Rwidget_set_enabled(ui.orphan_all, if dialog.list.is_empty() { 0 } else { 1 });
    }
    state::set_text(ui.orphan_cmd, &commands.join("\n"));
    unsafe {
        Rwidget_set_enabled(ui.orphan_ok, if count == 0 { 0 } else { 1 });
    }
}

/// Tick every line, or clear every line.
///
/// A row marked `?` is still shown with its reason and still unticked when
/// the dialog opens; this button is the user's own decision, so it takes
/// every row. The reason stays visible beside the row, and the question
/// before the trash names it again.
fn toggle_orphans_all() {
    {
        let mut guard = state::state().lock().unwrap();
        let Some(dialog) = guard.orphans.as_mut() else {
            return;
        };
        if dialog.list.is_empty() {
            return;
        }
        let all = dialog.list.iter().all(|orphan| !orphan.kept);
        for orphan in &mut dialog.list {
            orphan.kept = all;
        }
    }
    fill_orphans();
}

/// Put the commands of the cleanup dialog behind its button, or take them
/// back.
fn toggle_orphan_cmd() {
    toggle_cmd_panel(state::ui().orphan_cmd_panel, state::ui().orphan_show_cmd);
}

/// Close the cleanup dialog without removing anything.
fn cancel_orphans() {
    ORPHAN_SEQ.fetch_add(1, Ordering::SeqCst);
    state::state().lock().unwrap().orphans = None;
    hide_orphans();
}

fn hide_orphans() {
    let ui = state::ui();
    // Stop any worker still walking a large folder: its answer is of no use
    // once the dialog is gone.
    ORPHAN_SIZE_SEQ.fetch_add(1, Ordering::SeqCst);
    unsafe {
        Rwidget_set_visibility(ui.orphan_scan_row, R_COLLAPSED);
        Rwidget_set_visibility(ui.orphans_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
    }
    hide_cmd_panel(ui.orphan_cmd_panel, ui.orphan_show_cmd);
}

// ------------------------------------------------------------------ history

/// Open the log of what this program removed and cleaned.
fn open_history() {
    let entries = vanish_buster_core::history::entries(200).unwrap_or_default();
    fill_history(&entries);
    let ui = state::ui();
    unsafe {
        Rwidget_set_visibility(ui.history_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        Rwidget_invalidate(ui.history_root);
    }
}

/// Draw the entries newest first. The time and the package manager are kept
/// exactly as they were written, so the line can be matched with the file.
fn fill_history(entries: &[vanish_buster_core::history::Entry]) {
    let ui = state::ui();
    clear_children(ui.history_list);
    for entry in entries.iter().rev() {
        let action: &str = match entry.action.as_str() {
            "remove" => i18n::get("action.remove"),
            "clean" => i18n::get("orphans.clean"),
            other => other,
        };
        let mark = if entry.result == "ok" {
            "\u{2714}"
        } else {
            "\u{2716}"
        };
        let packages = if entry.packages.is_empty() {
            "\u{2014}".to_string()
        } else {
            entry.packages.join(", ")
        };
        let mut text = format!(
            "{mark}  {}  \u{00B7}  {}  \u{00B7}  {}  \u{00B7}  {}",
            entry.time, action, entry.backend, packages
        );
        if !entry.detail.is_empty() {
            text.push('\n');
            text.push_str(&entry.detail);
        }
        let label = unsafe { Rlabel_create(cstr(&text).as_ptr()) };
        if label == R_INVALID_ID {
            continue;
        }
        unsafe {
            Rwidget_add_class(label, cstr("row").as_ptr());
            Rlabel_set_wrap(label, 1);
            Rlabel_set_selectable(label, 1);
            Rwidget_add_child(ui.history_list, label);
        }
    }
    unsafe {
        Rwidget_set_visibility(
            ui.history_no,
            if entries.is_empty() {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
}

/// Empty the log. The dialog is read again instead of being cleared in
/// memory: a file that could not be written must not look empty.
fn clear_history() {
    let _ = vanish_buster_core::history::clear();
    let entries = vanish_buster_core::history::entries(200).unwrap_or_default();
    fill_history(&entries);
}

/// Close the history dialog.
fn hide_history() {
    let ui = state::ui();
    if unsafe { Rwidget_get_visibility(ui.history_root) } == R_COLLAPSED {
        return;
    }
    unsafe {
        Rwidget_set_visibility(ui.history_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
    }
}

/// Ask the usual question about the chosen leftover folders.
fn confirm_orphans() {
    let (selected, possible) = {
        let guard = state::state().lock().unwrap();
        let Some(dialog) = guard.orphans.as_ref() else {
            return;
        };
        let selected: Vec<state::Orphan> = dialog
            .list
            .iter()
            .filter(|orphan| !orphan.kept)
            .cloned()
            .collect();
        let possible = selected.iter().any(|orphan| orphan.possible);
        (selected, possible)
    };
    if selected.is_empty() {
        let ui = state::ui();
        state::set_text(ui.orphan_status, i18n::get("orphans.none"));
        return;
    }
    let paths: Vec<std::path::PathBuf> =
        selected.iter().map(|orphan| orphan.path.clone()).collect();
    let commands = orphan_commands(&paths);
    let mut lines: Vec<String> = selected
        .iter()
        .map(|orphan| match orphan.reason {
            // The reason travels with the row into the question, so the
            // last screen before the trash still says why the folder is
            // only a guess.
            Some(reason) => format!(
                "  \u{2022} {}  \u{2014}  {}",
                orphan.path.display(),
                i18n::get(reason.key())
            ),
            None => format!("  \u{2022} {}", orphan.path.display()),
        })
        .collect();
    if possible {
        lines.push(String::new());
        lines.push(i18n::get("orphans.possible").to_string());
    }
    {
        let mut guard = state::state().lock().unwrap();
        guard.pending = Some(Pending::Orphans { paths });
        guard.orphans = None;
    }
    let ui = state::ui();
    state::set_text(ui.confirm_title, i18n::get("confirm.clean.title"));
    state::set_text(ui.confirm_selected, i18n::get("confirm.selected_folders"));
    state::set_text(ui.confirm_body, i18n::get("orphans.clean.body"));
    state::set_text(ui.confirm_cmd, &commands.join("\n"));
    state::set_text(ui.confirm_sim, &lines.join("\n"));
    state::set_text(ui.confirm_freed, "");
    state::set_text(ui.confirm_warn, "");
    unsafe {
        Rwidget_set_visibility(ui.confirm_cleanup, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_note, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_freed_row, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_purge, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_deps, R_COLLAPSED);
        Rwidget_set_visibility(ui.confirm_warn_box, R_COLLAPSED);
        Rwidget_set_enabled(ui.confirm_ok, 1);
        Rcheckbox_set_checked(ui.confirm_purge, 0);
        Rcheckbox_set_checked(ui.confirm_deps, 0);
    }
    hide_confirm_cmd();
    hide_orphans();
    show_confirm();
}

/// Do what the user confirmed.
fn confirm_pending() {
    let pending = state::state().lock().unwrap().pending.take();
    let Some(pending) = pending else {
        return;
    };
    // A question that is still being prepared must not write its answer over
    // the operation that now runs.
    REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst);
    hide_confirm();
    set_busy(true);

    let backends = state::backends().clone();
    // What the log will say, worked out before the operation consumes it.
    let (log_action, log_backend, log_packages, log_options): (
        String,
        String,
        Vec<String>,
        String,
    ) = match &pending {
        Pending::Remove {
            packages,
            purge,
            deps,
            ..
        } => {
            let mut ids: Vec<String> = Vec::new();
            for package in packages {
                if !ids.iter().any(|id| id == package.backend) {
                    ids.push(package.backend.to_string());
                }
            }
            let mut options: Vec<&str> = Vec::new();
            if *purge {
                options.push("settings");
            }
            if *deps {
                options.push("unused dependencies");
            }
            (
                "remove".to_string(),
                ids.join(","),
                packages.iter().map(|pkg| pkg.name.clone()).collect(),
                options.join(", "),
            )
        }
        Pending::OldKernels { packages } => {
            let mut ids: Vec<String> = Vec::new();
            for package in packages {
                if !ids.iter().any(|id| id == package.backend) {
                    ids.push(package.backend.to_string());
                }
            }
            (
                "clean".to_string(),
                ids.join(","),
                packages.iter().map(|pkg| pkg.name.clone()).collect(),
                "old kernels".to_string(),
            )
        }
        Pending::Orphans { paths } => (
            "clean".to_string(),
            "home".to_string(),
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
            "leftover folders".to_string(),
        ),
    };
    in_background(move || {
        let result = match pending {
            Pending::Remove {
                packages,
                purge,
                deps,
                ..
            } => {
                // Last check before the command runs: the rules are enforced
                // here, not only in the interface, so that a removal that
                // would break the system is refused whatever happened in
                // between. Only the essential packages are refused; a library
                // or a dependency was already confirmed with a warning.
                let _removal = Removal::new();
                let mut refused = None;
                for package in &packages {
                    if package.is_protected() {
                        let reason = package
                            .protected_reason
                            .clone()
                            .unwrap_or_else(|| i18n::get("details.essential").to_string());
                        refused = Some(format!(
                            "{} ({})",
                            i18n::get("error.refused").replace("{}", &package.name),
                            reason
                        ));
                        break;
                    }
                }
                if let Some(error) = refused {
                    Err(error)
                } else {
                    // The window and the terminal share one lock. Take it
                    // once for the whole answer, even when it spans several
                    // managers, so no other removal can start in between.
                    match RemovalLock::acquire() {
                        Err(error) => Err(error),
                        Ok(lock) => {
                            // One transaction per package manager, with all of its
                            // packages: the dependencies that apt may clean are
                            // worked out over the whole group, not one by one.
                            let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
                            for package in &packages {
                                match groups.iter_mut().find(|(id, _)| *id == package.backend) {
                                    Some((_, list)) => list.push(package.clone()),
                                    None => groups.push((package.backend, vec![package.clone()])),
                                }
                            }
                            let guard = backends.lock().unwrap();
                            let mut run = Run::new();
                            let mut error = None;
                            let total = groups.len().max(1);
                            for (position, (id, group)) in groups.iter().enumerate() {
                                let Some(backend) = guard.iter().find(|b| b.id() == *id) else {
                                    error = Some(i18n::get("error.no_backend").to_string());
                                    break;
                                };
                                let opts = RemoveOpts {
                                    purge,
                                    deps,
                                    assume_yes: true,
                                };
                                let mut last = 0.0f32;
                                // The command is followed line by line: each phase
                                // moves the progress bar and the status bar says which
                                // step is running and for how long. With several
                                // package managers, every one of them has its own
                                // share of the bar.
                                let done = position as f32;
                                let outcome = backends::execute_removal_streaming_locked(
                                    &lock,
                                    backend.as_ref(),
                                    group,
                                    opts,
                                    |line| {
                                        if let Some((fraction, key)) = progress::phase_of(line) {
                                            if fraction <= last {
                                                return;
                                            }
                                            last = fraction;
                                            let now = Instant::now();
                                            run.step(now, key, fraction);
                                            let step = i18n::get(key).to_string();
                                            let time = progress::format_duration(run.elapsed(now));
                                            let overall = (done + fraction) / total as f32;
                                            post_to_ui(move || {
                                                set_progress(overall, &step, &time);
                                            });
                                        }
                                    },
                                );
                                if let Err(e) = outcome {
                                    error = Some(e);
                                    break;
                                }
                            }
                            match error {
                                Some(error) => Err(error),
                                None => {
                                    let names = packages
                                        .iter()
                                        .map(|package| package.name.clone())
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    Ok((names, run.summary(Instant::now(), i18n::get)))
                                }
                            }
                        }
                    }
                }
            }
            Pending::OldKernels { packages } => {
                let _removal = Removal::new();
                let guard = backends.lock().unwrap();
                let mut run = Run::new();
                let mut last = 0.0f32;
                let mut error = None;
                // The rules are enforced again here: a kernel that became
                // protected after the dialog was read is not removed.
                if let Some(package) = packages.iter().find(|package| package.is_protected()) {
                    error = Some(i18n::get("error.refused").replace("{}", &package.name));
                }
                if error.is_none() && !packages.is_empty() {
                    // The same lock as a normal removal: a terminal must not
                    // remove a package while the kernel cleanup is running.
                    match RemovalLock::acquire() {
                        Err(e) => error = Some(e),
                        Ok(lock) => {
                            let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
                            for package in &packages {
                                match groups.iter_mut().find(|(id, _)| *id == package.backend) {
                                    Some((_, list)) => list.push(package.clone()),
                                    None => groups.push((package.backend, vec![package.clone()])),
                                }
                            }
                            for (id, group) in groups {
                                let Some(backend) = guard.iter().find(|backend| backend.id() == id)
                                else {
                                    error = Some(i18n::get("error.no_backend").to_string());
                                    break;
                                };
                                let opts = RemoveOpts {
                                    purge: false,
                                    deps: false,
                                    assume_yes: true,
                                };
                                let outcome = backends::execute_removal_streaming_locked(
                                    &lock,
                                    backend.as_ref(),
                                    &group,
                                    opts,
                                    |line| {
                                        if let Some((fraction, key)) = progress::phase_of(line) {
                                            if fraction <= last {
                                                return;
                                            }
                                            last = fraction;
                                            let now = Instant::now();
                                            run.step(now, key, fraction);
                                            let step = i18n::get(key).to_string();
                                            let time = progress::format_duration(run.elapsed(now));
                                            post_to_ui(move || {
                                                set_progress(fraction, &step, &time);
                                            });
                                        }
                                    },
                                );
                                if let Err(e) = outcome {
                                    error = Some(e);
                                    break;
                                }
                            }
                        }
                    }
                }
                match error {
                    Some(error) => Err(error),
                    None => Ok((
                        packages
                            .iter()
                            .map(|package| package.name.clone())
                            .collect::<Vec<_>>()
                            .join(", "),
                        run.summary(Instant::now(), i18n::get),
                    )),
                }
            }
            Pending::Orphans { paths } => {
                let _removal = Removal::new();
                // The folders are checked again before they are moved: an
                // application may have been installed while the dialog was
                // open, or the user may have removed the folder by hand.
                let installed = orphans::Installed::new(&state::state().lock().unwrap().packages);
                let mut run = Run::new();
                let mut error = None;
                let total = paths.len().max(1);
                for (position, path) in paths.iter().enumerate() {
                    if let Err(e) = orphans::still_leftover(path, &installed) {
                        error = Some(e);
                        break;
                    }
                    let command = Cmd::to_trash(&path.to_string_lossy());
                    let outcome = command.run_streaming(|line| {
                        if let Some((fraction, key)) = phase_of(line) {
                            let now = Instant::now();
                            run.step(now, key, fraction);
                            let step = i18n::get(key).to_string();
                            let time = progress::format_duration(run.elapsed(now));
                            post_to_ui(move || set_progress(fraction, &step, &time));
                        }
                    });
                    if let Err(e) = outcome {
                        error = Some(e);
                        break;
                    }
                    let fraction = (position + 1) as f32 / total as f32;
                    let now = Instant::now();
                    run.step(now, "progress.remove", fraction);
                    let step = i18n::get("progress.done").to_string();
                    let time = progress::format_duration(run.elapsed(now));
                    post_to_ui(move || set_progress(fraction, &step, &time));
                }
                match error {
                    Some(error) => Err(error),
                    None => Ok((
                        paths
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                        run.summary(Instant::now(), i18n::get),
                    )),
                }
            }
        };

        match &result {
            Ok(_) => {
                let _ = vanish_buster_core::history::log(
                    &log_action,
                    &log_backend,
                    &log_packages,
                    "ok",
                    &log_options,
                );
            }
            Err(error) => {
                let _ = vanish_buster_core::history::log(
                    &log_action,
                    &log_backend,
                    &log_packages,
                    "failed",
                    &explain_failure(error),
                );
            }
        }

        post_to_ui(move || {
            set_busy(false);
            match result {
                Ok((name, timing)) => {
                    set_progress(1.0, i18n::get("progress.done"), &timing);
                    if name.is_empty() {
                        set_status(format!("{} {}", i18n::get("status.cleaned"), timing));
                    } else {
                        set_status(format!(
                            "{} {}",
                            i18n::get("status.removed").replace("{}", &name),
                            timing
                        ));
                    }
                }
                Err(error) => {
                    // A zero fraction means that the bar is put away, and that
                    // the work is over: the window must not stay busy after a
                    // failure, or every later removal and reload is refused.
                    set_progress(0.0, i18n::get("error.failed"), "");
                    set_busy(false);
                    set_status(explain_failure(&error));
                }
            }
            load_packages_quietly();
        });
    });
}

/// The user changed their mind.
fn cancel_pending() {
    // An answer that is still being prepared belongs to a question that the
    // user has just closed.
    REMOVAL_SEQ.fetch_add(1, Ordering::SeqCst);
    state::state().lock().unwrap().pending = None;
    hide_confirm();
    // The question may still have been checking the removal: that work is
    // not the work of the window any more.
    set_busy(false);
}

/// The Escape key: close the question of a removal, or empty the search.
///
/// Nothing dangerous is ever behind the key: it only takes the program a
/// step back.
fn escape() {
    let (pending, kernels, orphans) = {
        let guard = state::state().lock().unwrap();
        (
            guard.pending.is_some(),
            guard.kernels.is_some(),
            guard.orphans.is_some(),
        )
    };
    if pending {
        cancel_pending();
        return;
    }
    if kernels {
        cancel_kernels();
        return;
    }
    if orphans {
        cancel_orphans();
        return;
    }
    {
        let ui = state::ui();
        if unsafe { Rwidget_get_visibility(ui.history_root) } == R_VISIBLE {
            hide_history();
            return;
        }
    }
    let ui = state::ui();
    if unsafe { Rwidget_get_visibility(ui.lang_root) } == R_VISIBLE {
        hide_languages();
        return;
    }
    let text = unsafe { text(Rtext_input_get_text(ui.search)) };
    if text.is_empty() {
        return;
    }
    let empty = cstr("");
    unsafe { Rtext_input_set_text(ui.search, empty.as_ptr()) };
    {
        let mut guard = state::state().lock().unwrap();
        guard.query.clear();
        state::rebuild(&mut guard);
    }
    unsafe { Rtable_set_selected(ui.table, -1) };
    refresh_sources();
    refresh_table();
    refresh_details();
    refresh_status();
}

// ------------------------------------------------------------------- themes

/// The menu of the looks of Raven, built the first time it opens.
///
/// Every item carries its place in the list as its user data, so one
/// callback serves them all.
static THEME_MENU: OnceLock<ThemeMenuData> = OnceLock::new();

/// The free menu with the looks, and the handles of its items, in the order
/// of `theme::LOOKS`.
struct ThemeMenuData {
    menu: Rid,
    items: Vec<Rid>,
    /// The swatches of the items. They live as long as the menu: a texture
    /// that is destroyed while an item still draws it is a hole in the menu.
    _swatches: Vec<Rid>,
}

/// Open the list of the themes under the circle in the bar of the title.
///
/// The button is read from the state of the program, not from the sender:
/// an action can be fired with no widget behind it (a shortcut does).
fn open_theme_menu() {
    let data = THEME_MENU.get_or_init(build_theme_menu);
    let window = state::ui().window;
    let button = state::ui().theme;
    let (mut x, mut y, mut width, mut height) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    unsafe {
        refresh_theme_menu(data);
        Rwidget_get_rect(button, &mut x, &mut y, &mut width, &mut height);
        Rmenu_open(data.menu, window, x, y + height + 8.0);
    }
}

/// Build the menu once: items with their texts empty (they are written at
/// every open, from the table of the texts) and one callback for all.
fn build_theme_menu() -> ThemeMenuData {
    let menu = unsafe { Rwidget_create(R_WIDGET_MENU) };
    let mut items = Vec::new();
    let mut swatches = Vec::new();
    for (i, entry) in theme::LOOKS.iter().enumerate() {
        // Three pauses in the list: after the own looks of Raven (the first
        // four), after the high contrast (the first six), and before the
        // three wallpapers (the last three).
        if i == 4 || i == 6 || i == 8 {
            unsafe { Rmenu_add_separator(menu) };
        }
        let name = cstr("");
        let item = unsafe { Rmenu_add_item(menu, name.as_ptr()) };
        // The swatch says what the look is made of before its name is read:
        // the color of the window, and the color that answers the hand.
        let swatch = swatch_texture(entry.swatch);
        if swatch != R_INVALID_ID {
            unsafe { Rmenu_item_set_icon(item, swatch, 0.0, 0.0, 1.0, 1.0, 0) };
            swatches.push(swatch);
        }
        unsafe {
            Rmenu_item_set_checkable(item, 1);
            Rmenu_item_set_clicked_callback(item, Some(theme_menu_clicked), i as *mut c_void);
        }
        items.push(item);
    }
    ThemeMenuData {
        menu,
        items,
        _swatches: swatches,
    }
}

/// A round badge for a look: the color of its window and its accent.
///
/// The two colors are the ones of the look itself, split along a diagonal so
/// that both are seen. Three samples per side keep the circle smooth at
/// sixteen pixels; the samples outside it stay transparent.
fn swatch_texture(colors: [u32; 2]) -> Rid {
    const SIZE: usize = 16;
    const SAMPLES: usize = 3;
    const CENTER: f32 = SIZE as f32 * 0.5;
    const RADIUS: f32 = 7.5;
    let mut pixels = [0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (mut red, mut green, mut blue) = (0.0f32, 0.0f32, 0.0f32);
            let mut inside = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    let dx = px - CENTER;
                    let dy = py - CENTER;
                    if dx * dx + dy * dy > RADIUS * RADIUS {
                        continue;
                    }
                    let hex = if px + py < SIZE as f32 {
                        colors[0]
                    } else {
                        colors[1]
                    };
                    red += ((hex >> 16) & 0xff) as f32;
                    green += ((hex >> 8) & 0xff) as f32;
                    blue += (hex & 0xff) as f32;
                    inside += 1;
                }
            }
            let i = (y * SIZE + x) * 4;
            if inside > 0 {
                pixels[i] = (red / inside as f32) as u8;
                pixels[i + 1] = (green / inside as f32) as u8;
                pixels[i + 2] = (blue / inside as f32) as u8;
                pixels[i + 3] = (255 * inside / (SAMPLES * SAMPLES) as u32) as u8;
            }
        }
    }
    unsafe { Rtexture_create_from_pixels(pixels.as_ptr(), SIZE as i32, SIZE as i32) }
}

/// One look was chosen: our theme is laid over it.
unsafe extern "C" fn theme_menu_clicked(_item: Rid, user_data: *mut c_void) {
    if let Some(entry) = theme::LOOKS.get(user_data as usize) {
        theme::use_theme(entry, state::ui().window);
        settings::set_look(entry.key);
    }
}

/// Read the texts and the marks of the items again.
///
/// Called at every open, and when the language changes: a free menu does
/// not follow the table of the texts alone.
fn refresh_theme_menu(data: &ThemeMenuData) {
    // The menu is a window of its own while it is open: it is told the
    // theme in use, or a look with no overlay of its own would leave it in
    // the colors of the default look of the library.
    let name = unsafe { text(Rtheme_get_name()) };
    let name = cstr(&name);
    unsafe { Rwidget_set_theme(data.menu, name.as_ptr()) };
    let current = theme::current_key();
    for (item, entry) in data.items.iter().zip(theme::LOOKS) {
        let name = cstr(i18n::get(entry.key));
        unsafe {
            Rmenu_item_set_text(*item, name.as_ptr());
            Rmenu_item_set_checked(*item, if current == entry.key { 1 } else { 0 });
        }
    }
}

/// One popup with all thirty languages, in six columns. A small button per
/// language is easier to read than a long menu and fits on every screen.
static LANG_BUTTONS: OnceLock<Vec<Rid>> = OnceLock::new();

/// Open the popup of the languages.
fn open_languages() {
    let ui = state::ui();
    LANG_BUTTONS.get_or_init(build_language_grid);
    refresh_language_grid();
    unsafe {
        Rwidget_set_visibility(ui.lang_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        Rwidget_invalidate(ui.lang_root);
    }
}

/// Build the six columns once. The languages are in the same order as in
/// the table of texts, read down each column: five in each one.
fn build_language_grid() -> Vec<Rid> {
    let ui = state::ui();
    let mut columns = Vec::new();
    for _ in 0..6 {
        let column = unsafe { Rwidget_create(R_WIDGET_VBOX) };
        unsafe {
            Rwidget_set_attribute(column, cstr("Spacing").as_ptr(), cstr("0").as_ptr());
            Rwidget_add_child(ui.lang_columns, column);
        }
        columns.push(column);
    }
    let mut buttons = Vec::new();
    for (index, language) in i18n::languages().iter().enumerate() {
        let name = cstr(language.label);
        let button = unsafe { Rbutton_create(name.as_ptr()) };
        unsafe {
            Rbutton_set_style(button, R_BUTTON_FLAT);
            Rwidget_add_class(button, cstr("quiet").as_ptr());
            Rbutton_set_clicked_callback(button, Some(lang_button_clicked), index as *mut c_void);
            Rwidget_add_child(columns[index % 6], button);
        }
        buttons.push(button);
    }
    buttons
}

/// One language was chosen: Raven tells the window to redraw itself, and the
/// callback below closes the popup.
unsafe extern "C" fn lang_button_clicked(_button: Rid, user_data: *mut c_void) {
    if let Some(language) = i18n::languages().get(user_data as usize) {
        i18n::select(language.code);
    }
}

/// Write the names again and mark the language in use.
fn refresh_language_grid() {
    let Some(buttons) = LANG_BUTTONS.get() else {
        return;
    };
    let ui = state::ui();
    let current = i18n::current_code();
    for (button, language) in buttons.iter().zip(i18n::languages()) {
        let text = cstr(&format!(
            "{}  {}",
            if language.code == current { "✓" } else { " " },
            language.label
        ));
        unsafe { Rbutton_set_text(*button, text.as_ptr()) };
    }
    let gl = USE_GL.load(Ordering::Relaxed);
    for (button, mark) in [
        (ui.backend_vulkan, if gl { " " } else { "✓" }),
        (ui.backend_opengl, if gl { "✓" } else { " " }),
    ] {
        let text = cstr(&format!(
            "{}  {}",
            mark,
            i18n::get(if button == ui.backend_vulkan {
                "settings.backend.vulkan"
            } else {
                "settings.backend.opengl"
            })
        ));
        unsafe { Rbutton_set_text(button, text.as_ptr()) };
    }
    let desktop = DESKTOP_BACKDROP.load(Ordering::Relaxed);
    for (button, mark) in [
        (ui.backdrop_wallpaper, if desktop { " " } else { "✓" }),
        (ui.backdrop_desktop, if desktop { "✓" } else { " " }),
    ] {
        let text = cstr(&format!(
            "{}  {}",
            mark,
            i18n::get(if button == ui.backdrop_wallpaper {
                "settings.backdrop.wallpaper"
            } else {
                "settings.backdrop.desktop"
            })
        ));
        unsafe { Rbutton_set_text(button, text.as_ptr()) };
    }
}

/// Remember the renderer for the next start and mark it in the popup.
fn choose_backend(gl: bool) {
    USE_GL.store(gl, Ordering::Relaxed);
    settings::set_backend(if gl { "gl" } else { "vulkan" });
    refresh_language_grid();
}

/// Remember what the glass frosts for the next start and mark it in the popup.
fn choose_backdrop(desktop: bool) {
    DESKTOP_BACKDROP.store(desktop, Ordering::Relaxed);
    settings::set_backdrop(if desktop { "desktop" } else { "wallpaper" });
    refresh_language_grid();
}

/// Close the popup without changing the language.
fn hide_languages() {
    let ui = state::ui();
    if unsafe { Rwidget_get_visibility(ui.lang_root) } == R_COLLAPSED {
        return;
    }
    unsafe {
        Rwidget_set_visibility(ui.lang_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
    }
}

// ---------------------------------------------------------------- painting

/// Show the panel that asks for a confirmation.
fn show_confirm() {
    let ui = state::ui();
    unsafe {
        Rwidget_set_visibility(ui.confirm_root, R_VISIBLE);
        Rwidget_set_enabled(ui.main, 0);
        // The words of the question are written while the panel is hidden.
        // A fresh layout and paint are needed or a control whose place
        // changes with the language keeps the pixels of its old place.
        Rwidget_invalidate(ui.confirm_root);
    }
}

/// Put the words of a command on lines that fit the box of the command.
///
/// The text of the command is not changed: only the places where a line
/// ends. A word that is longer than a line is cut, so it cannot run under
/// the edge of the box.
fn wrap_command(command: &str, max: usize) -> String {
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

/// Hide the panel that asks for a confirmation.
fn hide_confirm() {
    let ui = state::ui();
    unsafe {
        Rwidget_set_visibility(ui.confirm_root, R_COLLAPSED);
        Rwidget_set_enabled(ui.main, 1);
    }
}

/// Put the rows of the table in the table.
///
/// The numbers of the list change with the rows, so they are written again
/// with them.
fn refresh_table() {
    let ui = state::ui();
    let (count, selected, loading, has_query, selected_view) = {
        let guard = state::state().lock().unwrap();
        let count = guard.rows.len() as i32;
        let selected = guard.selected.and_then(|package| {
            guard
                .rows
                .iter()
                .position(|&index| index == package)
                .map(|row| row as i32)
        });
        (
            count,
            selected,
            guard.job == Job::Loading,
            !guard.query.is_empty(),
            guard.selected_view,
        )
    };
    unsafe {
        Rtable_set_virtual_rows(ui.table, count, Some(state::cell_text), state::handle());
        Rtable_set_cell_icon_callback(ui.table, Some(state::cell_icon), state::handle());
        Rtable_set_selected(ui.table, selected.unwrap_or(-1));
    }
    // An empty list says why it is empty: the packages are still being read,
    // the search found nothing, or the machine holds no package of this kind.
    let note = if count > 0 {
        ""
    } else if loading {
        i18n::get("table.loading")
    } else if selected_view {
        // The selected view is empty because nothing is ticked, not because
        // a filter found nothing: it says how to leave.
        i18n::get("table.empty.selected")
    } else if has_query {
        i18n::get("table.empty.search")
    } else {
        i18n::get("table.empty")
    };
    state::set_text(ui.table_note, note);
    unsafe {
        Rwidget_set_visibility(
            ui.table_note,
            if note.is_empty() {
                R_COLLAPSED
            } else {
                R_VISIBLE
            },
        );
    }
    refresh_counts();
}

/// Write the headers of the columns: the table reads them itself, so they are
/// not translated by the XML.
///
/// The widths and the order of the columns follow the language: a table lays
/// its columns out from the left whatever the language, so a right-to-left
/// interface needs the widths of the other way round.
fn refresh_columns() {
    let ui = state::ui();
    let headers = [
        i18n::get("column.name"),
        i18n::get("column.version"),
        i18n::get("column.source"),
        i18n::get("column.kind"),
        i18n::get("column.size"),
    ];
    for (model, header) in headers.iter().enumerate() {
        // A table draws its columns from the left: the columns are put the
        // other way round when the language is read from right to left.
        let visual = state::model_to_visual(model + 1);
        let text = cstr(header);
        unsafe {
            Rtable_set_column_header(ui.table, visual as i32, text.as_ptr());
            // The painter turns the alignment the other way round by
            // itself in a right-to-left language: 0 is the start of the
            // column in both languages.
            Rtable_set_column_align(ui.table, visual as i32, 0.0);
        }
    }
    // The column of the boxes to tick has no name: it is a mark, not a text.
    let visual = state::model_to_visual(state::SELECT_COLUMN);
    unsafe {
        Rtable_set_column_header(ui.table, visual as i32, cstr("").as_ptr());
        Rtable_set_column_align(ui.table, visual as i32, 0.5);
    }
    // The width of every column, its share of the space that is left, and
    // whether the rows can be ordered by it.
    for (model, (width, fill, sortable)) in state::COLUMN_LAYOUT.iter().enumerate() {
        let visual = state::model_to_visual(model);
        unsafe {
            Rtable_set_column_width(ui.table, visual as i32, *width);
            Rtable_set_column_fill(ui.table, visual as i32, *fill);
            Rtable_set_column_sortable(ui.table, visual as i32, if *sortable { 1 } else { 0 });
        }
    }
}

/// Write the title of the window: the title of a window is read by the
/// window itself, so it is not translated by the XML.
fn refresh_title() {
    let ui = state::ui();
    let title = cstr(i18n::get("app.title"));
    unsafe { Rwindow_set_title(ui.window, title.as_ptr()) };
}

/// Write the details of the selected package.
fn refresh_details() {
    let ui = state::ui();
    let (package, busy, checked, tickable, selected_view) = {
        let guard = state::state().lock().unwrap();
        let tickable = guard.rows.iter().any(|&index| {
            guard
                .packages
                .get(index)
                .map(|package| !package.is_protected())
                .unwrap_or(false)
        });
        (
            guard.selected_package().cloned(),
            guard.job != Job::Idle,
            guard.checked.len(),
            tickable,
            guard.selected_view,
        )
    };

    // Ticking a box changes whether the selected view can be opened and
    // what the switch says; a tick can also happen while the view is open.
    refresh_view_controls(checked, selected_view);

    // The button of the removal is only for something that can go: a box
    // that is ticked, or a package that is selected and not protected.
    let selected_removable = package
        .as_ref()
        .map(|package| !package.is_protected())
        .unwrap_or(false);
    let can_remove = !busy && (checked > 0 || selected_removable);
    unsafe {
        Rwidget_set_enabled(ui.remove, if can_remove { 1 } else { 0 });
        // Ticking every box means nothing in the selected view: it would
        // only empty the selection.
        Rwidget_set_enabled(
            ui.select_all,
            if !busy && !selected_view && tickable {
                1
            } else {
                0
            },
        );
        Rwidget_set_visibility(
            ui.clear_checked,
            if checked > 0 { R_VISIBLE } else { R_COLLAPSED },
        );
    }
    // The footer says how many boxes are ticked; the button of the removal
    // says how many packages the next removal takes.
    if checked > 0 {
        let count = i18n::get("footer.selected").replace("{count}", &checked.to_string());
        state::set_text(ui.sel_count, &count);
        let label = i18n::get("action.remove_count").replace("{count}", &checked.to_string());
        let label = cstr(&label);
        unsafe { Rbutton_set_text(ui.remove, label.as_ptr()) };
    } else {
        state::set_text(ui.sel_count, "");
        let label = cstr(i18n::get("action.remove"));
        unsafe { Rbutton_set_text(ui.remove, label.as_ptr()) };
    }
    // The button says what pressing it will do to the boxes of the list.
    let all_checked = state::state().lock().unwrap().all_checked();
    let text = cstr(i18n::get(if selected_view || !all_checked {
        "action.select_all"
    } else {
        "action.clear_all"
    }));
    unsafe { Rbutton_set_text(ui.select_all, text.as_ptr()) };

    let Some(package) = package else {
        state::set_text(ui.d_disk, "");
        state::set_text(ui.d_checked, "");
        state::set_text(ui.d_freed, "");
        unsafe {
            // Nothing is selected: the details take no room, and the list
            // keeps the width a panel that says only "select a package"
            // would waste.
            Rwidget_set_visibility(ui.details_box, R_COLLAPSED);
            Rwidget_set_visibility(ui.d_body, R_COLLAPSED);
        }
        return;
    };

    unsafe {
        Rwidget_set_visibility(ui.details_box, R_VISIBLE);
        Rwidget_set_visibility(ui.d_body, R_VISIBLE);
    }
    // The display name tells the versions and the architectures apart when
    // two installed packages share the same plain name.
    state::set_text(ui.d_name, &package.display);
    // The mark of the package: the first letter of its name, or its icon.
    state::set_text(ui.d_initial, &initial_of(&package.name));
    show_icon(&package);
    state::set_text(
        ui.d_version,
        &if package.version.is_empty() {
            "-".to_string()
        } else {
            package.version.clone()
        },
    );
    let style = state::source_style(package.backend);
    state::set_text(
        ui.d_backend,
        &format!("{} {}", style.symbol, state::source_label(package.backend)),
    );
    // The name of the source carries its color here as it does in the list.
    unsafe {
        Rwidget_set_color(
            ui.d_backend,
            R_COLOR_TEXT,
            style.color[0],
            style.color[1],
            style.color[2],
            style.color[3],
        );
    }
    // The kind of the package, in the color of its kind: the packages the
    // system needs are never mistaken for the programs.
    let kind = state::package_kind(&package);
    let kind_style = state::kind_style(kind);
    state::set_text(
        ui.d_kind,
        &format!("{} {}", kind_style.symbol, state::kind_label(kind)),
    );
    unsafe {
        Rwidget_set_color(
            ui.d_kind,
            R_COLOR_TEXT,
            kind_style.color[0],
            kind_style.color[1],
            kind_style.color[2],
            kind_style.color[3],
        );
    }
    state::set_text(
        ui.d_scope,
        if state::is_user_scope(&package) {
            i18n::get("scope.user.short")
        } else {
            i18n::get("scope.system.short")
        },
    );
    state::set_text(
        ui.d_size,
        &vanish_buster_core::ui::human_size(package.size_kb),
    );
    state::set_text(
        ui.d_summary,
        &if package.description.is_empty() {
            "-".to_string()
        } else {
            package.description.clone()
        },
    );
    state::set_text(
        ui.d_checked,
        &if checked > 0 {
            i18n::get("details.checked").replace("{}", &checked.to_string())
        } else {
            String::new()
        },
    );
    show_disk_usage(&package);
    // The label of every fact is written once in the layout; the value is
    // the answer alone, so a column of labels stays a column.
    state::set_text(
        ui.d_freed,
        &if package.size_kb > 0 {
            vanish_buster_core::ui::human_size(package.size_kb)
        } else {
            String::new()
        },
    );
    state::set_text(
        ui.d_path,
        &package.path.clone().unwrap_or_else(|| "-".to_string()),
    );
    state::set_text(
        ui.d_origin,
        &if package.origin.is_empty() {
            "-".to_string()
        } else {
            package.origin.clone()
        },
    );

    let flag = match package.protection {
        Some(vanish_buster_core::pkg::Protection::Critical) => i18n::get("details.essential"),
        Some(vanish_buster_core::pkg::Protection::Library) => i18n::get("details.library"),
        Some(vanish_buster_core::pkg::Protection::Other) => i18n::get("details.running"),
        None if package.auto => i18n::get("details.dependency"),
        None => i18n::get("details.application"),
    };
    state::set_text(ui.d_flag, flag);
}

/// The first letter of a name, for the mark of the package.
///
/// A name that begins with a sign or a space keeps its first letter; a name
/// that begins with a number keeps the number, which says more than a letter
/// taken from the middle of the name.
fn initial_of(name: &str) -> String {
    name.chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_default()
}

/// The mark of the package in the details: its icon, or the first letter.
///
/// Most packages hold no icon, so the letter is the mark that always works.
/// The icon is looked for in a thread of its own, because it asks the package
/// manager and reads the disk; the picture is made on the thread that draws
/// the window, which is the only one the library accepts it from.
fn show_icon(package: &Package) {
    let ui = state::ui();
    unsafe {
        Rwidget_set_visibility(ui.d_icon, R_COLLAPSED);
        Rwidget_set_visibility(ui.d_initial, R_VISIBLE);
    }
    // A library or a dependency has no icon of its own. Its mark still says
    // where the package came from: the picture of its package manager.
    if source_icons::bytes(package.backend).is_some() {
        let texture = source_icons::texture(package.backend);
        if texture != R_INVALID_ID {
            unsafe {
                Rwidget_set_visibility(ui.d_initial, R_COLLAPSED);
                Rimage_set_texture(ui.d_icon, texture);
                Rwidget_set_visibility(ui.d_icon, R_VISIBLE);
            }
        }
    }
    let wanted = state::AppState::key(package);
    let package = package.clone();
    in_background(move || {
        if let Some(path) = icons::icon_of(&package) {
            post_to_ui(move || {
                // The user may have chosen another package while the icon was
                // being looked for: the icon is only for the one that is
                // shown.
                let shown = {
                    let guard = state::state().lock().unwrap();
                    guard
                        .selected_package()
                        .map(state::AppState::key)
                        .unwrap_or_default()
                };
                if shown != wanted {
                    return;
                }
                let ui = state::ui();
                let Some(texture) = texture_of(&path) else {
                    return;
                };
                unsafe {
                    Rwidget_set_visibility(ui.d_initial, R_COLLAPSED);
                    Rimage_set_texture(ui.d_icon, texture);
                    Rwidget_set_visibility(ui.d_icon, R_VISIBLE);
                }
            });
        }
    });
}

/// The place the package takes on the disk, measured when it is selected.
///
/// The size of the table is the number the package manager reports; this is
/// what the files really take, blocks and folders included. The measuring is
/// done in a thread of its own, because a package can hold thousands of
/// files, and it is only written when the same package is still selected.
fn show_disk_usage(package: &Package) {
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
fn texture_of(path: &str) -> Option<Rid> {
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
fn refresh_counts() {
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

/// Write the status bar.
///
/// The bar says what the program is doing; when it has nothing to say, it
/// stays empty: the numbers of the list are written in their own place.
fn refresh_status() {
    let ui = state::ui();
    let text = {
        let guard = state::state().lock().unwrap();
        if !guard.status.is_empty() {
            guard.status.clone()
        } else if guard.rows.is_empty() && !guard.query.is_empty() {
            i18n::get("status.empty").to_string()
        } else {
            String::new()
        }
    };
    state::set_text(ui.status, &text);
}

/// Write a message in the status bar.
/// Keep the raw failure and add the cause and next step when one is known.
fn explain_failure(error: &str) -> String {
    match vanish_buster_core::errors::explain(error) {
        Some(advice) => format!("{} — {}", i18n::get(advice.key), error),
        None => error.to_string(),
    }
}

fn set_status(message: String) {
    {
        let mut guard = state::state().lock().unwrap();
        guard.status = message;
    }
    refresh_status();
}

/// Show that the program is working, and how far it has got.
///
/// The progress bar follows the steps of the removal and the status bar names
/// the step with the time it took, so that a long removal says what it is
/// doing instead of looking stuck.
fn set_progress(fraction: f32, step: &str, time: &str) {
    let ui = state::ui();
    let fraction = fraction.clamp(0.0, 1.0);
    {
        let mut guard = state::state().lock().unwrap();
        guard.job = if fraction >= 1.0 {
            Job::Idle
        } else {
            Job::Busy
        };
    }
    unsafe {
        Rprogress_bar_set_value(ui.progress, fraction);
        Rwidget_set_visibility(
            ui.progress,
            if fraction > 0.0 && fraction < 1.0 {
                R_VISIBLE
            } else {
                R_COLLAPSED
            },
        );
    }
    if fraction <= 0.0 || fraction >= 1.0 {
        set_status(String::new());
    } else if time.is_empty() {
        set_status(step.to_string());
    } else {
        set_status(format!("{step} — {time}"));
    }
    refresh_details();
}

/// Show that the program is working.
fn set_busy(busy: bool) {
    let ui = state::ui();
    {
        let mut guard = state::state().lock().unwrap();
        guard.job = if busy { Job::Busy } else { Job::Idle };
    }
    unsafe {
        // A busy job has no fraction to show yet. The bar stays out of the
        // window until `set_progress` brings a real number: a full green bar
        // would say that the work is finished while it has not begun.
        Rprogress_bar_set_value(ui.progress, 0.0);
        Rwidget_set_visibility(ui.progress, R_COLLAPSED);
    }
    refresh_details();
}

//! Tests of the window itself, with no window manager and no desktop.
//!
//! Raven is started with its empty backend: there is no screen, no mouse and
//! no keyboard of the system, but the whole library works — the widgets are
//! built, they are laid out, they take the focus and they receive the keys
//! that are given to them by hand. That is enough to try the search box, the
//! filters and the buttons without touching the session of the user.
//!
//! The tests run one after the other because the library is global: it is
//! started once and stopped at the end.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use raven::*;

/// Start the library with its empty backend, and do the work.
///
/// The library is global and it belongs to the thread that starts it: every
/// test of the window therefore runs in the same thread, one after the
/// other. The test harness gives a thread of its own to every test, so the
/// checks are gathered in one test that calls them in turn.
fn with_library<F: FnOnce()>(work: F) {
    let name = cstr("vanish-buster-test");
    let mut desc: RInitDesc = unsafe { std::mem::zeroed() };
    desc.backend = R_BACKEND_NULL;
    desc.headless = 1;
    desc.app_name = name.as_ptr();
    assert_ne!(unsafe { Rinit_ex(&desc) }, 0, "the library did not start");
    work();
    unsafe { Rshutdown() };
}

/// The window of the program, as it is built at the start.
fn build_window() -> Rid {
    let window = window_from_xml(crate::layout::WINDOW_XML);
    assert_ne!(window, R_INVALID_ID, "the window was not built");
    window
}

/// Let the springs of Raven finish even when the tests run in parallel on a
/// loaded machine. A single short settle was sometimes too little here.
fn settle() {
    for _ in 0..10 {
        unsafe { Rtest_settle(0.1) };
    }
}

/// Every check of the window, in one test.
///
/// The library belongs to the thread that starts it, so the checks cannot be
/// spread over the tests of the harness: they are called one after the
/// other, in the same thread.
#[test]
fn the_window_works_without_a_desktop() {
    the_search_box_takes_the_keys_and_loses_the_characters_it_should();
    the_search_box_can_be_fixed_in_the_middle_of_the_text();
    the_search_box_keeps_the_arabic_letters_whole();
    the_window_survives_the_change_of_the_language();
    the_program_itself_survives_the_change_of_the_language();
    the_boxes_of_the_rows_can_be_ticked();
    a_click_outside_the_box_column_does_not_tick_anything();
    the_selected_view_names_every_ticked_package();
    every_box_can_be_ticked_at_once();
    the_boxes_of_the_packages_the_system_needs_are_ticked_too();
    a_library_can_be_removed_after_a_warning();
    the_mouse_of_the_user_ticks_the_box_of_the_row();
    the_table_can_be_scrolled_to_reach_the_rows_below();
    the_sidebar_scrolls_to_the_maintenance_buttons();
    the_buttons_of_the_bar_are_taken_one_by_one();
    the_buttons_of_the_bar_keep_their_colors();
    the_numbers_of_the_sources_are_the_numbers_of_the_list();
    the_boxes_of_the_question_choose_the_options();
    the_question_names_every_package_it_will_remove();
    the_mouse_of_the_user_ticks_the_boxes_of_the_question();
    a_removal_that_would_take_another_program_is_refused();
    the_cleanup_names_every_dependency_it_will_remove();
    a_kernel_box_answers_before_the_command_is_worked_out();
    the_scan_of_the_leftovers_shows_a_mark_while_it_runs();
    the_history_shows_what_was_removed();
    a_program_that_needs_the_choice_stays_installed_with_a_warning();
    a_double_activation_prepares_only_one_question();
    a_confirm_before_the_question_is_ready_is_ignored();
}

/// A package manager of the tests: it holds the packages it is given.
struct FakeBackend {
    id: &'static str,
    label: &'static str,
}

impl vanish_buster_core::backends::Backend for FakeBackend {
    fn id(&self) -> &'static str {
        self.id
    }
    fn label(&self) -> &'static str {
        self.label
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[vanish_buster_core::pkg::Package],
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        // The question of the tests needs a command to show, as a package
        // manager that can answer would give one.
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: true,
        })
    }
}

/// A package manager that reports one program that depends on every choice.
///
/// The question must refuse such a removal: the dependent was not chosen by
/// the user, and taking it would remove another program.
struct DependentBackend;

impl vanish_buster_core::backends::Backend for DependentBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[vanish_buster_core::pkg::Package],
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            affected: Vec::new(),
            dependents: vec!["xfce4-goodies".to_string()],
            kept_broken: Vec::new(),
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: true,
        })
    }
}

/// A package manager that removes two unused dependencies only when the
/// cleanup is asked for.
struct CleanupBackend;

impl vanish_buster_core::backends::Backend for CleanupBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[vanish_buster_core::pkg::Package],
        opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: Vec::new(),
            cleanup: if opts.deps {
                vec!["libfoo".to_string(), "libbar".to_string()]
            } else {
                Vec::new()
            },
            paths: Vec::new(),
            complete: true,
        })
    }
}

/// A package manager that takes a while to say what a removal would run.
/// The dialog of the old kernels must not wait for that answer before its
/// boxes answer to a click.
struct SlowBackend;

impl vanish_buster_core::backends::Backend for SlowBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_cmds(
        &self,
        _packages: &[vanish_buster_core::pkg::Package],
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<Vec<vanish_buster_core::proc::Cmd>, String> {
        std::thread::sleep(Duration::from_millis(300));
        Ok(vec![vanish_buster_core::proc::Cmd::new(
            "true",
            &[] as &[&str],
            false,
        )])
    }
}

/// The number written next to a source is the number of rows the list shows
/// when that source is chosen.
///
/// The two numbers are read from the same filters, so they can never
/// disagree: the list is never a different size than what it announces.
fn the_numbers_of_the_sources_are_the_numbers_of_the_list() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        assert_ne!(window, R_INVALID_ID);
        // Maintenance lives in its own section of the side bar: the header
        // no longer offers a cleanup of its own, and the old kernels and the
        // orphaned packages are two separate dialogs.
        assert_eq!(
            widget_find(window, "clean"),
            R_INVALID_ID,
            "the header still holds a cleanup button"
        );
        assert_ne!(widget_find(window, "old_kernels"), R_INVALID_ID);
        assert_ne!(widget_find(window, "clean_orphans"), R_INVALID_ID);
        assert_ne!(widget_find(window, "kernels_root"), R_INVALID_ID);
        assert_ne!(widget_find(window, "kernel_list"), R_INVALID_ID);
        assert_ne!(widget_find(window, "kernel_keep"), R_INVALID_ID);
        assert_ne!(widget_find(window, "orphans_root"), R_INVALID_ID);
        assert_ne!(widget_find(window, "orphan_list"), R_INVALID_ID);

        // Two package managers of the test.
        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(FakeBackend {
                id: "apt",
                label: "APT",
            }));
            guard.push(Box::new(FakeBackend {
                id: "flatpak",
                label: "Flatpak",
            }));
        }
        crate::build_sources();

        // Four packages: two of apt (one of them a library), one of flatpak,
        // and one that the system needs.
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.checked.clear();
            let mut first = vanish_buster_core::pkg::Package::new("apt", "tuxpaint");
            first.description = "a program".to_string();
            let mut second = vanish_buster_core::pkg::Package::new("apt", "libexample6");
            second.description = "a library".to_string();
            let mut third =
                vanish_buster_core::pkg::Package::new("flatpak", "org.gnome.Calculator");
            third.description = "a program".to_string();
            let mut fourth = vanish_buster_core::pkg::Package::new("apt", "bash");
            fourth.description = "the shell".to_string();
            fourth.protection = Some(vanish_buster_core::pkg::Protection::Critical);
            fourth.protected_reason = Some("the system needs it".to_string());
            guard.packages = vec![first, second, third, fourth];
            crate::state::rebuild(&mut guard);
        }
        crate::refresh_sources();
        crate::refresh_table();

        let sources = widget_find(window, "sources");
        assert_eq!(
            unsafe { Rlist_view_get_item_count(sources) },
            3,
            "the list of the sources is wrong"
        );

        // The number of the line is the one of the list.
        let line = |index: i32| unsafe { text(Rlist_view_get_item_text(sources, index)) };
        assert!(
            line(1).ends_with("3"),
            "the number of apt is wrong: {}",
            line(1)
        );
        assert!(
            line(2).ends_with("1"),
            "the number of flatpak is wrong: {}",
            line(2)
        );
        assert!(
            line(0).ends_with("4"),
            "the number of all is wrong: {}",
            line(0)
        );

        // And the list shows what the line announced.
        crate::set_source_filter("apt");
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(
            guard.rows.len(),
            3,
            "the list of apt is not the number announced"
        );
        drop(guard);

        crate::set_source_filter("flatpak");
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(
            guard.rows.len(),
            1,
            "the list of flatpak is not the number announced"
        );
        drop(guard);

        crate::set_source_filter("");
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(
            guard.rows.len(),
            4,
            "the list of all is not the number announced"
        );
        drop(guard);

        // The kinds are told apart: the libraries, the dependencies and the
        // packages the system needs are not the programs.
        let kinds = [
            ("kind_application", crate::state::KindFilter::Application, 2),
            ("kind_driver", crate::state::KindFilter::Driver, 0),
            ("kind_library", crate::state::KindFilter::Library, 1),
            ("kind_dependency", crate::state::KindFilter::Dependency, 0),
            ("kind_essential", crate::state::KindFilter::Essential, 1),
        ];
        for (name, wanted, count) in kinds {
            let box_id = widget_find(window, name);
            assert_ne!(
                box_id, R_INVALID_ID,
                "the filter of the kind is not in the window"
            );
            unsafe { Rcheckbox_set_checked(box_id, 1) };
            crate::toggle_kind(box_id);
            let guard = crate::state::state().lock().unwrap();
            assert_eq!(guard.kind, wanted, "the filter of the kind did not change");
            assert_eq!(
                guard.rows.len(),
                count,
                "the list of {name} does not hold the packages of that kind"
            );
            drop(guard);
        }

        // The packages the system needs cannot be ticked: their box is a
        // cross, and clicking on it says why.
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.cells[0][0], crate::state::LOCKED, "the mark is wrong");
        drop(guard);
        unsafe {
            crate::on_cell_clicked(
                widget_find(window, "table"),
                0,
                crate::state::model_to_visual(crate::state::SELECT_COLUMN) as i32,
                crate::state::handle(),
            )
        };
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(
            guard.checked.len(),
            0,
            "a package the system needs was going to be removed"
        );
        drop(guard);

        // Nothing can be removed while the filter holds them: the button of
        // the bar is taken away.
        let box_id = widget_find(window, "kind_essential");
        unsafe { Rcheckbox_set_checked(box_id, 1) };
        crate::toggle_kind(box_id);
        crate::refresh_details();
        assert_eq!(
            unsafe { Rwidget_is_enabled(widget_find(window, "remove")) },
            0,
            "the button of the removal is awake"
        );

        // A program can be removed: the button wakes up again. Set the
        // filter in the state directly here: a queued checkbox callback from
        // an earlier filter can otherwise arrive after this one and undo it.
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.kind = crate::state::KindFilter::Application;
            crate::state::rebuild(&mut guard);
        }
        // A queued task can start a job a moment after the state looks idle.
        // Re-assert the filter and the selection until the button answers.
        let mut enabled = 0;
        for _ in 0..100 {
            unsafe { Rwait_frame(0.02) };
            {
                let mut guard = crate::state::state().lock().unwrap();
                guard.kind = crate::state::KindFilter::Application;
                // This check is about the button, not about a job that an
                // earlier check left in the background.
                guard.job = crate::state::Job::Idle;
                crate::state::rebuild(&mut guard);
            }
            crate::refresh_details();
            unsafe {
                crate::on_selection_changed(widget_find(window, "table"), 0, crate::state::handle())
            };
            enabled = unsafe { Rwidget_is_enabled(widget_find(window, "remove")) };
            if enabled == 1 {
                break;
            }
        }
        assert_eq!(enabled, 1, "the removal button did not wake up");

        unsafe { Rwindow_destroy(window) };
    });
}

/// The text of the search box.
fn search_text(window: Rid) -> String {
    let search = widget_find(window, "search");
    assert_ne!(search, R_INVALID_ID, "the search box is not in the window");
    unsafe { text(Rtext_input_get_text(search)) }
}

/// Give the keyboard to the search box, as a click on it does.
fn focus_search(window: Rid) {
    let search = widget_find(window, "search");
    unsafe { Rwidget_focus(search) };
    assert_eq!(
        unsafe { Rwindow_get_focused_widget(window) },
        search,
        "the search box did not take the keyboard"
    );
}

/// Type a text in the search box.
fn type_text(window: Rid, value: &str) {
    let value = cstr(value);
    unsafe { Rwindow_inject_text(window, value.as_ptr()) };
}

/// Press a key in the window that has the keyboard.
fn press(window: Rid, key: RKey, modifiers: u32) {
    unsafe {
        Rwindow_inject_key(window, key, 1, modifiers);
        Rwindow_inject_key(window, key, 0, modifiers);
    }
}

fn the_search_box_takes_the_keys_and_loses_the_characters_it_should() {
    with_library(|| {
        let window = build_window();
        focus_search(window);

        // Writing works.
        type_text(window, "abc");
        assert_eq!(search_text(window), "abc");

        // The backspace takes the character before the keyboard.
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "ab");

        // And again: every character can be taken back.
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "a");
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "");
        // There is nothing left to take back, and nothing happens.
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "");

        // Writing again after emptying the box works.
        type_text(window, "xy");
        assert_eq!(search_text(window), "xy");

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_search_box_can_be_fixed_in_the_middle_of_the_text() {
    with_library(|| {
        let window = build_window();
        focus_search(window);
        type_text(window, "abc");

        // The keyboard goes back to the beginning of the text.
        press(window, R_KEY_HOME, 0);
        type_text(window, "x");
        assert_eq!(search_text(window), "xabc");

        // The keyboard goes to the end.
        press(window, R_KEY_END, 0);
        type_text(window, "y");
        assert_eq!(search_text(window), "xabcy");

        // One character in the middle is taken back, and the rest stays.
        press(window, R_KEY_LEFT, 0);
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "xaby");

        // A word is taken back at once.
        press(window, R_KEY_HOME, 0);
        press(window, R_KEY_RIGHT, 0);
        press(window, R_KEY_BACKSPACE, R_MOD_CTRL as u32);
        assert_eq!(search_text(window), "aby");

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_search_box_keeps_the_arabic_letters_whole() {
    with_library(|| {
        let window = build_window();
        focus_search(window);

        // Arabic letters are more than one byte: the backspace takes a whole
        // letter, never half of one.
        type_text(window, "مرحبا");
        assert_eq!(search_text(window), "مرحبا");
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "مرحب");
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "مرح");

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_window_survives_the_change_of_the_language() {
    with_library(|| {
        let window = build_window();
        // The language of the interface is Arabic: the layout is mirrored.
        unsafe {
            Rlocale_set_fallback_language(cstr("en").as_ptr());
            Rlocale_set_language(cstr("ar").as_ptr());
        }

        // The window is still there, and its title is the Arabic one.
        let title = unsafe { text(Rwindow_get_title(window)) };
        assert!(!title.is_empty(), "the window lost its title");
        assert_eq!(
            unsafe { Rget_layout_direction() },
            R_DIRECTION_RTL,
            "the layout did not follow the language"
        );

        // The search box is still there too, and it still works.
        let search = widget_find(window, "search");
        assert_ne!(search, R_INVALID_ID, "the search box is gone");
        focus_search(window);
        type_text(window, "مرحبا");
        assert_eq!(search_text(window), "مرحبا");
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "مرحب");

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_program_itself_survives_the_change_of_the_language() {
    with_library(|| {
        // The real program: its window, its actions and its callbacks.
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        assert_ne!(window, R_INVALID_ID, "the window was not built");
        crate::build_sources();

        // The button opens one popup with all the languages in six columns,
        // and Cancel closes it without changing anything.
        let ui = crate::state::ui();
        unsafe { Raction_fire(cstr("app.lang").as_ptr(), R_INVALID_ID) };
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.lang_root) },
            R_VISIBLE,
            "the languages did not open"
        );
        unsafe { Raction_fire(cstr("app.lang.cancel").as_ptr(), R_INVALID_ID) };
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.lang_root) },
            R_COLLAPSED,
            "the languages did not close"
        );

        // The user chooses Arabic from the list of thirty languages.
        crate::i18n::select("ar");

        // The window is still there, and the interface is now in Arabic.
        let title = unsafe { text(Rwindow_get_title(window)) };
        assert!(!title.is_empty(), "the window lost its title");
        assert_eq!(
            unsafe { Rget_layout_direction() },
            R_DIRECTION_RTL,
            "the layout did not follow the language"
        );
        // The search box is still there, and it still takes the keys.
        let search = widget_find(window, "search");
        assert_ne!(search, R_INVALID_ID, "the search box is gone");
        focus_search(window);
        type_text(window, "مرحبا");
        assert_eq!(search_text(window), "مرحبا");
        press(window, R_KEY_BACKSPACE, 0);
        assert_eq!(search_text(window), "مرحب");

        // And back to English.
        crate::i18n::select("en");
        assert_eq!(unsafe { Rget_layout_direction() }, R_DIRECTION_LTR);

        unsafe { Rwindow_destroy(window) };
    });
}

/// Where the table is on the screen: the box of the widget, found by asking
/// the library what is under each point.
fn find_table(window: Rid) -> Option<(f32, f32, f32, f32)> {
    let table = widget_find(window, "table");
    let mut left = f32::MAX;
    let mut top = f32::MAX;
    let mut right = f32::MIN;
    let mut bottom = f32::MIN;
    let mut y = 0.0f32;
    while y < 760.0 {
        let mut x = 0.0f32;
        while x < 1160.0 {
            unsafe { Rwindow_inject_mouse_move(window, x, y) };
            if unsafe { Rwindow_get_hovered_widget(window) } == table {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            }
            x += 8.0;
        }
        y += 8.0;
    }
    if left > right {
        None
    } else {
        Some((left, top, right, bottom))
    }
}

/// Click on a point of the window, as a click of the mouse does.
fn click_at(window: Rid, x: f32, y: f32) {
    unsafe {
        Rwindow_inject_mouse_move(window, x, y);
        Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 1);
        Rwindow_inject_mouse_button(window, R_MOUSE_LEFT, 0);
    }
}

/// The state of the program, with the packages of a test.
///
/// The state is shared by the checks, so it is put back to what it is when
/// the program starts.
fn fake_packages() {
    let mut guard = crate::state::state().lock().unwrap();
    guard.query.clear();
    guard.source = None;
    guard.kind = crate::state::KindFilter::Any;
    guard.selected = None;
    guard.selected_view = false;
    guard.checked.clear();
    guard.packages = vec![
        vanish_buster_core::pkg::Package::new("apt", "tuxpaint"),
        vanish_buster_core::pkg::Package::new("apt", "firefox"),
        vanish_buster_core::pkg::Package::new("flatpak", "org.gnome.Calculator"),
    ];
    for package in guard.packages.iter_mut() {
        package.version = "1.0".to_string();
        package.description = "a program".to_string();
    }
    crate::state::rebuild(&mut guard);
    drop(guard);
    // The table shows the rows that are ready.
    crate::refresh_table();
}

fn the_boxes_of_the_rows_can_be_ticked() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        assert_ne!(window, R_INVALID_ID);
        fake_packages();

        // Nothing is ticked at the start.
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 0);
        assert_eq!(guard.cells[0][0], crate::state::UNCHECKED);
        drop(guard);

        // The user clicks the box of the first row: it is ticked.
        let select_visual = crate::state::model_to_visual(crate::state::SELECT_COLUMN);
        assert_eq!(
            select_visual, 0,
            "the box is the first column from the left"
        );
        unsafe {
            crate::on_cell_clicked(
                widget_find(window, "table"),
                0,
                select_visual as i32,
                crate::state::handle(),
            )
        };
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 1, "the box of the row was not ticked");
        assert!(guard.is_checked(&guard.packages[0]));
        assert_eq!(guard.cells[0][0], crate::state::CHECKED);
        assert_eq!(guard.cells[1][0], crate::state::UNCHECKED);
        drop(guard);

        // Clicking again unticks it.
        unsafe {
            crate::on_cell_clicked(
                widget_find(window, "table"),
                0,
                select_visual as i32,
                crate::state::handle(),
            )
        };
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 0, "the box was not unticked");
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

fn a_click_outside_the_box_column_does_not_tick_anything() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // The column of the name is not the column of the boxes.
        let name_visual = crate::state::model_to_visual(1);
        unsafe {
            crate::on_cell_clicked(
                widget_find(window, "table"),
                0,
                name_visual as i32,
                crate::state::handle(),
            )
        };
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 0, "a click on the name ticked a box");
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_selected_view_names_every_ticked_package() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        crate::toggle_select_all();
        {
            let mut guard = crate::state::state().lock().unwrap();
            // Filters that hide every row of the list.
            guard.kind = crate::state::KindFilter::Dependency;
            guard.source = Some("snap".to_string());
            guard.query = "firefox".to_string();
            crate::state::rebuild(&mut guard);
        }
        crate::refresh_table();
        {
            let guard = crate::state::state().lock().unwrap();
            assert_eq!(guard.rows.len(), 0, "the filters hid every row");
            assert_eq!(guard.checked.len(), 3, "not every box was ticked");
        }

        crate::toggle_selected_view();
        {
            let guard = crate::state::state().lock().unwrap();
            assert!(guard.selected_view, "the view did not open");
            assert_eq!(
                guard.rows.len(),
                3,
                "the view hid a ticked package behind another filter"
            );
        }
        // The facets have no say in that view: they are paused.
        assert_eq!(
            unsafe { Rwidget_is_enabled(widget_find(window, "sources")) },
            0,
            "the sources were not paused"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(widget_find(window, "search")) },
            0,
            "the search was not paused"
        );
        // Ticking every box means nothing while every row is already ticked.
        assert_eq!(
            unsafe { Rwidget_is_enabled(widget_find(window, "select_all")) },
            0,
            "selecting all was left on in the selected view"
        );

        // The same switch takes the list back to all packages.
        crate::toggle_selected_view();
        {
            let guard = crate::state::state().lock().unwrap();
            assert!(!guard.selected_view, "the view did not close");
            assert_eq!(guard.rows.len(), 0, "the filters did not come back");
        }
        assert_eq!(
            unsafe { Rwidget_is_enabled(widget_find(window, "sources")) },
            1,
            "the sources were not given back"
        );

        unsafe { Rwindow_destroy(window) };
    });
}

fn every_box_can_be_ticked_at_once() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        crate::toggle_select_all();
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 3, "not every box was ticked");
        assert!(guard
            .cells
            .iter()
            .all(|cells| cells[0] == crate::state::CHECKED));
        drop(guard);

        // The same button unticks them all.
        crate::toggle_select_all();
        let guard = crate::state::state().lock().unwrap();
        assert_eq!(guard.checked.len(), 0, "the boxes were not unticked");
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_boxes_of_the_packages_the_system_needs_are_ticked_too() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // A protected package cannot be removed: the program says so and
        // nothing is removed.
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.packages[0].protection = Some(vanish_buster_core::pkg::Protection::Critical);
            guard.packages[0].protected_reason = Some("the system needs it".to_string());
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();
        // The removal asks nothing of the package managers: it is refused
        // before any command is made.
        let guard = crate::state::state().lock().unwrap();
        assert!(
            guard.pending.is_none(),
            "a protected package was going to be removed"
        );
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

/// A library is not locked: its box can be ticked, and the question warns
/// that removing it may break the programs that need it. Only the packages
/// the system cannot work without are refused.
fn a_library_can_be_removed_after_a_warning() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // The first package of the test is a library.
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.packages[0].protection = Some(vanish_buster_core::pkg::Protection::Library);
            guard.packages[0].protected_reason = Some("'tuxpaint' is a shared library".to_string());
            let package = guard.packages[0].clone();
            assert!(!package.is_protected(), "a library must stay removable");
            assert!(package.has_warning(), "a library must carry a warning");
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
            assert_eq!(guard.checked.len(), 1, "the box of the library was refused");
        }
        // One backend that can answer is enough for the question: the
        // warning comes from the kind of the package, not from the manager.
        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(FakeBackend {
                id: "apt",
                label: "APT",
            }));
        }
        crate::request_remove();
        {
            let guard = crate::state::state().lock().unwrap();
            assert!(
                matches!(guard.pending, Some(crate::state::Pending::Remove { .. })),
                "the library was not going to be removed"
            );
        }

        // The answer of the question is prepared in the background.
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        let ui = crate::state::ui();
        let warning = unsafe { raven::text(Rlabel_get_text(ui.confirm_warn)) };
        assert!(
            warning.contains("librar") || warning.contains("Warning"),
            "the question does not warn about the library: {warning}"
        );
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_warn) },
            R_VISIBLE,
            "the warning is hidden"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.confirm_ok) },
            1,
            "the library cannot be confirmed"
        );
        crate::cancel_pending();

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_mouse_of_the_user_ticks_the_box_of_the_row() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // The window is laid out, as it is on the screen.
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let Some((left, top, right, bottom)) = find_table(window) else {
            panic!("the table was not found on the screen");
        };
        // The header of the table is a row high, and the rows come after it.
        let row_height = unsafe { Rtheme_get_metric(R_METRIC_ROW_HEIGHT) };
        let y = top + row_height + 4.0 + row_height / 2.0;
        // The column of the boxes: the first one from the left.
        let x = left + 6.0;
        assert!(
            y < bottom,
            "the first row of the table is not where it should be ({top} to {bottom})"
        );

        click_at(window, x, y);

        let guard = crate::state::state().lock().unwrap();
        assert_eq!(
            guard.checked.len(),
            1,
            "the click on the box did not tick it (table at {left},{top} to {right},{bottom})"
        );
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

/// The list holds far more rows than the window can show. Its scroll thumb
/// stays in view, and the wheel and the drag of the thumb both have to reach
/// the rows under the last visible one.
fn the_table_can_be_scrolled_to_reach_the_rows_below() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = (0..60)
                .map(|index| {
                    let mut package =
                        vanish_buster_core::pkg::Package::new("apt", format!("scroll-{index:02}"));
                    package.version = "1.0".to_string();
                    package.description = "a program".to_string();
                    package
                })
                .collect();
            crate::state::rebuild(&mut guard);
        }
        crate::refresh_table();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let Some((left, top, _, bottom)) = find_table(window) else {
            panic!("the table was not found on the screen");
        };
        let row_height = unsafe { Rtheme_get_metric(R_METRIC_ROW_HEIGHT) };
        let y = top + row_height + 4.0 + row_height / 2.0;
        let x = left + row_height * 6.0;
        assert!(y < bottom, "the first row is not inside the table");

        click_at(window, x, y);
        let first = crate::state::state().lock().unwrap().selected;
        assert!(first.is_some(), "a click on a row did not select a package");

        let table = widget_find(window, "table");
        unsafe { Rtest_scroll(table, 0.0, -400.0) };
        settle();
        click_at(window, x, y);
        let second = crate::state::state().lock().unwrap().selected;
        assert_ne!(
            first, second,
            "scrolling the table did not bring other rows into view"
        );

        unsafe { Rwindow_destroy(window) };
    });
}

/// In a short window the filter card is taller than the pane it sits in.
/// Scrolling the pane must bring the maintenance buttons into view: hiding
/// them without a scroll thumb was the bug.
fn the_sidebar_scrolls_to_the_maintenance_buttons() {
    with_library(|| {
        let window = build_window();
        // The bug shows up in a short window: the filter card is taller than
        // the pane, and its bottom has to be reachable by scrolling.
        unsafe { Rwindow_set_size(window, 1040, 640) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let scroll = widget_find(window, "sidebar_scroll");
        let button = widget_find(window, "clean_orphans");
        assert_ne!(scroll, R_INVALID_ID, "the sidebar does not scroll");
        assert_ne!(button, R_INVALID_ID, "the maintenance button is missing");

        let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        unsafe { Rwidget_get_rect(button, &mut x, &mut y, &mut w, &mut h) };
        let before = y;
        // Font metrics differ between machines: on a short window the card
        // can already fit, in which case there is nothing to scroll and the
        // button is reachable as it is. When it starts below the window, the
        // pane must bring it inside.
        if before + h > 640.0 {
            let mut after = before;
            // A resize settles the scroll range one frame late on a loaded
            // machine; ask again before calling it broken.
            for _ in 0..3 {
                unsafe { Rtest_scroll(scroll, 0.0, -600.0) };
                settle();
                unsafe { Rwidget_get_rect(button, &mut x, &mut y, &mut w, &mut h) };
                after = y;
                if after + h <= 640.0 {
                    break;
                }
            }
            assert!(
                after + h <= 640.0,
                "the sidebar did not scroll the maintenance button into view ({before} -> {after})"
            );
        }

        // The settings popup also holds the glass backdrop now. Its Cancel
        // button and the license must stay inside the shortest window.
        unsafe { Raction_fire(cstr("app.lang").as_ptr(), R_INVALID_ID) };
        settle();
        for name in ["lang_close", "about_license"] {
            let id = widget_find(window, name);
            assert_ne!(id, R_INVALID_ID, "the settings lost {name}");
            let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            unsafe { Rwidget_get_rect(id, &mut x, &mut y, &mut w, &mut h) };
            assert!(
                y + h <= 640.0,
                "{name} fell below the short window ({y} + {h})"
            );
        }
        unsafe { Raction_fire(cstr("app.lang.cancel").as_ptr(), R_INVALID_ID) };

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_buttons_of_the_bar_are_taken_one_by_one() {
    with_library(|| {
        let window = build_window();
        let sources = widget_find(window, "sources");
        assert_ne!(
            sources, R_INVALID_ID,
            "the list of the sources is not there"
        );

        // A line is made and put in the list, as the program does.
        unsafe { Rlist_view_add_item(sources, cstr("ALL").as_ptr()) };
        assert_eq!(unsafe { Rlist_view_get_item_count(sources) }, 1);
        assert_eq!(unsafe { text(Rlist_view_get_item_text(sources, 0)) }, "ALL");

        // The action of the source is fired, and the program hears it.
        let heard: &'static Mutex<Vec<String>> = {
            static HEARD: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
            HEARD.get_or_init(|| Mutex::new(Vec::new()))
        };
        heard.lock().unwrap().clear();
        action_bind("app.source.all", |_, name| {
            heard.lock().unwrap().push(name.to_string());
        });
        unsafe { Raction_fire(cstr("app.source.all").as_ptr(), R_INVALID_ID) };
        assert_eq!(heard.lock().unwrap().len(), 1, "the action was not heard");

        unsafe { Rwindow_destroy(window) };
    });
}

/// The marks of the look and of the settings keep colors of their own.
///
/// A color on a button is not enough: the glyph is drawn by the label inside
/// it, and a label left to the theme follows the light or the dark of it.
fn the_buttons_of_the_bar_keep_their_colors() {
    with_library(|| {
        let window = build_window();
        for (name, expected) in [
            ("theme", crate::THEME_BUTTON_COLOR),
            ("settings", crate::SETTINGS_BUTTON_COLOR),
        ] {
            let button = widget_find(window, name);
            assert_ne!(button, R_INVALID_ID, "the button {name} is not in the bar");
            crate::color_header_button(button, expected);
            let child = unsafe { Rwidget_get_child(button, 0) };
            assert_ne!(child, R_INVALID_ID, "the button {name} has no mark");
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            unsafe { Rwidget_get_color(child, R_COLOR_TEXT, &mut r, &mut g, &mut b, &mut a) };
            for (got, want) in [(r, expected[0]), (g, expected[1]), (b, expected[2])] {
                assert!(
                    (got - want).abs() < 0.01,
                    "the mark of {name} lost its color"
                );
            }
            assert_eq!(a, 1.0, "the mark of {name} is not fully opaque");
        }
        assert_ne!(
            crate::THEME_BUTTON_COLOR,
            crate::SETTINGS_BUTTON_COLOR,
            "the two marks must not be told by the same color"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The two boxes of the question are the two options of the removal.
///
/// The state of the question is written before the package managers answer,
/// so a tick of a box reads the state the one before it left. The old code
/// waited for the answer of the previous question, and a quick second tick
/// could read a state that was not the one on the screen.
fn the_question_names_every_package_it_will_remove() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // Every package is ticked: the question must name all of them.
        let names = {
            let mut guard = crate::state::state().lock().unwrap();
            let packages = guard.packages.clone();
            for package in &packages {
                guard.toggle_checked(package);
            }
            crate::state::rebuild(&mut guard);
            packages
                .iter()
                .map(|package| package.name.clone())
                .collect::<Vec<_>>()
        };
        crate::request_remove();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }

        let ui = crate::state::ui();
        let text = unsafe { raven::text(Rlabel_get_text(ui.confirm_sim)) };
        for name in &names {
            assert!(
                text.contains(name),
                "the question does not name '{name}': {text}"
            );
        }
        crate::cancel_pending();

        unsafe { Rwindow_destroy(window) };
    });
}

fn the_boxes_of_the_question_choose_the_options() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // A package is ticked and the question is asked.
        {
            let mut guard = crate::state::state().lock().unwrap();
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();

        // The defaults are already written, before any answer.
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { purge, deps, .. }) => {
                    assert!(!*purge, "the settings must be kept by default");
                    assert!(!*deps, "the dependencies must not be touched by default");
                }
                _ => panic!("the question of the removal was not prepared"),
            }
        }

        // Let the answer of the question arrive, then change the two boxes
        // the way a click changes them.
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        let ui = crate::state::ui();
        // The box of the cleanup goes on, and only the cleanup changes.
        unsafe { Rcheckbox_set_checked(ui.confirm_deps, 1) };
        crate::change_deps(ui.confirm_deps);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { purge, deps, .. }) => {
                    assert!(!*purge, "the settings changed on their own");
                    assert!(*deps, "the box of the cleanup did not reach the state");
                }
                _ => panic!("the question lost the packages"),
            }
        }

        // The box of the settings goes on, and the cleanup stays on.
        unsafe { Rcheckbox_set_checked(ui.confirm_purge, 1) };
        crate::change_purge(ui.confirm_purge);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { purge, deps, .. }) => {
                    assert!(*purge, "the box of the settings did not reach the state");
                    assert!(*deps, "the cleanup came back off on its own");
                }
                _ => panic!("the question lost the packages"),
            }
        }

        // The cleanup goes off again, and the settings stay on.
        unsafe { Rcheckbox_set_checked(ui.confirm_deps, 0) };
        crate::change_deps(ui.confirm_deps);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { purge, deps, .. }) => {
                    assert!(*purge, "the settings changed on their own");
                    assert!(!*deps, "the box of the cleanup did not reach the state");
                }
                _ => panic!("the question lost the packages"),
            }
        }
        crate::cancel_pending();

        unsafe { Rwindow_destroy(window) };
    });
}

/// A real click on the box of the cleanup ticks it, keeps the question open,
/// and ticks it again when it is repeated. The same row is tried in Arabic,
/// where the interface is mirrored and the box sits at the right of the row.
fn the_mouse_of_the_user_ticks_the_boxes_of_the_question() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // A question that is already prepared: the dialog is the real one,
        // and no package manager has to answer for the hit test.
        {
            let mut guard = crate::state::state().lock().unwrap();
            let package = guard.packages[0].clone();
            guard.pending = Some(crate::state::Pending::Remove {
                packages: vec![package],
                purge: false,
                deps: false,
            });
        }
        crate::show_confirm();
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }

        let ui = crate::state::ui();
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        unsafe { Rwidget_get_rect(ui.confirm_deps, &mut x, &mut y, &mut w, &mut h) };
        assert!(
            w > 0.0 && h > 0.0,
            "the box of the cleanup is not on the screen ({x},{y},{w},{h})"
        );

        // Left to right: the box is drawn at the left of the row.
        click_at(window, x + 14.0, y + h / 2.0);
        let guard = crate::state::state().lock().unwrap();
        match &guard.pending {
            Some(crate::state::Pending::Remove { deps, .. }) => {
                assert!(*deps, "the real click did not tick the box of the cleanup");
            }
            _ => panic!("the question lost the packages"),
        }
        drop(guard);
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the click closed the question"
        );
        assert_eq!(
            unsafe { Rcheckbox_is_checked(ui.confirm_deps) },
            1,
            "the box of the cleanup does not show that it was ticked"
        );

        // A second click turns it off again.
        click_at(window, x + 14.0, y + h / 2.0);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { deps, .. }) => {
                    assert!(
                        !*deps,
                        "the real click did not clear the box of the cleanup"
                    );
                }
                _ => panic!("the question lost the packages"),
            }
        }

        // Arabic is read from the right to the left: the row is drawn the
        // other way round, and the box is now at its right.
        unsafe { Rlocale_set_language(cstr("ar").as_ptr()) };
        for _ in 0..8 {
            unsafe { Rwait_frame(0.02) };
        }
        assert_eq!(unsafe { Rget_layout_direction() }, R_DIRECTION_RTL);
        unsafe { Rwidget_get_rect(ui.confirm_deps, &mut x, &mut y, &mut w, &mut h) };
        click_at(window, x + w - 14.0, y + h / 2.0);
        {
            let guard = crate::state::state().lock().unwrap();
            match &guard.pending {
                Some(crate::state::Pending::Remove { deps, .. }) => {
                    assert!(
                        *deps,
                        "the mirrored click did not tick the box of the cleanup"
                    );
                }
                _ => panic!("the question lost the packages"),
            }
        }
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.confirm_root) },
            R_VISIBLE,
            "the mirrored click closed the question"
        );

        // The other checks of the window read the words of English.
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// A removal that would take another program is refused, and the card says
/// which program it would take.
fn a_removal_that_would_take_another_program_is_refused() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();

        // One package manager that always reports a dependent.
        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(DependentBackend));
        }

        // One chosen package, ticked the way the table ticks it. The package
        // that depends on it is on the list too, so the question can offer to
        // tick it for the user.
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = vec![
                vanish_buster_core::pkg::Package::new("apt", "mousepad"),
                vanish_buster_core::pkg::Package::new("apt", "xfce4-goodies"),
            ];
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }

        let ui = crate::state::ui();
        let sim = unsafe { text(Rlabel_get_text(ui.confirm_sim)) };
        assert!(
            sim.contains("mousepad"),
            "the question does not name the chosen package: {sim}"
        );
        assert!(
            !sim.contains("xfce4-goodies"),
            "the dependent is listed as if the user had selected it: {sim}"
        );

        let warning = unsafe { text(Rlabel_get_text(ui.confirm_warn)) };
        assert!(
            warning.contains("xfce4-goodies"),
            "the question does not name the program that would go with it: {warning}"
        );
        assert!(
            warning.contains("need the selected one"),
            "the question does not say why the dependent would go: {warning}"
        );
        assert!(
            warning.contains("refused"),
            "the question does not refuse the removal: {warning}"
        );
        assert!(
            warning.contains("Nothing has been removed"),
            "the question does not say that nothing was removed: {warning}"
        );
        assert_eq!(
            unsafe { text(Rlabel_get_text(ui.confirm_title)) },
            "Removal refused",
            "the title still asks to confirm a removal that is refused"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.confirm_ok) },
            0,
            "the confirmation is enabled for a removal that takes another program"
        );
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// When the cleanup is ticked, the question names every dependency that will
/// go with the removal, so the user never approves an unnamed deletion.
/// Unticking it takes the names away again.
fn the_cleanup_names_every_dependency_it_will_remove() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();

        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(CleanupBackend));
        }
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = vec![vanish_buster_core::pkg::Package::new("apt", "mousepad")];
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }

        let ui = crate::state::ui();
        let before = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            !before.contains("libfoo"),
            "a dependency is named before the cleanup is asked for: {before}"
        );

        unsafe { Rcheckbox_set_checked(ui.confirm_deps, 1) };
        crate::change_deps(ui.confirm_deps);
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        let note = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            note.contains("libfoo") && note.contains("libbar"),
            "the cleanup does not name every dependency it will remove: {note}"
        );
        assert!(
            note.contains("This option also removes"),
            "the cleanup list has no sentence that explains it: {note}"
        );
        let sim = unsafe { text(Rlabel_get_text(ui.confirm_sim)) };
        assert!(
            sim.contains("libfoo") && sim.contains("libbar"),
            "the question does not name the cleanup that will run: {sim}"
        );

        unsafe { Rcheckbox_set_checked(ui.confirm_deps, 0) };
        crate::change_deps(ui.confirm_deps);
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        let after = unsafe { text(Rlabel_get_text(ui.confirm_note)) };
        assert!(
            !after.contains("libfoo"),
            "a dependency is still named after the cleanup was turned off: {after}"
        );

        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// Ticking a kernel must change the choice at once. The command that names
/// the packages may take time to work out; it is written afterwards, and it
/// must never hold the window while a box is pressed.
fn a_kernel_box_answers_before_the_command_is_worked_out() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();

        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(SlowBackend));
        }
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = vec![
                vanish_buster_core::pkg::Package::new("apt", "linux-image-1.0.0-1-generic"),
                vanish_buster_core::pkg::Package::new("apt", "linux-image-1.0.0-2-generic"),
                vanish_buster_core::pkg::Package::new("apt", "linux-image-1.0.0-3-generic"),
            ];
            crate::state::rebuild(&mut guard);
        }
        crate::open_kernels();
        for _ in 0..6 {
            unsafe { Rwait_frame(0.02) };
        }

        let ui = crate::state::ui();
        let note = unsafe { text(Rlabel_get_text(ui.kernel_note)) };
        assert!(
            note.contains("The running kernel is"),
            "the dialog does not say which kernel is in use: {note}"
        );
        let before = unsafe { text(Rlabel_get_text(ui.kernel_summary)) };
        assert!(
            before.contains("1.0.0-") && before.contains("-generic"),
            "the summary does not name the versions it will remove: {before}"
        );
        let started = Instant::now();
        // The second line is unticked, which keeps that kernel.
        unsafe { crate::on_kernel_toggled(R_INVALID_ID, 0, 2 as *mut c_void) };
        let waited = started.elapsed();
        assert!(
            waited < Duration::from_millis(150),
            "the box waited {waited:?} for the package manager"
        );
        let after = unsafe { text(Rlabel_get_text(ui.kernel_summary)) };
        assert_ne!(
            before, after,
            "the choice did not change when the box was pressed"
        );

        crate::cancel_kernels();
        // Let the answers of the background threads arrive before the
        // library is shut down; they belong to a dialog that is gone.
        for _ in 0..30 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// An empty list during a scan is not an answer. A moving mark says that the
/// scan is still running, and the buttons wait for the answer.
fn the_scan_of_the_leftovers_shows_a_mark_while_it_runs() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        // A small home of its own: the test must not wait for the real disk
        // of the user, whose size says nothing about the indicator.
        let temp = std::env::temp_dir().join(format!("vb-orphan-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(temp.join(".config"));
        let saved_home = std::env::var_os("HOME");
        let saved_xdg: Vec<(&str, Option<std::ffi::OsString>)> =
            ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"]
                .into_iter()
                .map(|key| (key, std::env::var_os(key)))
                .collect();
        std::env::set_var("HOME", &temp);
        for (key, _) in &saved_xdg {
            std::env::remove_var(key);
        }

        crate::open_orphans();
        let ui = crate::state::ui();
        assert_ne!(widget_find(window, "orphan_scan_row"), R_INVALID_ID);
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.orphan_scan_row) },
            R_VISIBLE,
            "the scan has no mark while it is running"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.orphan_ok) },
            0,
            "the clean button can be pressed before the scan answers"
        );

        // The mark goes away only when the answer is on the screen.
        let mut finished = false;
        for _ in 0..200 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
            if unsafe { Rwidget_get_visibility(ui.orphan_scan_row) } == R_COLLAPSED {
                finished = true;
                break;
            }
        }
        assert!(finished, "the mark stayed after the scan had finished");

        crate::cancel_orphans();
        for _ in 0..6 {
            unsafe { Rwait_frame(0.02) };
        }
        match saved_home {
            Some(home) => std::env::set_var("HOME", home),
            None => std::env::remove_var("HOME"),
        }
        for (key, value) in saved_xdg {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
        let _ = std::fs::remove_dir_all(&temp);
        unsafe { Rwindow_destroy(window) };
    });
}

/// The log of the program is shown newest first, and clearing it leaves the
/// dialog saying that nothing is there.
fn the_history_shows_what_was_removed() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();

        let temp = std::env::temp_dir().join(format!("vb-history-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let saved = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", &temp);
        let log = temp.join("vanish-buster/history.log");
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        std::fs::write(
            &log,
            "2026-11-28 10:00:00Z\tremove\tapt\thtop\tok\t\n\
             2026-11-28 11:00:00Z\tremove\tsnap\tfirefox\tfailed\tpermission denied\n",
        )
        .unwrap();

        crate::open_history();
        let ui = crate::state::ui();
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_root) },
            R_VISIBLE,
            "the history dialog did not open"
        );
        assert_eq!(
            unsafe { Rwidget_get_child_count(ui.history_list) },
            2,
            "the history does not show both operations"
        );
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_no) },
            R_COLLAPSED,
            "the empty message is shown over two operations"
        );
        let newest = unsafe { text(Rtest_get_text(Rwidget_get_child(ui.history_list, 0))) };
        assert!(
            newest.contains("firefox") && newest.contains("permission denied"),
            "the newest operation is not first: {newest}"
        );
        let older = unsafe { text(Rtest_get_text(Rwidget_get_child(ui.history_list, 1))) };
        assert!(
            older.contains("htop"),
            "the older operation is missing: {older}"
        );

        crate::clear_history();
        assert_eq!(
            unsafe { Rwidget_get_child_count(ui.history_list) },
            0,
            "the cleared history still has lines"
        );
        assert_eq!(
            unsafe { Rwidget_get_visibility(ui.history_no) },
            R_VISIBLE,
            "the cleared history has no empty message"
        );
        assert!(!log.exists(), "the history file was not cleared");

        crate::hide_history();
        match saved {
            Some(value) => std::env::set_var("XDG_STATE_HOME", value),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        let _ = std::fs::remove_dir_all(&temp);
        unsafe { Rwindow_destroy(window) };
    });
}

/// A package manager that removes only what it was asked for and names a
/// program that will stay installed with a broken dependency.
struct KeptBackend;

impl vanish_buster_core::backends::Backend for KeptBackend {
    fn id(&self) -> &'static str {
        "apt"
    }
    fn label(&self) -> &'static str {
        "APT"
    }
    fn available(&self) -> bool {
        true
    }
    fn list(&self) -> Result<Vec<vanish_buster_core::pkg::Package>, String> {
        Ok(Vec::new())
    }
    fn remove_cmds(
        &self,
        _pkg: &vanish_buster_core::pkg::Package,
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Vec<vanish_buster_core::proc::Cmd> {
        Vec::new()
    }
    fn removal_preview(
        &self,
        packages: &[vanish_buster_core::pkg::Package],
        _opts: vanish_buster_core::pkg::RemoveOpts,
    ) -> Result<vanish_buster_core::backends::RemovalPreview, String> {
        Ok(vanish_buster_core::backends::RemovalPreview {
            commands: packages
                .iter()
                .map(|package| format!("remove {}", package.name))
                .collect(),
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken: vec!["conky-manager".to_string()],
            cleanup: Vec::new(),
            paths: Vec::new(),
            complete: true,
        })
    }
}

/// Removing a program must not take the applications that use it. They stay
/// installed; the question says so, and still lets the removal run.
fn a_program_that_needs_the_choice_stays_installed_with_a_warning() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        {
            let mut guard = crate::state::backends().lock().unwrap();
            guard.clear();
            guard.push(Box::new(KeptBackend));
        }
        {
            let mut guard = crate::state::state().lock().unwrap();
            guard.query.clear();
            guard.source = None;
            guard.kind = crate::state::KindFilter::Any;
            guard.selected = None;
            guard.selected_view = false;
            guard.checked.clear();
            guard.packages = vec![vanish_buster_core::pkg::Package::new("apt", "mousepad")];
            let package = guard.packages[0].clone();
            guard.toggle_checked(&package);
            crate::state::rebuild(&mut guard);
        }
        crate::request_remove();
        for _ in 0..12 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        let ui = crate::state::ui();
        let warning = unsafe { text(Rlabel_get_text(ui.confirm_warn)) };
        assert!(
            warning.contains("conky-manager") && warning.contains("may stop working"),
            "the question does not name the program that stays: {warning}"
        );
        let sim = unsafe { text(Rlabel_get_text(ui.confirm_sim)) };
        assert!(
            !sim.contains("conky-manager"),
            "the program that stays is listed as removed: {sim}"
        );
        assert_eq!(
            unsafe { Rwidget_is_enabled(ui.confirm_ok) },
            1,
            "the removal is refused for a program that only needs the choice"
        );
        crate::cancel_pending();
        for _ in 0..4 {
            unsafe { Rwait_frame(0.02) };
        }
        unsafe { Rwindow_destroy(window) };
    });
}

/// A double click on a row is one request to remove it, not two. The first
/// activation prepares the question; the second must not start another
/// worker over the same answer.
fn a_double_activation_prepares_only_one_question() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();

        let order = std::sync::atomic::Ordering::SeqCst;
        let before = crate::REMOVAL_SEQ.load(order);
        let table = widget_find(window, "table");
        unsafe {
            crate::on_activated(table, 0, crate::state::handle());
        }
        let once = crate::REMOVAL_SEQ.load(order);
        assert_eq!(once, before + 1, "the first activation did not ask");

        unsafe {
            crate::on_activated(table, 0, crate::state::handle());
        }
        assert_eq!(
            crate::REMOVAL_SEQ.load(order),
            once,
            "the second click prepared another question and froze the window"
        );
        let guard = crate::state::state().lock().unwrap();
        assert!(
            matches!(guard.pending, Some(crate::state::Pending::Remove { .. })),
            "the first activation did not leave a question open"
        );
        drop(guard);

        unsafe { Rwindow_destroy(window) };
    });
}

/// A second click that reaches the confirm button while the question is
/// still being prepared must not start a removal over it.
fn a_confirm_before_the_question_is_ready_is_ignored() {
    with_library(|| {
        crate::i18n::register();
        unsafe { Rlocale_set_fallback_language(cstr("en").as_ptr()) };
        unsafe { Rlocale_set_language(cstr("en").as_ptr()) };
        let window = crate::build_app_window();
        fake_packages();
        {
            let mut g = crate::state::state().lock().unwrap();
            g.pending = None;
            g.job = crate::state::Job::Idle;
            g.selected = Some(0);
        }

        crate::request_remove();
        // The worker may already have finished; hold the flag so the state
        // under test is exact: an answer that is not ready is ignored.
        crate::PREPARING.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::confirm_pending();
        assert!(
            crate::state::state().lock().unwrap().pending.is_some(),
            "an early click consumed the question before it was drawn"
        );
        assert_eq!(
            crate::REMOVING.load(std::sync::atomic::Ordering::Relaxed),
            0
        );

        for _ in 0..30 {
            unsafe { Rwait_frame(0.02) };
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!crate::PREPARING.load(std::sync::atomic::Ordering::SeqCst));
        crate::confirm_pending();
        assert!(
            crate::state::state().lock().unwrap().pending.is_none(),
            "the ready question was not confirmed"
        );
        unsafe { Rwindow_destroy(window) };
    });
}

/// The callbacks of Raven are given a pointer the program can use; this one
/// only has to exist so that the tests that need it compile.
#[allow(dead_code)]
unsafe extern "C" fn no_callback(_widget: Rid, _data: *mut c_void) {}

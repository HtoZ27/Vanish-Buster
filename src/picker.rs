//! Interactive package picker.
//!
//! Arrow-key navigation with incremental filtering, implemented directly on
//! top of the terminal driver so the program stays dependency free.

use std::io::{IsTerminal, Write};

use crate::pkg::Package;
use crate::term::{Key, Keys, RawMode};
use crate::ui;

/// Result of the interactive selection.
pub enum Selection {
    /// The user picked this package. Boxed: a package is far larger than
    /// the other variant, and a selection usually ends in `Cancelled`.
    Picked(Box<Package>),
    /// The user cancelled.
    Cancelled,
}

/// Run the interactive picker over the given packages.
pub fn pick(packages: &[Package]) -> Selection {
    if packages.is_empty() {
        return Selection::Cancelled;
    }
    if !std::io::stdin().is_terminal() {
        return pick_by_number(packages);
    }

    let Some(_raw) = RawMode::enable() else {
        return pick_by_number(packages);
    };

    let mut keys = Keys::new();
    let mut query = String::new();
    let mut selected = 0usize;
    let mut offset = 0usize;
    let mut printed = 0usize;

    loop {
        let matches: Vec<&Package> = filter(packages, &query);
        if matches.is_empty() {
            query.clear();
            selected = 0;
            offset = 0;
            continue;
        }
        if selected >= matches.len() {
            selected = matches.len() - 1;
        }

        let height = terminal_height().saturating_sub(8).clamp(5, 20);
        if selected < offset {
            offset = selected;
        } else if selected >= offset + height {
            offset = selected + 1 - height;
        }

        let screen = render(&matches, selected, &query, offset, height, packages.len());
        redraw(&mut printed, &screen);

        match keys.read_key() {
            Key::Up => selected = selected.saturating_sub(1),
            Key::Down => selected = (selected + 1).min(matches.len() - 1),
            Key::PageUp => selected = selected.saturating_sub(height),
            Key::PageDown => selected = (selected + height).min(matches.len() - 1),
            Key::Home => selected = 0,
            Key::End => selected = matches.len() - 1,
            Key::Enter => {
                clear(printed);
                return Selection::Picked(Box::new(matches[selected].clone()));
            }
            Key::Esc | Key::CtrlC | Key::CtrlD => {
                clear(printed);
                return Selection::Cancelled;
            }
            Key::Backspace => {
                query.pop();
                selected = 0;
                offset = 0;
            }
            Key::CtrlU => {
                query.clear();
                selected = 0;
                offset = 0;
            }
            Key::Char(c) => {
                query.push(c);
                selected = 0;
                offset = 0;
            }
            _ => {}
        }
    }
}

/// Filter packages by a case-insensitive substring query.
pub fn filter<'a>(packages: &'a [Package], query: &str) -> Vec<&'a Package> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return packages.iter().collect();
    }
    packages
        .iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&q)
                || p.display.to_lowercase().contains(&q)
                || p.removal_spec().to_lowercase().contains(&q)
                || p.description.to_lowercase().contains(&q)
                || p.backend.to_lowercase().contains(&q)
        })
        .collect()
}

/// Build the screen contents for one frame.
fn render(
    matches: &[&Package],
    selected: usize,
    query: &str,
    offset: usize,
    height: usize,
    total: usize,
) -> String {
    let mut out = String::new();
    let title = ui::tr("Select a package to remove", "اختر حزمة لإزالتها");
    out.push_str(&format!(
        "  {}  {}\n",
        ui::bold_cyan(title),
        ui::dim(&format!("({}/{})", matches.len(), total))
    ));
    out.push_str(&format!("  {} {}\n", ui::dim("search:"), query));

    let end = (offset + height).min(matches.len());
    let width = terminal_width().saturating_sub(4).max(40);

    if matches.is_empty() {
        out.push_str(&format!("  {}\n", ui::dim("no matches")));
    }

    for (i, pkg) in matches
        .iter()
        .enumerate()
        .skip(offset)
        .take(end.saturating_sub(offset))
    {
        let marker = if i == selected { "▸" } else { " " };
        // The display name tells the architectures and the versions apart.
        let name = ui::pad_right(&ui::truncate(&pkg.display, 32), 32);
        let version = ui::pad_right(&ui::truncate(&pkg.version, 18), 18);
        let size = ui::pad_right(&ui::human_size(pkg.size_kb), 10);
        let backend = ui::pad_right(pkg.backend, 9);
        let desc = ui::truncate(&pkg.description, width.saturating_sub(74).max(10));
        let line = format!("{marker} {name} {version} {size} {backend} {desc}");
        if i == selected {
            out.push_str(&format!("  {}\n", ui::bold_cyan(&line)));
        } else {
            out.push_str(&format!("  {}\n", ui::dim(&line)));
        }
    }

    if matches.len() > height {
        out.push_str(&format!(
            "  {}\n",
            ui::dim(&format!(
                "showing {}-{} of {}",
                offset + 1,
                end,
                matches.len()
            ))
        ));
    }

    let hint = ui::tr(
        "↑↓ move · type to filter · Enter select · Esc cancel",
        "↑↓ تنقّل · اكتب للتصفية · Enter للاختيار · Esc إلغاء",
    );
    out.push_str(&format!("  {}\n", ui::dim(hint)));
    out
}

/// Print a frame, reusing the lines of the previous one.
fn redraw(printed: &mut usize, screen: &str) {
    let mut out = std::io::stdout();
    if *printed > 0 {
        let _ = write!(out, "\x1b[{}A", *printed);
    }
    let _ = write!(out, "{screen}");
    let _ = out.flush();
    *printed = screen.lines().count();
}

/// Erase the picker from the screen.
fn clear(printed: usize) {
    let mut out = std::io::stdout();
    if printed > 0 {
        let _ = write!(out, "\x1b[{}A", printed);
    }
    let _ = write!(out, "\x1b[J");
    let _ = out.flush();
}

/// Fallback selection for a non-interactive stdin.
fn pick_by_number(packages: &[Package]) -> Selection {
    println!("{}", ui::bold_cyan(ui::tr("Select a package", "اختر حزمة")));
    for (i, pkg) in packages.iter().enumerate().take(50) {
        println!(
            "  {:>3}. {:<32} {}",
            i + 1,
            ui::truncate(&pkg.display, 32),
            ui::dim(&pkg.description)
        );
    }
    if packages.len() > 50 {
        println!("  {}", ui::dim("… (use --all to see more)"));
    }
    print!("{} ", ui::tr("Number:", "رقم:"));
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return Selection::Cancelled;
    }
    let choice: usize = match line.trim().parse() {
        Ok(n) => n,
        Err(_) => return Selection::Cancelled,
    };
    if choice == 0 || choice > packages.len() {
        return Selection::Cancelled;
    }
    Selection::Picked(Box::new(packages[choice - 1].clone()))
}

/// Terminal height in rows, defaulting to 24.
pub fn terminal_height() -> usize {
    std::env::var("LINES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24)
}

/// Terminal width in columns, defaulting to 80.
pub fn terminal_width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(80)
}

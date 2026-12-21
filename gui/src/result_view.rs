//! The card that reports what an operation did, package by package.
//!
//! A removal of several programs can remove some and fail on others. The
//! status bar has one line and can only say one of those things, so the
//! operation ends on a card: every chosen package with its own result, the
//! time it took, the size it freed and the paths it moved. Failed packages
//! can be ticked again from here, and the whole report can be copied.

use std::sync::{Mutex, OnceLock};

use raven::*;
use vanish_buster_core::pkg::Package;
use vanish_buster_core::ui::human_size;

use crate::{bidi, i18n, state};

/// How one chosen package ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutcomeKind {
    /// The package manager removed it and the verification agreed.
    Removed,
    /// Its command ran and failed, or the removal could not be confirmed.
    Failed,
    /// The operation stopped before this package was started.
    NotStarted,
}

/// One line of the report.
#[derive(Clone)]
pub struct Outcome {
    /// The name shown to the user.
    pub label: String,
    /// How it ended.
    pub kind: OutcomeKind,
    /// Why it failed, when it did.
    pub detail: String,
}

impl Outcome {
    /// A package that was removed.
    #[cfg(test)]
    pub fn removed(label: impl Into<String>) -> Outcome {
        Outcome {
            label: label.into(),
            kind: OutcomeKind::Removed,
            detail: String::new(),
        }
    }

    /// A package whose removal failed, with the reason.
    #[cfg(test)]
    pub fn failed(label: impl Into<String>, detail: impl Into<String>) -> Outcome {
        Outcome {
            label: label.into(),
            kind: OutcomeKind::Failed,
            detail: detail.into(),
        }
    }

    /// A package the operation never reached.
    pub fn not_started(label: impl Into<String>) -> Outcome {
        Outcome {
            label: label.into(),
            kind: OutcomeKind::NotStarted,
            detail: String::new(),
        }
    }
}

/// Change the outcome of one package that was first recorded as not
/// started. Labels in one report are package labels, distinct unless two
/// installations share the name the user sees.
pub fn mark(outcomes: &mut [Outcome], label: &str, kind: OutcomeKind, detail: &str) {
    if let Some(outcome) = outcomes
        .iter_mut()
        .find(|outcome| outcome.label == label && outcome.kind == OutcomeKind::NotStarted)
    {
        outcome.kind = kind;
        outcome.detail = detail.to_string();
    }
}

/// What an operation did, ready to render.
#[derive(Clone)]
pub struct Report {
    /// One outcome per chosen package (or folder), in choice order.
    pub outcomes: Vec<Outcome>,
    /// The timing line of the run, already in words.
    pub duration: String,
    /// The size the removed packages are expected to free, in KiB.
    pub freed_kb: u64,
    /// The paths the operation moved to the trash, for a cleanup.
    pub moved: Vec<String>,
    /// The failed packages, kept whole so Retry can tick them again.
    pub retry: Vec<Package>,
}

impl Report {
    /// A report with only the outcomes.
    pub fn new(outcomes: Vec<Outcome>) -> Report {
        Report {
            outcomes,
            duration: String::new(),
            freed_kb: 0,
            moved: Vec::new(),
            retry: Vec::new(),
        }
    }

    /// The failed packages, for the Retry button.
    fn failed(&self) -> Vec<&Package> {
        self.retry
            .iter()
            .filter(|package| {
                self.outcomes.iter().any(|outcome| {
                    outcome.kind == OutcomeKind::Failed && outcome.label == package.label()
                })
            })
            .collect()
    }
}

/// The text of the report, in the language of the moment.
fn render(report: &Report) -> String {
    let removed = report
        .outcomes
        .iter()
        .filter(|outcome| outcome.kind == OutcomeKind::Removed)
        .count();
    let failed = report
        .outcomes
        .iter()
        .filter(|outcome| outcome.kind == OutcomeKind::Failed)
        .count();
    let skipped = report
        .outcomes
        .iter()
        .filter(|outcome| outcome.kind == OutcomeKind::NotStarted)
        .count();
    let mut lines = vec![i18n::get("result.summary")
        .replace("{ok}", &removed.to_string())
        .replace("{failed}", &failed.to_string())
        .replace("{skipped}", &skipped.to_string())];
    if report.freed_kb > 0 {
        lines.push(format!(
            "{}: {}",
            i18n::get("confirm.frees.label"),
            human_size(report.freed_kb)
        ));
    }
    if !report.duration.is_empty() {
        lines.push(report.duration.clone());
    }
    lines.push(String::new());
    for outcome in &report.outcomes {
        let word = match outcome.kind {
            OutcomeKind::Removed => i18n::get("result.ok"),
            OutcomeKind::Failed => i18n::get("result.failed"),
            OutcomeKind::NotStarted => i18n::get("result.not_started"),
        };
        let mark = match outcome.kind {
            OutcomeKind::Removed => "\u{2713}",
            OutcomeKind::Failed => "\u{2717}",
            OutcomeKind::NotStarted => "\u{25CB}",
        };
        let mut line = format!("{mark} {} \u{2014} {word}", bidi::ltr(&outcome.label));
        if !outcome.detail.is_empty() {
            line.push_str(&format!(": {}", outcome.detail));
        }
        lines.push(line);
    }
    if !report.moved.is_empty() {
        lines.push(String::new());
        lines.push(i18n::get("confirm.data.list").to_string());
        for path in &report.moved {
            lines.push(format!("  \u{2022} {}", bidi::ltr(path)));
        }
    }
    lines.join("\n")
}

/// The report on screen and its rendered text, for Copy.
fn stored() -> &'static Mutex<(Report, String)> {
    static STORED: OnceLock<Mutex<(Report, String)>> = OnceLock::new();
    STORED.get_or_init(|| Mutex::new((Report::new(Vec::new()), String::new())))
}

/// Show the report and give the keyboard to the card.
pub(crate) fn show(report: Report) {
    crate::scrim::clear();
    let text = render(&report);
    let retryable = !report.failed().is_empty();
    *stored().lock().unwrap() = (report, text.clone());
    let ui = state::ui();
    state::set_text(ui.result_body, &text);
    unsafe {
        Rwidget_set_visibility(
            ui.result_retry,
            if retryable { R_VISIBLE } else { R_COLLAPSED },
        );
        Rwidget_set_visibility(ui.result_root, R_VISIBLE);
        Rwidget_focus(ui.result_close);
    }
}

/// Put the card away.
pub(crate) fn hide() {
    crate::scrim::clear();
    unsafe { Rwidget_set_visibility(state::ui().result_root, R_COLLAPSED) };
}

/// Copy the report as it is written on the card.
pub(crate) fn copy() {
    let text = stored().lock().unwrap().1.clone();
    if !text.is_empty() {
        let value = cstr(&text);
        unsafe { Rclipboard_set_text(value.as_ptr()) };
    }
}

/// Tick the failed packages again and put the card away.
pub(crate) fn retry() {
    let retry = stored()
        .lock()
        .unwrap()
        .0
        .failed()
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    hide();
    {
        let mut guard = state::state().lock().unwrap();
        let keys: std::collections::HashSet<String> = retry.iter().map(|p| p.identity()).collect();
        guard.checked = guard
            .packages
            .iter()
            .filter(|package| keys.contains(&package.identity()))
            .map(|package| package.identity())
            .collect();
    }
    crate::refresh_table();
    crate::refresh_details();
    crate::refresh_sources();
}

/// Open the history over the report.
pub(crate) fn open_history() {
    hide();
    crate::open_history();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Report {
        let mut report = Report::new(vec![
            Outcome::removed("alpha"),
            Outcome::failed("beta", "the database is locked"),
            Outcome::not_started("gamma"),
        ]);
        report.duration = "total 2.0s".to_string();
        report.freed_kb = 2048;
        report
    }

    #[test]
    fn the_report_counts_each_outcome_once() {
        let text = render(&sample());
        let summary = i18n::get("result.summary")
            .replace("{ok}", "1")
            .replace("{failed}", "1")
            .replace("{skipped}", "1");
        assert!(text.contains(&summary), "{text}");
        assert!(text.contains("alpha"), "{text}");
        assert!(text.contains("the database is locked"), "{text}");
        assert!(text.contains("gamma"), "{text}");
        assert!(text.contains("2.0s"), "{text}");
    }

    #[test]
    fn a_moved_path_is_isolated_for_a_right_to_left_language() {
        let mut report = sample();
        report.moved.push("/home/u/.config/beta".to_string());
        let text = render(&report);
        assert!(
            text.contains("\u{2066}/home/u/.config/beta\u{2069}"),
            "{text}"
        );
    }
}

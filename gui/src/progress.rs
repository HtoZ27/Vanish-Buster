//! The steps of a removal and their timing.
//!
//! A package manager says what it is doing line by line: it reads the lists,
//! builds the tree of the dependencies, says what it will remove, removes it,
//! then cleans up. Each of those lines is one step further, and the time it
//! took is measured so that the interface can show where the time went.
//!
//! Everything here is pure: no window, no thread, nothing from the engine.
//! The tests below drive it with the lines the package managers print.

use std::time::{Duration, Instant};

/// Which step a line of the package manager belongs to: how far the removal
/// has got, and the key of the name of the step.
pub fn phase_of(line: &str) -> Option<(f32, &'static str)> {
    let low = line.to_ascii_lowercase();
    let has = |needle: &str| low.contains(needle);
    if has("processing triggers") || has("running hooks") || has("cleaning up") {
        return Some((0.92, "progress.clean"));
    }
    if has("removing ") || has("erasing") || has("deleting") || has("uninstalling") {
        return Some((0.70, "progress.remove"));
    }
    if has("will be removed") || has("to remove") || has("following package") {
        return Some((0.45, "progress.select"));
    }
    if has("reading package lists")
        || has("building dependency tree")
        || has("reading state information")
    {
        return Some((0.25, "progress.resolve"));
    }
    if has("checking") || has("resolving") || has("looking for") {
        return Some((0.15, "progress.check"));
    }
    None
}

/// A duration as the interface shows it: the seconds under a minute.
pub fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();
    if seconds < 60.0 {
        format!("{seconds:.1}s")
    } else {
        let minutes = seconds as u64 / 60;
        let rest = seconds as u64 % 60;
        format!("{minutes}:{rest:02}")
    }
}

/// The steps of one removal, with the time each one took.
#[derive(Debug)]
pub struct Run {
    /// When the removal began.
    started: Instant,
    /// When the step being run began.
    step_started: Instant,
    /// The steps already finished: the key of the name and how long they took.
    done: Vec<(&'static str, Duration)>,
    /// The step running now.
    running: Option<&'static str>,
    /// How far the removal is, as a fraction of 1.
    pub fraction: f32,
}

impl Run {
    /// A new run.
    pub fn new() -> Self {
        let now = Instant::now();
        Run {
            started: now,
            step_started: now,
            done: Vec::new(),
            running: None,
            fraction: 0.0,
        }
    }

    /// A run of a test, with the time it begins at.
    #[cfg(test)]
    pub fn at(started: Instant) -> Self {
        Run {
            started,
            step_started: started,
            done: Vec::new(),
            running: None,
            fraction: 0.0,
        }
    }

    /// The time the run has been going on.
    pub fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started)
    }

    /// A new step begins: the step that just finished is measured.
    ///
    /// A step never goes back: a package manager may print the same line
    /// twice, and the progress of the interface only goes forward.
    pub fn step(&mut self, now: Instant, key: &'static str, fraction: f32) {
        if fraction <= self.fraction {
            return;
        }
        if let Some(finished) = self.running {
            self.done
                .push((finished, now.saturating_duration_since(self.step_started)));
        }
        self.running = Some(key);
        self.step_started = now;
        self.fraction = fraction;
    }

    /// The steps already done, the one running, and the whole time.
    ///
    /// `name` turns the key of a step into the text of the language: the
    /// status bar must not show the keys themselves.
    pub fn summary<F>(&self, now: Instant, name: F) -> String
    where
        F: Fn(&'static str) -> &'static str,
    {
        let mut parts: Vec<String> = self
            .done
            .iter()
            .map(|(key, duration)| format!("{} {}", name(key), format_duration(*duration)))
            .collect();
        if let Some(running) = self.running {
            parts.push(format!(
                "{} {}",
                name(running),
                format_duration(now.saturating_duration_since(self.step_started))
            ));
        }
        if parts.is_empty() {
            return format_duration(self.elapsed(now));
        }
        format!(
            "{} (total {})",
            parts.join(" · "),
            format_duration(self.elapsed(now))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines apt prints when it removes a package, in order.
    const APT: &[&str] = &[
        "Reading package lists... Done",
        "Building dependency tree... Done",
        "Reading state information... Done",
        "The following packages will be REMOVED:",
        "  7zip*",
        "Removing 7zip (23.01+dfsg-11) ...",
        "Processing triggers for man-db (2.12.1-2) ...",
    ];

    #[test]
    fn apt_is_followed_step_by_step() {
        let steps: Vec<(f32, &str)> = APT.iter().filter_map(|line| phase_of(line)).collect();
        assert_eq!(
            steps,
            vec![
                (0.25, "progress.resolve"),
                (0.25, "progress.resolve"),
                (0.25, "progress.resolve"),
                (0.45, "progress.select"),
                (0.70, "progress.remove"),
                (0.92, "progress.clean"),
            ]
        );
    }

    #[test]
    fn a_step_never_goes_back() {
        let steps: Vec<(f32, &str)> = APT.iter().filter_map(|line| phase_of(line)).collect();
        for pair in steps.windows(2) {
            assert!(pair[0].0 <= pair[1].0, "{:?} goes back", pair[0]);
        }
    }

    #[test]
    fn flatpak_and_snap_are_understood() {
        assert_eq!(
            phase_of("Checking for updates..."),
            Some((0.15, "progress.check"))
        );
        assert_eq!(
            phase_of("Uninstalling org.gnome.Calculator/x86_64/stable"),
            Some((0.70, "progress.remove"))
        );
        assert_eq!(
            phase_of("2026-11-08 01:02:03 removing snap ..."),
            Some((0.70, "progress.remove"))
        );
    }

    #[test]
    fn a_line_that_says_nothing_is_ignored() {
        assert_eq!(phase_of(""), None);
        assert_eq!(phase_of("0 upgraded, 0 newly installed"), None);
        assert_eq!(phase_of("الصفحة الرئيسية"), None);
    }

    #[test]
    fn the_time_of_each_step_is_measured() {
        // The run begins now; each step comes a tenth of a second after the
        // previous one.
        let start = Instant::now();
        let mut run = Run::at(start);
        run.step(start, "progress.resolve", 0.25);
        run.step(start + Duration::from_millis(100), "progress.select", 0.45);
        run.step(start + Duration::from_millis(300), "progress.remove", 0.70);

        let summary = run.summary(start + Duration::from_millis(500), |key| key);
        assert!(summary.contains("progress.resolve 0.1s"), "{summary}");
        assert!(summary.contains("progress.select 0.2s"), "{summary}");
        assert!(summary.contains("total 0.5s"), "{summary}");
        assert_eq!(run.fraction, 0.70);
    }

    #[test]
    fn the_last_step_is_never_measured_twice() {
        let start = Instant::now();
        let mut run = Run::at(start);
        run.step(start, "progress.resolve", 0.25);
        // The same line again: the state of the run does not change.
        run.step(start + Duration::from_secs(5), "progress.resolve", 0.25);
        assert_eq!(run.done.len(), 0);
        assert_eq!(
            run.summary(start + Duration::from_secs(6), |key| key),
            "progress.resolve 6.0s (total 6.0s)"
        );
        // The step keeps running until another one begins.
    }

    #[test]
    fn a_long_time_is_shown_in_minutes() {
        assert_eq!(format_duration(Duration::from_millis(4200)), "4.2s");
        assert_eq!(format_duration(Duration::from_secs(83)), "1:23");
        assert_eq!(format_duration(Duration::from_millis(300)), "0.3s");
    }
}

//! Tests of the log: the round trip, the time and the rotation.

use super::*;

#[test]
fn the_epoch_is_the_first_day_of_1970() {
    assert_eq!(format_time(0), "1970-01-01 00:00:00Z");
    assert_eq!(format_time(86_399), "1970-01-01 23:59:59Z");
    assert_eq!(format_time(86_400), "1970-01-02 00:00:00Z");
}

#[test]
fn a_known_time_has_the_known_date() {
    assert_eq!(format_time(1_700_000_000), "2023-11-14 22:13:20Z");
    // A leap day.
    assert_eq!(format_time(1_709_164_800), "2024-02-29 00:00:00Z");
}

#[test]
fn a_line_survives_a_round_trip() {
    let entry = Entry {
        time: "2026-01-02 03:04:05Z".to_string(),
        action: "remove".to_string(),
        backend: "apt".to_string(),
        packages: vec!["htop".to_string(), "Brave Browser".to_string()],
        result: "ok".to_string(),
        detail: "nothing to say".to_string(),
    };
    let line = format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        entry.time,
        entry.action,
        entry.backend,
        entry.packages.join("\u{1f}"),
        entry.result,
        entry.detail
    );
    assert_eq!(parse_line(&line), Some(entry));
}

#[test]
fn a_detail_with_a_newline_stays_on_one_line() {
    assert_eq!(one_line("a\nb\tc"), "a b c");
}

/// A log with a known first line to drop and a known last line to keep.
fn log_in(dir: &Path, count: usize) -> PathBuf {
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines = (0..count)
        .map(|i| format!("2026-01-01 00:00:{:02}Z\tremove\tapt\tpkg{i}\tok\t", i % 60))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{lines}\n")).unwrap();
    path
}

#[test]
fn a_long_log_keeps_only_the_last_entries() {
    let dir = std::env::temp_dir().join(format!("vanish-rotate-{}", std::process::id()));
    let path = log_in(&dir, MAX_ENTRIES + 25);
    rotate(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), MAX_ENTRIES);
    assert!(lines[0].contains("pkg25"), "the oldest kept entry is wrong");
    assert!(
        lines
            .last()
            .unwrap()
            .contains(&format!("pkg{}", MAX_ENTRIES + 24)),
        "the newest entry was lost"
    );
    assert!(
        !temporary(&path).exists(),
        "the temporary file was left behind"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_short_log_is_left_alone() {
    let dir = std::env::temp_dir().join(format!("vanish-short-{}", std::process::id()));
    let path = log_in(&dir, 5);
    let before = std::fs::read_to_string(&path).unwrap();
    rotate(&path).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_large_cleanup_does_not_erase_the_operations_before_it() {
    let dir = std::env::temp_dir().join(format!("vanish-audit-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = String::new();
    // One old operation with its two audited paths.
    for index in 0..2 {
        text.push_str(&format!(
            "2026-01-01 00:00:00Z\tclean\ttrash\t/old/{index}\tok\t\n"
        ));
    }
    text.push_str("2026-01-01 00:00:00Z\tclean\thome\told\tok\t\n");
    // The newest operations, each with two audited paths.
    for folder in 0..MAX_ENTRIES {
        for path_index in 0..2 {
            text.push_str(&format!(
                "2026-01-01 00:00:00Z\tclean\ttrash\t/new/{folder}/{path_index}\tok\t\n"
            ));
        }
        text.push_str(&format!(
            "2026-01-01 00:00:00Z\tclean\thome\tfolder{folder}\tok\t\n"
        ));
    }
    std::fs::write(&path, text).unwrap();
    rotate(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.len(),
        MAX_ENTRIES * 3,
        "the newest operations were cut"
    );
    assert!(
        lines[0].contains("/new/0/0"),
        "the audit of the oldest kept operation was lost: {}",
        lines[0]
    );
    assert!(
        !text.contains("/old/"),
        "the oldest operation and its audit were kept"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_log_of_only_audit_lines_stays_bounded() {
    let dir = std::env::temp_dir().join(format!("vanish-audit-only-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines = (0..MAX_ENTRIES + 10)
        .map(|index| format!("2026-01-01 00:00:00Z\tclean\ttrash\t/path{index}\tok\t"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{lines}\n")).unwrap();
    rotate(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), MAX_ENTRIES);
    assert!(lines[0].contains("/path10"), "{}", lines[0]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_entry_goes_to_the_file_it_is_given() {
    let dir = std::env::temp_dir().join(format!("vanish-log-at-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    log_at(
        &path,
        "clean",
        "trash",
        &["/home/u/.config/app".to_string()],
        "ok",
        "",
    )
    .unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(
        text.contains("clean\ttrash\t/home/u/.config/app\tok\t"),
        "{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_operation_with_too_many_audits_keeps_its_summary_and_newest_audits() {
    let dir = std::env::temp_dir().join(format!("vanish-audit-cap-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = String::new();
    for index in 0..MAX_AUDIT_LINES + 50 {
        text.push_str(&format!(
            "2026-01-01 00:00:00Z\tclean\ttrash\t/path{index}\tok\t\n"
        ));
    }
    text.push_str("2026-01-01 00:00:00Z\tclean\thome\tfolder\tok\t\n");
    std::fs::write(&path, text).unwrap();
    rotate(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), MAX_AUDIT_LINES + 1);
    assert!(lines[0].contains("/path50"), "{}", lines[0]);
    assert!(
        lines.last().unwrap().contains("home\tfolder"),
        "the summary of the cleanup was lost"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn audit_lines_wait_for_the_summary_before_the_log_is_shortened() {
    let dir = std::env::temp_dir().join(format!("vanish-audit-wait-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines = (0..MAX_ENTRIES + 5)
        .map(|index| format!("2026-01-01 00:00:00Z\tclean\ttrash\t/path{index}\tok\t"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{lines}\n")).unwrap();
    log_at(&path, "clean", "trash", &["/after".to_string()], "ok", "").unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        before.lines().count(),
        MAX_ENTRIES + 6,
        "an audit line rotated the log by itself"
    );
    log_at(&path, "clean", "home", &["folder".to_string()], "ok", "").unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), MAX_AUDIT_LINES + 1);
    assert!(lines[0].contains("/path6"), "{}", lines[0]);
    assert!(lines.last().unwrap().contains("home\tfolder"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_whole_log_keeps_at_most_the_line_ceiling() {
    let dir = std::env::temp_dir().join(format!("vanish-line-cap-{}", std::process::id()));
    let path = dir.join("vanish-buster/history.log");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = String::new();
    let per_operation = 11;
    for folder in 0..MAX_ENTRIES {
        for path_index in 0..10 {
            text.push_str(&format!(
                "2026-01-01 00:00:00Z\tclean\ttrash\t/new/{folder}/{path_index}\tok\t\n"
            ));
        }
        text.push_str(&format!(
            "2026-01-01 00:00:00Z\tclean\thome\tfolder{folder}\tok\t\n"
        ));
    }
    std::fs::write(&path, text).unwrap();
    rotate(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let kept_operations = MAX_LINES / per_operation;
    let first_operation = MAX_ENTRIES - kept_operations;
    assert_eq!(lines.len(), kept_operations * per_operation);
    assert!(lines.len() <= MAX_LINES);
    assert!(lines[0].contains(&format!("/new/{first_operation}/0")));
    assert!(lines.last().unwrap().contains("folder999"));
    assert!(!text.contains(&format!("/new/{}/", first_operation - 1)));
    std::fs::remove_dir_all(dir).unwrap();
}

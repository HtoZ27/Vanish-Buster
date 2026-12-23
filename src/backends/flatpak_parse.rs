//! Reading the rows and sizes that Flatpak prints.

use crate::pkg::Package;

/// Read the explicit columns of `flatpak list --app`.
///
/// Kept apart from the command so a fixture can show that one application
/// installed for the system and the same one installed for the user are two
/// installations, not a duplicate row.
pub fn parse_columns(out: &str) -> Vec<Package> {
    let mut packages = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\t').map(|s| s.trim()).collect();
        if f.is_empty() || f[0].is_empty() {
            continue;
        }
        let mut pkg = Package::new("flatpak", f[0]);
        pkg.version = f.get(1).copied().unwrap_or("").to_string();
        pkg.description = f.get(2).copied().unwrap_or("").to_string();
        pkg.origin = f.get(4).copied().unwrap_or("").to_string();
        // The installation scope is the one flatpak reports. When the column
        // is missing the scope stays unknown: guessing "system" would remove
        // an installation the user made for themselves, with root.
        let scope = f.get(5).copied().unwrap_or("").trim().to_string();
        if !scope.is_empty() {
            pkg.meta = Some(scope);
        }
        pkg.size_kb = f.get(6).map(|size| size_kb(size)).unwrap_or(0);
        packages.push(pkg);
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// The size flatpak prints (`30.5 MB`) in KiB.
///
/// Flatpak prints the units of the decimal system, with a space between the
/// number and the unit, and `-` when it does not know. A size that is not
/// read is zero, which the interface draws as an unknown size and never as a
/// wrong one.
pub(super) fn size_kb(text: &str) -> u64 {
    let text = text.trim();
    if text.is_empty() || text == "-" {
        return 0;
    }
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(text.len());
    let number: f64 = text[..split].replace(',', ".").parse().unwrap_or(0.0);
    let unit = text[split..].trim().to_ascii_lowercase();
    let bytes = match unit.as_str() {
        "" | "b" | "bytes" => number,
        "kb" => number * 1_000.0,
        "mb" => number * 1_000_000.0,
        "gb" => number * 1_000_000_000.0,
        "tb" => number * 1_000_000_000_000.0,
        "kib" => number * 1024.0,
        "mib" => number * 1024.0 * 1024.0,
        "gib" => number * 1024.0 * 1024.0 * 1024.0,
        "tib" => number * 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 0.0,
    };
    (bytes / 1024.0).round() as u64
}

/// Split the `reference (scope)` line that the cleanup plan shows.
pub(super) fn split_flatpak_package(entry: &str) -> Option<(&str, &str)> {
    let entry = entry.trim();
    let (reference, scope) = entry.rsplit_once(" (")?;
    let scope = scope.strip_suffix(')')?;
    if reference.is_empty() || scope.is_empty() {
        return None;
    }
    Some((reference, scope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_flatpak_is_read_in_kib() {
        assert_eq!(size_kb("30.5 MB"), 29785);
        assert_eq!(size_kb("1.4 MB"), 1367);
        assert_eq!(size_kb("1024 bytes"), 1);
        assert_eq!(size_kb("-"), 0);
        assert_eq!(size_kb(""), 0);
    }

    #[test]
    fn a_scope_is_read_from_the_end_of_the_line() {
        assert_eq!(
            split_flatpak_package("org.example.App/x86_64/1.0 (system)"),
            Some(("org.example.App/x86_64/1.0", "system"))
        );
        assert_eq!(split_flatpak_package("no scope"), None);
        assert_eq!(
            split_flatpak_package("org.example.App (unknown)"),
            Some(("org.example.App", "unknown"))
        );
    }
}

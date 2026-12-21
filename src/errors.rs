//! What the common package-manager failures mean, and what to do next.
//!
//! The raw output of a failed command is kept: it names the package, the
//! file and the exact wording of the manager. That text is often a long
//! paragraph, and a person who did not cause the failure cannot tell from it
//! what to do. This module recognises the seven failures that happen often
//! and adds one short sentence with a cause and a next step.

/// The kind of failure the output names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// Another removal holds the shared lock.
    AnotherRemoval,
    /// No room left for the transaction.
    DiskFull,
    /// Snap is already applying a change of its own.
    SnapBusy,
    /// The privilege prompt was refused or no escalator was found.
    PermissionDenied,
    /// Another process holds the database lock of a package manager.
    DatabaseLocked,
    /// A package is held back by the administrator.
    PackageHeld,
    /// The solver refuses the transaction.
    DependencyConflict,
    /// A repository could not be contacted.
    RepositoryUnreachable,
}

/// The advice for one recognised failure.
///
/// The three texts are the same advice for the command line, the window and
/// the source table of the interface. Keeping them together means the
/// English and Arabic columns cannot drift apart.
#[derive(Clone, Copy, Debug)]
pub struct Explanation {
    pub cause: Cause,
    /// English, for the command line.
    pub en: &'static str,
    /// Arabic, for the command line.
    pub ar: &'static str,
    /// The key of the same sentence in the translated table of the window.
    pub key: &'static str,
}

const ANOTHER_REMOVAL: Explanation = Explanation {
    cause: Cause::AnotherRemoval,
    en: "Another removal is already running. Wait for it to finish, then try again.",
    ar: "هناك عملية إزالة أخرى قيد التنفيذ. انتظر حتى تنتهي ثم حاول مرة أخرى.",
    key: "error.advice.running",
};

const DISK_FULL: Explanation = Explanation {
    cause: Cause::DiskFull,
    en: "The disk is full. Free some space, then try again.",
    ar: "القرص ممتلئ. حرّر بعض المساحة ثم حاول مرة أخرى.",
    key: "error.advice.disk",
};

const SNAP_BUSY: Explanation = Explanation {
    cause: Cause::SnapBusy,
    en: "Snap is already applying another change. Wait for it to finish, then try again.",
    ar: "يقوم Snap بتطبيق تغيير آخر الآن. انتظر حتى ينتهي ثم حاول مرة أخرى.",
    key: "error.advice.snap",
};

const PERMISSION: Explanation = Explanation {
    cause: Cause::PermissionDenied,
    en: "The system refused the privilege request. Approve the authentication prompt, or run the command in a terminal as root.",
    ar: "رفض النظام طلب الصلاحية. وافق على نافذة المصادقة، أو نفّذ الأمر في طرفية بصلاحية الجذر.",
    key: "error.advice.permission",
};

const LOCKED: Explanation = Explanation {
    cause: Cause::DatabaseLocked,
    en: "The package database is locked by another program. Wait for it to finish, then try again.",
    ar: "قاعدة بيانات الحزم مقفلة بواسطة برنامج آخر. انتظر حتى ينتهي ثم حاول مرة أخرى.",
    key: "error.advice.locked",
};

const HELD: Explanation = Explanation {
    cause: Cause::PackageHeld,
    en: "A package is held back or on hold. Release the hold or accept the held version, then try again.",
    ar: "إحدى الحزم محتجزة أو مؤجلة. أزل الحجز أو اقبل النسخة المحتجزة ثم حاول مرة أخرى.",
    key: "error.advice.held",
};

const CONFLICT: Explanation = Explanation {
    cause: Cause::DependencyConflict,
    en: "The removal conflicts with another package or dependency. Keep the conflicting package, or remove it first.",
    ar: "تتعارض الإزالة مع حزمة أو تبعية أخرى. أبقِ الحزمة المتعارضة، أو أزلها أولاً.",
    key: "error.advice.conflict",
};

const NETWORK: Explanation = Explanation {
    cause: Cause::RepositoryUnreachable,
    en: "A repository could not be reached. Check the network connection, refresh the package lists, then try again.",
    ar: "تعذّر الوصول إلى مستودع. تحقق من اتصال الشبكة، وحدّث قوائم الحزم، ثم حاول مرة أخرى.",
    key: "error.advice.network",
};

/// True when any line of the output satisfies the predicate.
fn any_line(text: &str, matches: impl Fn(&str) -> bool) -> bool {
    text.lines().any(matches)
}

/// True when a line names a package, for the broad package-manager words.
fn mentions_package(line: &str) -> bool {
    line.contains("package") || line.contains("pkg")
}

/// A package hold message, not any other job that happens to be on hold.
fn package_on_hold(text: &str) -> bool {
    any_line(text, |line| {
        line.contains("on hold") && mentions_package(line)
    })
}

/// A solver conflict, not every unrelated use of the word conflict.
fn package_conflict(text: &str) -> bool {
    any_line(text, |line| {
        line.contains("conflict")
            && (line.contains("in conflict")
                || line.contains("conflicts with")
                || line.contains("conflicting files")
                || line.contains("conflict between")
                || line.contains("file conflict")
                || mentions_package(line)
                || line.contains("dependency")
                || line.contains("dependencies"))
    })
}

/// A failed repository access, not any line that mentions a repository.
fn repository_failure(text: &str) -> bool {
    any_line(text, |line| {
        line.contains("repository")
            && [
                "failed",
                "error",
                "could not",
                "cannot",
                "can't",
                "unable",
                "unreachable",
                "refused",
                "timed out",
                "not found",
                "does not have",
                "404",
            ]
            .iter()
            .any(|word| line.contains(word))
    })
}

/// Recognise a failure in the raw output of a command.
///
/// The order is the order of specificity: a full disk and a Snap change are
/// named before a generic solver or network message, and a refused privilege
/// prompt is named before the lock file it could not open. The raw text is
/// lowercased, because package managers print these words in several cases.
pub fn explain(raw: &str) -> Option<Explanation> {
    let text = raw.to_lowercase();

    if text.contains("another removal is already running") {
        return Some(ANOTHER_REMOVAL);
    }
    if text.contains("no space left on device")
        || text.contains("not enough free space")
        || text.contains("insufficient disk space")
        || text.contains("disk is full")
        || text.contains("enospc")
    {
        return Some(DISK_FULL);
    }
    if text.contains("snap")
        && (text.contains("change in progress")
            || text.contains("changes in progress")
            || text.contains("another change")
            || text.contains("snap is busy"))
    {
        return Some(SNAP_BUSY);
    }
    if text.contains("not authorized")
        || text.contains("authorization failed")
        || text.contains("authentication is required")
        || text.contains("authentication failed")
        || text.contains("dismissed authentication")
        || text.contains("polkit")
        || text.contains("permission denied")
        || text.contains("operation not permitted")
        || text.contains("must be root")
        || text.contains("are you root")
        || text.contains("has to be run as root")
        || text.contains("requires root")
        || text.contains("neither sudo nor pkexec")
    {
        return Some(PERMISSION);
    }
    if text.contains("unable to lock database")
        || text.contains("could not get lock")
        || text.contains("dpkg frontend lock")
        || text.contains("waiting for transaction lock")
        || text.contains("another app is currently holding the yum lock")
        || text.contains("system management is locked")
        || text.contains("rpmdb: bdb")
        || text.contains("cannot open packages database")
        || text.contains("database is locked")
        || text.contains("failed to init transaction")
        || text.contains("lock file exists")
        || text.contains("is locked by another")
    {
        return Some(LOCKED);
    }
    if text.contains("held back")
        || text.contains("kept back")
        || package_on_hold(&text)
        || text.contains("held broken packages")
        || text.contains("package is held")
        || text.contains("hold is active")
    {
        return Some(HELD);
    }
    if text.contains("unmet dependencies")
        || text.contains("dependency problems prevent")
        || text.contains("conflicting requests")
        || text.contains("problem with installed package")
        || text.contains("nothing provides")
        || text.contains("breaks:")
        || package_conflict(&text)
        || text.contains("is needed by")
        || text.contains("but it is not going to be installed")
    {
        return Some(CONFLICT);
    }
    if text.contains("could not resolve host")
        || text.contains("temporary failure resolving")
        || text.contains("failed to fetch")
        || text.contains("unable to connect")
        || text.contains("connection failed")
        || text.contains("connection timed out")
        || text.contains("network is unreachable")
        || text.contains("no route to host")
        || text.contains("failed to download")
        || text.contains("cannot download")
        || text.contains("404 not found")
        || text.contains("repodata")
        || repository_failure(&text)
    {
        return Some(NETWORK);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cause(raw: &str) -> Option<Cause> {
        explain(raw).map(|explanation| explanation.cause)
    }

    #[test]
    fn a_locked_database_names_waiting_as_the_next_step() {
        for raw in [
            "E: Could not get lock /var/lib/dpkg/lock-frontend",
            "error: unable to lock database: Resource temporarily unavailable",
            "waiting for transaction lock; another app is currently holding the yum lock",
            "System management is locked by the application with pid 12",
        ] {
            assert_eq!(cause(raw), Some(Cause::DatabaseLocked), "{raw}");
        }
        assert!(explain("E: Could not get lock")
            .unwrap()
            .en
            .contains("Wait"));
    }

    #[test]
    fn a_held_package_is_not_mistaken_for_a_conflict() {
        for raw in [
            "The following packages have been kept back: firefox",
            "Package firefox is on hold",
            "The following packages are on hold: firefox",
            "held broken packages",
        ] {
            assert_eq!(cause(raw), Some(Cause::PackageHeld), "{raw}");
        }
    }

    #[test]
    fn the_solver_failures_name_the_conflict() {
        for raw in [
            "The following packages have unmet dependencies:",
            "problem with installed package libexample1: it breaks example",
            "nothing provides libfoo needed by example-1.0",
            "error: package foo conflicts with bar",
            "error: conflicting files: /usr/bin/example",
        ] {
            assert_eq!(cause(raw), Some(Cause::DependencyConflict), "{raw}");
        }
    }

    #[test]
    fn a_refused_prompt_names_authentication_before_the_lock_it_could_not_open() {
        assert_eq!(
            cause("polkit: Authorization failed: not authorized"),
            Some(Cause::PermissionDenied)
        );
        assert_eq!(
            cause("Permission denied while opening /var/lib/dpkg/lock"),
            Some(Cause::PermissionDenied)
        );
        assert_eq!(
            cause("neither sudo nor pkexec was found"),
            Some(Cause::PermissionDenied)
        );
    }

    #[test]
    fn an_unreachable_repository_names_the_network() {
        for raw in [
            "Temporary failure resolving 'deb.debian.org'",
            "Failed to fetch http://example/debian/Packages 404 Not Found",
            "Failed to download metadata for repo 'fedora': Cannot prepare internal mirrorlist",
            "The repository 'http://example/debian' does not have a Release file",
            "Error: repository metadata could not be read",
        ] {
            assert_eq!(cause(raw), Some(Cause::RepositoryUnreachable), "{raw}");
        }
    }

    #[test]
    fn a_full_disk_and_a_busy_snap_are_named() {
        assert_eq!(
            cause("write failed: No space left on device"),
            Some(Cause::DiskFull)
        );
        assert_eq!(
            cause("error: snap has changes in progress"),
            Some(Cause::SnapBusy)
        );
        assert_eq!(
            cause("another removal is already running (process 42)"),
            Some(Cause::AnotherRemoval)
        );
    }

    #[test]
    fn words_from_other_failures_do_not_get_package_advice() {
        for raw in [
            "The backup job is on hold until tomorrow",
            "The keymap has a conflict with the desktop layout",
            "The Git merge reported a conflict",
            "The repository list was loaded successfully",
        ] {
            assert_eq!(cause(raw), None, "{raw}");
        }
    }

    #[test]
    fn an_unknown_failure_has_no_advice() {
        assert!(explain("apt exited with status 1").is_none());
        assert!(explain("").is_none());
    }

    #[test]
    fn every_cause_has_a_key_and_both_languages() {
        for raw in [
            "another removal is already running",
            "No space left on device",
            "snap has changes in progress",
            "not authorized",
            "Could not get lock",
            "held back",
            "unmet dependencies",
            "Failed to fetch",
        ] {
            let explanation = explain(raw).expect("the failure is a known one");
            assert!(explanation.key.starts_with("error.advice."));
            assert!(!explanation.en.is_empty());
            assert!(!explanation.ar.is_empty());
        }
    }
}

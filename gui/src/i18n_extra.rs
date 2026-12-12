//! More texts of the interface, kept out of `i18n.rs` once that file reached
//! its recorded ceiling.
//!
//! The first entries are the tail the old table moved here, so the rows of
//! `i18n_data_extra::TRANSLATIONS2` keep the same order as
//! `i18n_extra::STRINGS2` and the two tables stay aligned index by index. The
//! entries after them are new: the restore action of the history dialog and
//! the size sort of the cleanup dialog.

use crate::i18n::Entry;

/// The texts that follow `i18n::STRINGS`, in the same order as the rows of
/// `i18n_data_extra::TRANSLATIONS2`.
pub const STRINGS2: &[Entry] = &[
    Entry {
        key: "error.advice.locked",
        en: "The package database is locked by another program. Wait for it to finish, then try again.",
        ar: "قاعدة بيانات الحزم مقفلة بواسطة برنامج آخر. انتظر حتى ينتهي ثم حاول مرة أخرى.",
    },
    Entry {
        key: "error.advice.held",
        en: "A package is held back or on hold. Release the hold or accept the held version, then try again.",
        ar: "إحدى الحزم محتجزة أو مؤجلة. أزل الحجز أو اقبل النسخة المحتجزة ثم حاول مرة أخرى.",
    },
    Entry {
        key: "error.advice.conflict",
        en: "The removal conflicts with another package or dependency. Keep the conflicting package, or remove it first.",
        ar: "تتعارض الإزالة مع حزمة أو تبعية أخرى. أبقِ الحزمة المتعارضة، أو أزلها أولاً.",
    },
    Entry {
        key: "error.advice.network",
        en: "A repository could not be reached. Check the network connection, refresh the package lists, then try again.",
        ar: "تعذّر الوصول إلى مستودع. تحقق من اتصال الشبكة، وحدّث قوائم الحزم، ثم حاول مرة أخرى.",
    },
    Entry {
        key: "confirm.unused.list",
        en: "Unused dependencies (removed only if you tick Clean up unused dependencies):",
        ar: "تبعيات غير مستخدمة (تُزال فقط إذا حددت تنظيف التبعيات غير المستخدمة):",
    },
    Entry {
        key: "confirm.library.edge",
        en: "{program} → needs {library}",
        ar: "{program} → يحتاج {library}",
    },
    Entry {
        key: "confirm.freed.breakdown",
        en: "Dependencies: {deps} · Home folders: {home}",
        ar: "التبعيات: {deps} · مجلدات المنزل: {home}",
    },
    Entry {
        key: "confirm.gap.solver",
        en: "This manager shows the whole transaction before it runs.",
        ar: "يُظهر هذا المدير العملية كاملة قبل تنفيذها.",
    },
    Entry {
        key: "confirm.gap.reverse",
        en: "Alpine reports which packages need this one, but cannot show the whole transaction.",
        ar: "تُبلّغ Alpine بأي الحزم تحتاج هذه الحزمة، لكنها لا تستطيع عرض العملية كاملة.",
    },
    Entry {
        key: "confirm.gap.none",
        en: "This source has no dependency graph: only what you selected is removed.",
        ar: "لا يوجد رسم تبعي لهذا المصدر: لا يُزال إلا ما حددته.",
    },
    Entry {
        key: "history.restore",
        en: "Restore the last cleanup",
        ar: "استعادة آخر تنظيف",
    },
    Entry {
        key: "history.restore.tip",
        en: "Bring the folders of the last cleanup back from the Trash",
        ar: "إعادة مجلدات آخر تنظيف من سلة المهملات",
    },
    Entry {
        key: "history.open_trash",
        en: "Open the Trash",
        ar: "فتح سلة المهملات",
    },
    Entry {
        key: "history.restored",
        en: "Restored {} folders from the Trash.",
        ar: "استُعيدت {} مجلدات من سلة المهملات.",
    },
    Entry {
        key: "history.nothing_to_restore",
        en: "There is no cleanup to restore.",
        ar: "لا يوجد تنظيف لاستعادته.",
    },
    Entry {
        key: "history.restore.failed",
        en: "Some folders could not be restored: {}",
        ar: "تعذّرت استعادة بعض المجلدات: {}",
    },
    Entry {
        key: "orphans.sort_size",
        en: "Sort by size",
        ar: "فرز حسب الحجم",
    },
    Entry {
        key: "orphans.sort_size.tip",
        en: "Show the largest folders first",
        ar: "عرض المجلدات الأكبر حجماً أولاً",
    },
    Entry {
        key: "result.title",
        en: "Removal result",
        ar: "نتيجة الإزالة",
    },
    Entry {
        key: "result.ok",
        en: "removed",
        ar: "أُزيل",
    },
    Entry {
        key: "result.failed",
        en: "failed",
        ar: "فشل",
    },
    Entry {
        key: "result.not_started",
        en: "not started",
        ar: "لم يبدأ",
    },
    Entry {
        key: "result.retry",
        en: "Retry failed",
        ar: "إعادة محاولة الفاشل",
    },
    Entry {
        key: "result.copy",
        en: "Copy result",
        ar: "نسخ النتيجة",
    },
    Entry {
        key: "result.summary",
        en: "{ok} removed, {failed} failed, {skipped} not started",
        ar: "أُزيلت {ok}، فشل {failed}، لم تبدأ {skipped}",
    },
    Entry {
        key: "run.cancel.tip",
        en: "Stops at the next step. A package manager transaction that is already running is not interrupted.",
        ar: "يتوقف عند الخطوة التالية. لا تُقاطع عملية مدير الحزم الجارية حاليًا.",
    },
    Entry {
        key: "run.cancel.requested",
        en: "Stopping after the current step…",
        ar: "التوقف بعد الخطوة الحالية…",
    },
    Entry {
        key: "table.empty.error",
        en: "The packages could not be read. Use Reload to try again.",
        ar: "تعذّرت قراءة الحزم. استخدم إعادة التحميل للمحاولة مرة أخرى.",
    },
];

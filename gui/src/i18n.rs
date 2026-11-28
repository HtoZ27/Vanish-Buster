//! The texts of the interface, in thirty languages.
//!
//! Every string is registered in the translation tables of Raven, so a
//! widget whose text is written `@key` in the XML follows the language of the
//! program: changing the language updates the whole window, the layout of
//! which is mirrored when the language is read from right to left.
//!
//! The texts that the program writes itself (the status bar, the details of
//! a package) are taken from the same table with [`get`]. A language that
//! does not translate a text falls back to English, both in the window and
//! in [`get`].

use std::sync::atomic::{AtomicUsize, Ordering};

use raven::{
    cstr, Rlocale_get_language, Rlocale_load_csv_from_memory, Rlocale_set_fallback_language,
    Rlocale_set_language,
};

use crate::i18n_data::{Language, LANGUAGES, TRANSLATIONS};

/// One translated text.
pub struct Entry {
    /// The key used in the XML (`Text="@key"`).
    pub key: &'static str,
    /// The English text.
    pub en: &'static str,
    /// The Arabic text, kept as the source of the generated table.
    #[allow(dead_code)]
    pub ar: &'static str,
}

/// Every text of the interface.
pub const STRINGS: &[Entry] = &[
    Entry {
        key: "confirm.dependents.list",
        en: "Removal refused: these programs need the selected one and would be removed with it:",
        ar: "رُفضت الإزالة: هذه البرامج تعتمد على البرنامج المحدد وستُزال معه:",
    },
    Entry {
        key: "confirm.dependents.blocked",
        en: "Nothing has been removed. To remove them too, select them as well; otherwise keep this package.",
        ar: "لم يُزل شيء. لإزالتها أيضاً اخترها معها، وإلا فأبقِ هذه الحزمة.",
    },
    Entry {
        key: "app.title",
        en: "VanishBuster",
        ar: "VanishBuster",
    },
    Entry {
        key: "toolbar.search",
        en: "Search",
        ar: "بحث",
    },
    Entry {
        key: "toolbar.search.ph",
        en: "Search packages…",
        ar: "ابحث في الحزم…",
    },
    Entry {
        key: "search.copy",
        en: "Copy",
        ar: "نسخ",
    },
    Entry {
        key: "search.cut",
        en: "Cut",
        ar: "قص",
    },
    Entry {
        key: "search.paste",
        en: "Paste",
        ar: "لصق",
    },
    Entry {
        key: "search.select_all",
        en: "Select all",
        ar: "تحديد الكل",
    },
    Entry {
        key: "toolbar.reload",
        en: "Reload",
        ar: "تحديث",
    },
    Entry {
        key: "toolbar.reload.tip",
        en: "Ask the package managers again",
        ar: "إعادة سؤال مديري الحزم",
    },
    Entry {
        key: "toolbar.clean",
        en: "Clean orphans",
        ar: "تنظيف المخلفات",
    },
    Entry {
        key: "toolbar.clean.tip",
        en: "Find and clean the folders that apps you removed left behind",
        ar: "ابحث عن المجلدات التي خلفتها التطبيقات التي أزلتها ونظّفها",
    },
    Entry {
        key: "toolbar.lang.tip",
        en: "Change the language of the interface",
        ar: "تغيير لغة الواجهة",
    },
    Entry {
        key: "toolbar.theme.tip",
        en: "Change the theme of the interface",
        ar: "تغيير سمة الواجهة",
    },
    Entry {
        key: "toolbar.settings.tip",
        en: "Language and display settings",
        ar: "إعدادات اللغة والعرض",
    },
    Entry {
        key: "settings.title",
        en: "Settings",
        ar: "الإعدادات",
    },
    Entry {
        key: "settings.display",
        en: "Display renderer",
        ar: "محرك العرض",
    },
    Entry {
        key: "settings.backend.vulkan",
        en: "Vulkan (default)",
        ar: "فولكان (الافتراضي)",
    },
    Entry {
        key: "settings.backend.opengl",
        en: "OpenGL",
        ar: "أوبن جي إل",
    },
    Entry {
        key: "settings.restart",
        en: "The renderer and the glass backdrop are chosen when the window starts; the change takes effect after a restart.",
        ar: "يُختار محرك العرض وخلفية الزجاج عند بدء النافذة؛ ويسري التغيير بعد إعادة التشغيل.",
    },
    Entry {
        key: "about.title",
        en: "About VanishBuster",
        ar: "عن VanishBuster",
    },
    Entry {
        key: "about.developer",
        en: "Developer",
        ar: "المطوّر",
    },
    Entry {
        key: "about.version",
        en: "Version",
        ar: "الإصدار",
    },
    Entry {
        key: "about.website",
        en: "Website",
        ar: "الموقع",
    },
    Entry {
        key: "about.repository",
        en: "Repository",
        ar: "المستودع",
    },
    Entry {
        key: "about.license",
        en: "License",
        ar: "الرخصة",
    },
    Entry {
        key: "toolbar.quit",
        en: "Quit",
        ar: "خروج",
    },
    Entry {
        key: "filter.sources",
        en: "Sources",
        ar: "المصادر",
    },
    Entry {
        key: "filter.kind",
        en: "Kind",
        ar: "النوع",
    },
    Entry {
        key: "kind.filter.any",
        en: "Everything",
        ar: "الكل",
    },
    Entry {
        key: "kind.filter.application",
        en: "Applications",
        ar: "التطبيقات",
    },
    Entry {
        key: "kind.filter.driver",
        en: "Drivers",
        ar: "تعريفات العتاد",
    },
    Entry {
        key: "kind.filter.library",
        en: "Libraries",
        ar: "المكتبات",
    },
    Entry {
        key: "kind.filter.dependency",
        en: "Dependencies",
        ar: "التبعيات",
    },
    Entry {
        key: "kind.filter.essential",
        en: "Essential",
        ar: "أساسية",
    },
    Entry {
        key: "kind.application",
        en: "Application",
        ar: "تطبيق",
    },
    Entry {
        key: "kind.driver",
        en: "Driver",
        ar: "تعريف العتاد",
    },
    Entry {
        key: "kind.library",
        en: "Library",
        ar: "مكتبة",
    },
    Entry {
        key: "kind.dependency",
        en: "Dependency",
        ar: "تبعية",
    },
    Entry {
        key: "kind.essential",
        en: "Essential",
        ar: "أساسية",
    },
    Entry {
        key: "scope.system.short",
        en: "System",
        ar: "النظام",
    },
    Entry {
        key: "scope.user.short",
        en: "This user",
        ar: "هذا المستخدم",
    },
    Entry {
        key: "kind.essential.tip",
        en: "The packages the system needs: they are never removed.",
        ar: "الحزم التي يحتاجها النظام: لا تُزال أبدًا.",
    },
    Entry {
        key: "kind.application.tip",
        en: "The programs that were asked for.",
        ar: "البرامج التي طلبتها بنفسك.",
    },
    Entry {
        key: "kind.driver.tip",
        en: "Kernel modules and hardware drivers: graphics, video acceleration, X, printers and scanners, including vendor packages. Firmware is not counted.",
        ar: "وحدات النواة وتعريفات العتاد: الرسوميات وتسريع الفيديو ونظام X والطابعات والماسحات، بما فيها حزم الشركات. ولا تُحتسب البرامج الثابتة (firmware).",
    },
    Entry {
        key: "kind.library.tip",
        en: "The libraries the other programs need.",
        ar: "المكتبات التي تحتاجها البرامج الأخرى.",
    },
    Entry {
        key: "kind.dependency.tip",
        en: "The packages that were pulled in automatically.",
        ar: "الحزم التي جُلبت تلقائيًا كتبعيات.",
    },
    Entry {
        key: "kind.any.tip",
        en: "Every package of the machine.",
        ar: "كل حزم الجهاز.",
    },
    Entry {
        key: "filter.scope",
        en: "Installed for",
        ar: "مثبتة لـ",
    },
    Entry {
        key: "filter.maintenance",
        en: "Maintenance",
        ar: "الصيانة",
    },
    Entry {
        key: "filter.selected",
        en: "Show selected",
        ar: "إظهار المحدد",
    },
    Entry {
        key: "filter.selected.tip",
        en: "Show every ticked package in the table, whatever the kind, the source or the search says",
        ar: "إظهار كل حزمة محدَّدة في الجدول، أيًّا كان النوع أو المصدر أو نص البحث",
    },
    Entry {
        key: "filter.show_all",
        en: "Show all packages",
        ar: "إظهار كل الحزم",
    },
    Entry {
        key: "filter.paused",
        en: "Filters paused",
        ar: "عوامل التصفية متوقفة",
    },
    Entry {
        key: "action.old_kernels",
        en: "Old kernels…",
        ar: "النوى القديمة…",
    },
    Entry {
        key: "action.clean_orphans",
        en: "Clean orphans…",
        ar: "تنظيف المخلفات…",
    },
    Entry {
        key: "action.clean_orphans.tip",
        en: "Find and clean folders left behind by apps you removed",
        ar: "ابحث عن مجلدات تركتها التطبيقات التي أزلتها ونظّفها",
    },
    Entry {
        key: "kernels.title",
        en: "Old kernels",
        ar: "النوى القديمة",
    },
    Entry {
        key: "kernels.intro",
        en: "Nothing runs until you press the clean button. Each line is one kernel, and the exact packages and commands are named below.",
        ar: "لا شيء يُنفَّذ حتى تضغط زر التنظيف. كل سطر نواة واحدة، والحزم والأوامر المذكورة بالضبط أدناه.",
    },
    Entry {
        key: "kernels.keep",
        en: "Keep the newest",
        ar: "احتفظ بأحدث",
    },
    Entry {
        key: "kernels.keep.hint",
        en: "old kernels of each flavour.",
        ar: "نواة قديمة من كل نوع.",
    },
    Entry {
        key: "kernels.no_kernels",
        en: "There are no old kernels to remove.",
        ar: "لا توجد نوى قديمة لإزالتها.",
    },
    Entry {
        key: "kernels.packages",
        en: "{} packages",
        ar: "{} حزمة",
    },
    Entry {
        key: "kernels.note",
        en: "Each line is one kernel: its image, headers and modules are removed together.",
        ar: "كل سطر نواة واحدة: تُزال صورتها وملفات رؤوسها ووحداتها معاً.",
    },
    Entry {
        key: "kernels.exactly",
        en: "Exactly what will be removed",
        ar: "بالضبط ما سيُزال",
    },
    Entry {
        key: "kernels.clean",
        en: "Clean selected",
        ar: "تنظيف المحدد",
    },
    Entry {
        key: "kernels.none",
        en: "Nothing is selected: tick at least one kernel, or cancel.",
        ar: "لم يُحدَّد شيء: ضع علامة على نواة واحدة على الأقل، أو ألغِ العملية.",
    },
    Entry {
        key: "kernels.summary",
        en: "{} kernel packages will be removed. The commands below name them exactly.",
        ar: "ستُزال {} حزمة نواة. الأوامر أدناه تسمّيها بالضبط.",
    },
    Entry {
        key: "kernels.clean.body",
        en: "The kernel packages named on this card will be removed, and nothing else.",
        ar: "ستُزال حزم النواة المذكورة في هذه البطاقة، ولا شيء غيرها.",
    },
    Entry {
        key: "confirm.kernels.title",
        en: "Confirm the kernel removal",
        ar: "تأكيد إزالة النوى",
    },
    Entry {
        key: "orphans.title",
        en: "Clean orphans",
        ar: "تنظيف المخلفات",
    },
    Entry {
        key: "orphans.intro",
        en: "Nothing runs until you press the clean button. Every folder left behind by an app you removed is named below with its size, and every line has a box: untick anything you need and it stays.",
        ar: "لا شيء يُنفَّذ حتى تضغط زر التنظيف. كل مجلد خلفه تطبيق أزلته مذكور أدناه مع حجمه، ولكل سطر مربع: أزل العلامة عن أي مجلد تحتاجه فيبقى.",
    },
    Entry {
        key: "orphans.scanning",
        en: "Reading the folders left behind in your home…",
        ar: "جارٍ قراءة المجلدات المتبقية في منزلك…",
    },
    Entry {
        key: "orphans.measuring",
        en: "measuring…",
        ar: "جاري قياس الحجم…",
    },
    Entry {
        key: "orphans.note",
        en: "{} folders are left behind by applications that are not installed. Untick any folder you need, and it stays.",
        ar: "{} مجلدًا خلفتها تطبيقات غير مثبَّتة. أزل العلامة عن أي مجلد تحتاجه فيبقى.",
    },
    Entry {
        key: "orphans.possible",
        en: "? Flatpak sandbox = the app is gone but its saves may remain · Snap data = its settings may remain · Cache only = no settings or data folder has this name. A marked row is never ticked by itself.",
        ar: "؟ صندوق Flatpak = التطبيق غير موجود وقد تبقى ملفات حفظه · بيانات Snap = قد تبقى إعداداته · ذاكرة مؤقتة فقط = لا يوجد مجلد إعدادات أو بيانات بهذا الاسم. السطر المعلَّم لا يُحدَّد تلقائيًا.",
    },
    Entry {
        key: "orphans.reason.flatpak",
        en: "Flatpak sandbox",
        ar: "صندوق Flatpak",
    },
    Entry {
        key: "orphans.reason.snap",
        en: "Snap data",
        ar: "بيانات Snap",
    },
    Entry {
        key: "orphans.reason.cache",
        en: "Cache only",
        ar: "ذاكرة مؤقتة فقط",
    },
    Entry {
        key: "orphans.select_all",
        en: "Select all",
        ar: "تحديد الكل",
    },
    Entry {
        key: "orphans.deselect_all",
        en: "Deselect all",
        ar: "إلغاء تحديد الكل",
    },
    Entry {
        key: "orphans.no_orphans",
        en: "No leftover folders were found in your home.",
        ar: "لم يُعثر على مجلدات متبقية في منزلك.",
    },
    Entry {
        key: "orphans.exactly",
        en: "Exactly what will be moved to the trash",
        ar: "بالضبط ما سيُنقل إلى سلة المهملات",
    },
    Entry {
        key: "orphans.clean",
        en: "Clean selected",
        ar: "تنظيف المحدد",
    },
    Entry {
        key: "orphans.none",
        en: "Nothing is selected: tick at least one folder, or cancel.",
        ar: "لم يُحدَّد شيء: ضع علامة على مجلد واحد على الأقل، أو ألغِ العملية.",
    },
    Entry {
        key: "orphans.summary",
        en: "{count} folders will be moved to the trash ({size}), and nothing else. The exact folders are named below.",
        ar: "سيُنقل {count} من المجلدات إلى سلة المهملات ({size})، ولا شيء غيرها. المجلدات المذكورة أدناه هي المقصودة بالضبط.",
    },
    Entry {
        key: "orphans.clean.body",
        en: "The folders named on this card will be moved to the Trash, and nothing else. Nothing is deleted permanently.",
        ar: "ستُنقل المجلدات المذكورة في هذه البطاقة إلى سلة المهملات، ولا شيء غيرها. لا يُحذف شيء نهائيًا.",
    },
    Entry {
        key: "maintenance.note",
        en: "{} old kernels · {} leftover folders",
        ar: "{} نواة قديمة · {} مجلدًا متبقيًا",
    },
    Entry {
        key: "action.old_kernels.tip",
        en: "Remove the kernels that are neither running nor the newest",
        ar: "إزالة النوى غير العاملة حاليًا والتي ليست الأحدث",
    },
    Entry {
        key: "scope.any",
        en: "Everyone",
        ar: "الجميع",
    },
    Entry {
        key: "scope.user",
        en: "This user",
        ar: "هذا المستخدم",
    },
    Entry {
        key: "scope.system",
        en: "The whole machine",
        ar: "الجهاز كله",
    },
    Entry {
        key: "stats.checked",
        en: "{} ticked",
        ar: "{} محدد",
    },
    Entry {
        key: "source.all",
        en: "All",
        ar: "الكل",
    },
    Entry {
        key: "source.apt",
        en: "APT",
        ar: "APT",
    },
    Entry {
        key: "source.flatpak",
        en: "Flatpak",
        ar: "Flatpak",
    },
    Entry {
        key: "source.appimage",
        en: "AppImage",
        ar: "AppImage",
    },
    Entry {
        key: "source.manual",
        en: "Manual",
        ar: "يدوي",
    },
    Entry {
        key: "source.snap",
        en: "Snap",
        ar: "Snap",
    },
    Entry {
        key: "source.rpm",
        en: "RPM",
        ar: "RPM",
    },
    Entry {
        key: "source.dnf",
        en: "DNF",
        ar: "DNF",
    },
    Entry {
        key: "source.yum",
        en: "YUM",
        ar: "YUM",
    },
    Entry {
        key: "source.pacman",
        en: "Pacman",
        ar: "Pacman",
    },
    Entry {
        key: "source.zypper",
        en: "Zypper",
        ar: "Zypper",
    },
    Entry {
        key: "source.apk",
        en: "Alpine",
        ar: "Alpine",
    },
    Entry {
        key: "source.other",
        en: "Other",
        ar: "أخرى",
    },
    Entry {
        key: "column.name",
        en: "Name",
        ar: "الاسم",
    },
    Entry {
        key: "column.version",
        en: "Version",
        ar: "الإصدار",
    },
    Entry {
        key: "column.source",
        en: "Source",
        ar: "المصدر",
    },
    Entry {
        key: "column.kind",
        en: "Kind",
        ar: "النوع",
    },
    Entry {
        key: "column.size",
        en: "Size",
        ar: "الحجم",
    },
    Entry {
        key: "column.summary",
        en: "Summary",
        ar: "الوصف",
    },
    Entry {
        key: "details.title",
        en: "Details",
        ar: "التفاصيل",
    },
    Entry {
        key: "details.none",
        en: "Select a package to see its details.",
        ar: "اختر حزمة لعرض تفاصيلها.",
    },
    Entry {
        key: "details.package",
        en: "Package",
        ar: "الحزمة",
    },
    Entry {
        key: "details.summary",
        en: "Summary",
        ar: "الوصف",
    },
    Entry {
        key: "details.version",
        en: "Version",
        ar: "الإصدار",
    },
    Entry {
        key: "details.removal",
        en: "Removal",
        ar: "الإزالة",
    },
    Entry {
        key: "details.freed.hint",
        en: "Freed when the package is removed.",
        ar: "يُحرَّر عند إزالة الحزمة.",
    },
    Entry {
        key: "details.path",
        en: "Path",
        ar: "المسار",
    },
    Entry {
        key: "details.origin",
        en: "Repository",
        ar: "المستودع",
    },
    Entry {
        key: "details.disk",
        en: "On disk",
        ar: "على القرص",
    },
    Entry {
        key: "details.size",
        en: "Size",
        ar: "الحجم",
    },
    Entry {
        key: "details.dependency",
        en: "installed as a dependency",
        ar: "مثبتة كتبعية",
    },
    Entry {
        key: "details.library",
        en: "A library or runtime: other programs may need it; removing it can break them.",
        ar: "مكتبة أو بيئة تشغيل: قد تحتاجها برامج أخرى؛ إزالتها قد تعطّلها.",
    },
    Entry {
        key: "details.essential",
        en: "The system needs this package: it cannot be removed.",
        ar: "يحتاج النظام هذه الحزمة: لا يمكن إزالتها.",
    },
    Entry {
        key: "error.essential",
        en: "'{}' is needed by the system: it cannot be removed.",
        ar: "«{}» يحتاجها النظام: لا يمكن إزالتها.",
    },
    Entry {
        key: "error.library",
        en: "'{}' is needed by other programs; removing it may break them.",
        ar: "«{}» تحتاجها برامج أخرى؛ قد تؤدي إزالتها إلى تعطيلها.",
    },
    Entry {
        key: "details.application",
        en: "installed as an application",
        ar: "مثبتة كتطبيق",
    },
    Entry {
        key: "details.running",
        en: "The running copy of the program: removing it affects this session.",
        ar: "النسخة العاملة من البرنامج: إزالتها تؤثر على هذه الجلسة.",
    },
    Entry {
        key: "details.checked",
        en: "Ticked: {} — they will be removed together.",
        ar: "المحدد: {} — ستُزال معًا.",
    },
    Entry {
        key: "action.select_all",
        en: "Select all",
        ar: "تحديد الكل",
    },
    Entry {
        key: "action.clear",
        en: "Clear selection",
        ar: "إلغاء التحديد",
    },
    Entry {
        key: "action.clear_all",
        en: "Clear all",
        ar: "إلغاء تحديد الكل",
    },
    Entry {
        key: "action.remove",
        en: "Remove",
        ar: "إزالة",
    },
    Entry {
        key: "action.remove_count",
        en: "Remove {count}",
        ar: "إزالة {count}",
    },
    Entry {
        key: "footer.selected",
        en: "{count} selected",
        ar: "{count} محددة",
    },
    Entry {
        key: "confirm.title",
        en: "Confirm the removal",
        ar: "تأكيد الإزالة",
    },
    Entry {
        key: "confirm.clean.title",
        en: "Confirm the cleanup",
        ar: "تأكيد التنظيف",
    },
    Entry {
        key: "confirm.body.remove",
        en: "The package will be removed.",
        ar: "ستُزال الحزمة.",
    },
    Entry {
        key: "confirm.body.purge",
        en: "The package and its settings will be removed.",
        ar: "ستُزال الحزمة وإعداداتها.",
    },
    Entry {
        key: "confirm.body.many",
        en: "{count} packages will be removed.",
        ar: "ستُزال {count} حزمة.",
    },
    Entry {
        key: "confirm.body.many.purge",
        en: "{count} packages and their settings will be removed.",
        ar: "ستُزال {count} حزمة وإعداداتها.",
    },
    Entry {
        key: "confirm.more",
        en: "… and {count} more commands",
        ar: "… و{count} من الأوامر الأخرى",
    },
    Entry {
        key: "confirm.selected",
        en: "Programs you selected (these will be removed):",
        ar: "البرامج التي اخترتها (ستُزال هذه):",
    },
    Entry {
        key: "confirm.selected_kernels",
        en: "The selected kernels:",
        ar: "النوى المحددة:",
    },
    Entry {
        key: "confirm.selected_folders",
        en: "The selected folders:",
        ar: "المجلدات المحددة:",
    },
    Entry {
        key: "confirm.command",
        en: "This command will run:",
        ar: "سيُنفَّذ الأمر التالي:",
    },
    Entry {
        key: "confirm.also",
        en: "Also removed as part of this program:",
        ar: "تُزال أيضاً كجزء من هذا البرنامج:",
    },
    Entry {
        key: "confirm.also.title",
        en: "What the removal affects",
        ar: "أثر الإزالة",
    },
    Entry {
        key: "confirm.unknown",
        en: "The package manager did not say what the removal affects.",
        ar: "لم يوضّح مدير الحزم أثر الإزالة.",
    },
    Entry {
        key: "confirm.only",
        en: "Nothing else will be removed.",
        ar: "لن يُزال أي شيء آخر.",
    },
    Entry {
        key: "confirm.cleanup.list",
        en: "Unused dependencies that will be removed:",
        ar: "تبعيات غير مستخدمة ستُزال:",
    },
    Entry {
        key: "confirm.data.list",
        en: "These folders of your home move to the Trash:",
        ar: "ستنتقل هذه المجلدات من مجلد المنزل إلى سلة المهملات:",
    },
    Entry {
        key: "confirm.incomplete",
        en: "The package manager cannot show the whole transaction in advance; it may also remove or change other packages.",
        ar: "لا يستطيع مدير الحزم عرض العملية كاملة مسبقاً؛ قد يزيل أو يغيّر حزماً أخرى أيضاً.",
    },
    Entry {
        key: "confirm.warning.risky",
        en: "Warning: {count} of the selected packages are libraries, drivers or dependencies. Other programs may stop working.",
        ar: "تحذير: {count} من الحزم المحددة مكتبات أو تعريفات أو تبعيات. قد تتوقف برامج أخرى عن العمل.",
    },
    Entry {
        key: "confirm.warning.risky.one",
        en: "Warning: 1 of the selected packages is a library, a driver or a dependency. Other programs may stop working.",
        ar: "تحذير: إحدى الحزم المحددة مكتبة أو تعريف أو تبعية. قد تتوقف برامج أخرى عن العمل.",
    },
    Entry {
        key: "confirm.warning.affected",
        en: "Warning: the removal also takes the extra items listed above.",
        ar: "تحذير: ستشمل الإزالة العناصر الإضافية المذكورة أعلاه.",
    },
    Entry {
        key: "confirm.none",
        en: "No command will run.",
        ar: "لن يُنفَّذ أي أمر.",
    },
    Entry {
        key: "confirm.refused",
        en: "The removal was refused: the package manager could not prove that it is safe.",
        ar: "رُفضت الإزالة: لم يتمكن مدير الحزم من إثبات أنها آمنة.",
    },
    Entry {
        key: "confirm.yes",
        en: "Remove",
        ar: "إزالة",
    },
    Entry {
        key: "confirm.cancel",
        en: "Cancel",
        ar: "إلغاء",
    },
    Entry {
        key: "confirm.purge",
        en: "Remove the settings and data as well",
        ar: "إزالة الإعدادات والبيانات أيضاً",
    },
    Entry {
        key: "confirm.deps",
        en: "Clean up the unused dependencies",
        ar: "تنظيف التبعيات غير المستخدمة",
    },
    Entry {
        key: "confirm.cleanup",
        en: "Cleanup options",
        ar: "خيارات التنظيف",
    },
    Entry {
        key: "confirm.note",
        en: "The package manager removes the files it owns. These options also remove the dependencies, settings and data that it would otherwise keep.",
        ar: "مدير الحزم يحذف الملفات التي يملكها. تزيل هذه الخيارات أيضًا التبعيات والإعدادات والبيانات التي كان سيُبقيها.",
    },
    Entry {
        key: "confirm.note.purge",
        en: "The package manager removes the files it owns. This option also removes the settings and the data it would otherwise keep.",
        ar: "مدير الحزم يحذف الملفات التي يملكها. يزيل هذا الخيار أيضًا الإعدادات والبيانات التي كان سيُبقيها.",
    },
    Entry {
        key: "confirm.note.deps",
        en: "The package manager removes the files it owns. This option also removes the dependencies that the removal leaves unused.",
        ar: "مدير الحزم يحذف الملفات التي يملكها. يزيل هذا الخيار أيضًا التبعيات التي تصبح غير مستخدمة بعد الإزالة.",
    },
    Entry {
        key: "confirm.note.home",
        en: "A program in your home moves to the Trash, with its launcher when it has one; a program installed system-wide is removed with the privilege of its folder. This option also moves the folders it left in your home to the Trash.",
        ar: "ينتقل البرنامج الموجود في مجلدك الرئيسي إلى سلة المهملات ومعه مشغّله إن وُجد، أما البرنامج المثبّت على مستوى النظام فيُزال بالصلاحية التي يتطلبها مجلده. يحرّك هذا الخيار أيضًا المجلدات التي تركها في مجلدك الرئيسي إلى سلة المهملات.",
    },
    Entry {
        key: "confirm.note.appdata",
        en: "Flatpak removes the application. This option also moves the settings and data it kept in your home to the Trash.",
        ar: "يزيل Flatpak التطبيق. يحرّك هذا الخيار أيضاً إعداداته وبياناته المحفوظة في مجلدك الرئيسي إلى سلة المهملات.",
    },
    Entry {
        key: "confirm.note.snap",
        en: "Snap removes every revision and the data of the snap by default; this option skips the automatic snapshot.",
        ar: "يزيل Snap كل المراجعات وبيانات الحزمة افتراضيًا؛ يتخطى هذا الخيار النسخة الاحتياطية التلقائية.",
    },
    Entry {
        key: "confirm.frees",
        en: "The selected files take about {size} on the disk; most of it is freed.",
        ar: "تحتل الملفات المحددة نحو {size} على القرص؛ سيُحرَّر معظمها.",
    },
    Entry {
        key: "confirm.frees.label",
        en: "Frees about",
        ar: "يُحرَّر نحو",
    },
    Entry {
        key: "confirm.show_command",
        en: "Show the command that will run",
        ar: "عرض الأمر الذي سيُنفَّذ",
    },
    Entry {
        key: "confirm.hide_command",
        en: "Hide the command",
        ar: "إخفاء الأمر",
    },
    Entry {
        key: "details.hint",
        en: "Tick the boxes of the packages to remove, then press the remove button.",
        ar: "ضع علامة على الحزم التي تريد إزالتها ثم اضغط زر «إزالة».",
    },
    Entry {
        key: "clean.body",
        en: "The packages that nothing needs any more will be removed.",
        ar: "ستُزال الحزم التي لم يعد هناك حاجة إليها.",
    },
    Entry {
        key: "clean.note",
        en: "The package manager decides what is not needed any more.",
        ar: "مدير الحزم هو من يقرّر ما لم يعد هناك حاجة إليه.",
    },
    Entry {
        key: "clean.list",
        en: "These packages will be removed:",
        ar: "ستُزال هذه الحزم:",
    },
    Entry {
        key: "clean.incomplete",
        en: "The list may also name a runtime that flatpak keeps; only the runtimes nothing needs are removed.",
        ar: "قد تتضمن القائمة بيئة تشغيل يحتفظ بها Flatpak؛ لا تُزال إلا بيئات التشغيل التي لا تحتاجها أي حزمة.",
    },
    Entry {
        key: "status.loading",
        en: "Loading the packages…",
        ar: "جارٍ تحميل الحزم…",
    },
    Entry {
        key: "count.shown",
        en: "{shown} shown of {total}",
        ar: "{shown} معروضة من {total}",
    },
    Entry {
        key: "count.all",
        en: "{total} packages",
        ar: "{total} حزمة",
    },
    Entry {
        key: "count.ticked",
        en: "{count} ticked",
        ar: "{count} محدد",
    },
    Entry {
        key: "status.empty",
        en: "No package matches the search.",
        ar: "لا توجد حزمة مطابقة للبحث.",
    },
    Entry {
        key: "table.loading",
        en: "Reading the packages…",
        ar: "جارٍ قراءة الحزم…",
    },
    Entry {
        key: "table.empty",
        en: "No packages found.",
        ar: "لم يُعثر على حزم.",
    },
    Entry {
        key: "table.empty.search",
        en: "No package matches the search.",
        ar: "لا توجد حزمة مطابقة للبحث.",
    },
    Entry {
        key: "table.empty.selected",
        en: "No packages are ticked. Show all packages to tick some.",
        ar: "لا توجد حزم محدّدة. أظهر كل الحزم لتحديد بعضها.",
    },
    Entry {
        key: "status.removed",
        en: "Removed '{}'.",
        ar: "أُزيلت «{}».",
    },
    Entry {
        key: "status.cleaned",
        en: "The cleanup is finished.",
        ar: "انتهى التنظيف.",
    },
    Entry {
        key: "status.nothing",
        en: "There is nothing to clean up.",
        ar: "لا يوجد شيء لتنظيفه.",
    },
    Entry {
        key: "status.no_kernels",
        en: "There are no old kernels to remove.",
        ar: "لا توجد نوى قديمة لإزالتها.",
    },
    Entry {
        key: "status.protected",
        en: "This package is protected and cannot be removed.",
        ar: "هذه الحزمة محمية ولا يمكن إزالتها.",
    },
    Entry {
        key: "status.select_first",
        en: "Tick a package first, or select one from the list.",
        ar: "ضع علامة على حزمة أولاً، أو اختر حزمة من القائمة.",
    },
    Entry {
        key: "error.no_backend",
        en: "This package has no package manager.",
        ar: "لا يوجد مدير حزم لهذه الحزمة.",
    },
    Entry {
        key: "error.failed",
        en: "The operation failed.",
        ar: "فشلت العملية.",
    },
    Entry {
        key: "error.refused",
        en: "The removal of '{}' was refused: it is a protected package.",
        ar: "رُفضت إزالة «{}»: إنها من الحزم المحمية.",
    },
    Entry {
        key: "error.clean.changed",
        en: "The list of packages to clean up changed while the question was open. Nothing was removed.",
        ar: "تغيّرت قائمة الحزم المراد تنظيفها بينما كان السؤال معروضًا. لم يُزل شيء.",
    },
    Entry {
        key: "error.backend.silent",
        en: "A package manager did not answer.",
        ar: "لم يستجب أحد مديري الحزم.",
    },
    Entry {
        key: "error.backend.failed",
        en: "{name}: {error}",
        ar: "{name}: {error}",
    },
    Entry {
        key: "lang.en",
        en: "English",
        ar: "الإنجليزية",
    },
    Entry {
        key: "lang.ar",
        en: "العربية",
        ar: "العربية",
    },
    Entry {
        key: "progress.check",
        en: "checking",
        ar: "جارٍ التحقق",
    },
    Entry {
        key: "progress.resolve",
        en: "resolving dependencies",
        ar: "جارٍ حل التبعيات",
    },
    Entry {
        key: "progress.select",
        en: "selecting what to remove",
        ar: "جارٍ اختيار ما سيُزال",
    },
    Entry {
        key: "progress.remove",
        en: "removing",
        ar: "جارٍ الإزالة",
    },
    Entry {
        key: "progress.clean",
        en: "cleaning up",
        ar: "جارٍ التنظيف",
    },
    Entry {
        key: "progress.done",
        en: "done",
        ar: "تم",
    },
    // The themes the menu names. The keys keep their old names so that the
    // themes people already chose are still found, but the labels shown in
    // the menu do not name the library that draws them.
    Entry {
        key: "theme.raven.dark",
        en: "Deep dark",
        ar: "داكن عميق",
    },
    Entry {
        key: "theme.raven.light",
        en: "Soft light",
        ar: "فاتح ناعم",
    },
    Entry {
        key: "theme.raven.glass.dark",
        en: "Glass dark",
        ar: "زجاجي داكن",
    },
    Entry {
        key: "theme.raven.glass.light",
        en: "Glass light",
        ar: "زجاجي فاتح",
    },
    Entry {
        key: "theme.raven.high_contrast.dark",
        en: "High contrast dark",
        ar: "تباين عالٍ داكن",
    },
    Entry {
        key: "theme.raven.high_contrast.light",
        en: "High contrast light",
        ar: "تباين عالٍ فاتح",
    },
    Entry {
        key: "theme.system.dark",
        en: "System dark",
        ar: "داكن حسب النظام",
    },
    Entry {
        key: "theme.system.light",
        en: "System light",
        ar: "فاتح حسب النظام",
    },
    Entry {
        key: "theme.wallpaper.blue",
        en: "Midnight blue",
        ar: "أزرق منتصف الليل",
    },
    Entry {
        key: "theme.wallpaper.violet",
        en: "Neon violet",
        ar: "بنفسجي نيون",
    },
    Entry {
        key: "theme.wallpaper.teal",
        en: "Deep teal",
        ar: "تركوازي عميق",
    },
    Entry {
        key: "confirm.dependents.title",
        en: "Removal refused",
        ar: "رُفضت الإزالة",
    },
    Entry {
        key: "confirm.dependents.body",
        en: "This removal is not allowed: it would also remove programs you did not select.",
        ar: "لا يُسمح بهذه الإزالة: ستُزيل أيضاً برامج لم تخترها.",
    },
    Entry {
        key: "confirm.note.deps.list",
        en: "This option also removes these unused dependencies:",
        ar: "يزيل هذا الخيار أيضاً هذه التبعيات غير المستخدمة:",
    },
    Entry {
        key: "confirm.note.deps.none",
        en: "This option is on, but this program leaves no unused dependency.",
        ar: "هذا الخيار مفعّل، لكن هذا البرنامج لا يترك أي تبعية غير مستخدمة.",
    },
    Entry {
        key: "kernels.summary.named",
        en: "{} kernel packages will be removed: {}. The commands below name them exactly.",
        ar: "ستُزال {} حزمة من حزم النواة: {}. تذكر الأوامر أدناه أسماءها بالضبط.",
    },
    Entry {
        key: "kernels.running",
        en: "The running kernel is {}. It is never offered.",
        ar: "النواة المُشغّلة هي {}. لا تُعرض أبداً.",
    },
    Entry {
        key: "confirm.kept_broken",
        en: "These programs stay installed but may stop working, because a program they need was removed:",
        ar: "هذه البرامج تبقى مثبتة لكن قد تتوقف عن العمل، لأن برنامجاً تحتاجه قد أُزيل:",
    },
    Entry {
        key: "settings.backdrop",
        en: "Glass backdrop",
        ar: "خلفية الزجاج",
    },
    Entry {
        key: "settings.backdrop.wallpaper",
        en: "Theme wallpaper",
        ar: "ورق جدران الثيم",
    },
    Entry {
        key: "settings.backdrop.desktop",
        en: "Desktop blur (Vulkan)",
        ar: "ضباب سطح المكتب (فولكان)",
    },
    Entry {
        key: "action.history",
        en: "History",
        ar: "السجل",
    },
    Entry {
        key: "history.title",
        en: "Removal history",
        ar: "سجل عمليات الحذف",
    },
    Entry {
        key: "history.empty",
        en: "Nothing has been removed yet.",
        ar: "لم يُزل أي شيء بعد.",
    },
    Entry {
        key: "history.clear",
        en: "Clear history",
        ar: "مسح السجل",
    },
    Entry {
        key: "error.advice.running",
        en: "Another removal is already running. Wait for it to finish, then try again.",
        ar: "هناك عملية إزالة أخرى قيد التنفيذ. انتظر حتى تنتهي ثم حاول مرة أخرى.",
    },
    Entry {
        key: "error.advice.disk",
        en: "The disk is full. Free some space, then try again.",
        ar: "القرص ممتلئ. حرّر بعض المساحة ثم حاول مرة أخرى.",
    },
    Entry {
        key: "error.advice.snap",
        en: "Snap is already applying another change. Wait for it to finish, then try again.",
        ar: "يقوم Snap بتطبيق تغيير آخر الآن. انتظر حتى ينتهي ثم حاول مرة أخرى.",
    },
    Entry {
        key: "error.advice.permission",
        en: "The system refused the privilege request. Approve the authentication prompt, or run the command in a terminal as root.",
        ar: "رفض النظام طلب الصلاحية. وافق على نافذة المصادقة، أو نفّذ الأمر في طرفية بصلاحية الجذر.",
    },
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
];

// A row of the generated table belongs to exactly one text of this table.
const _: () = assert!(TRANSLATIONS.len() == STRINGS.len());

/// The column of the language in use. English is the first one.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// The thirty languages the program can show.
pub fn languages() -> &'static [Language] {
    LANGUAGES
}

/// True when a language reads from right to left.
///
/// Raven mirrors its own window from the language code; this copy of the
/// table lets the program check a code before it is handed to the library.
#[allow(dead_code)]
pub fn is_rtl(code: &str) -> bool {
    LANGUAGES
        .iter()
        .any(|language| language.code == code && language.rtl)
}

/// The code of the language in use.
pub fn current_code() -> &'static str {
    LANGUAGES[CURRENT.load(Ordering::Relaxed)].code
}

/// Find a language by its code, accepting a regional form such as `pt-BR`
/// and the bare `zh` of a Chinese locale.
fn find(code: &str) -> Option<usize> {
    if let Some(index) = LANGUAGES
        .iter()
        .position(|language| language.code.eq_ignore_ascii_case(code))
    {
        return Some(index);
    }
    let base = code.split(['-', '_']).next().unwrap_or("");
    if let Some(index) = LANGUAGES
        .iter()
        .position(|language| language.code.eq_ignore_ascii_case(base))
    {
        return Some(index);
    }
    if base.eq_ignore_ascii_case("zh") {
        return LANGUAGES
            .iter()
            .position(|language| language.code == "zh-CN");
    }
    None
}

/// Load a language without asking Raven to change it.
///
/// Raven sends a message when it changes its language; the message arrives
/// through `on_language_changed`, which calls this function. Keeping the two
/// steps apart avoids a question that answers itself.
pub fn sync_current() {
    let code = unsafe {
        let pointer = Rlocale_get_language();
        if pointer.is_null() {
            ""
        } else {
            std::ffi::CStr::from_ptr(pointer).to_str().unwrap_or("")
        }
    };
    if let Some(index) = find(code) {
        CURRENT.store(index, Ordering::Relaxed);
    }
}

/// Choose a language. Raven then tells the window, through its callback, to
/// redraw itself and the settings file is written there.
pub fn select(code: &str) {
    let index = find(code).unwrap_or(0);
    CURRENT.store(index, Ordering::Relaxed);
    let code = cstr(LANGUAGES[index].code);
    unsafe {
        Rlocale_set_language(code.as_ptr());
    }
}

/// The text of a key, in the language of the moment.
///
/// A text that a language does not translate is written in English. A key
/// that is not in the table at all is empty: a missing text is visible but
/// harmless.
pub fn get(key: &str) -> &'static str {
    let Some(index) = STRINGS.iter().position(|entry| entry.key == key) else {
        return "";
    };
    let row = TRANSLATIONS[index];
    let column = CURRENT.load(Ordering::Relaxed).min(row.len() - 1);
    if row[column].is_empty() {
        entry_or_empty(index)
    } else {
        row[column]
    }
}

fn entry_or_empty(index: usize) -> &'static str {
    STRINGS.get(index).map(|entry| entry.en).unwrap_or("")
}

/// Quote one field of the CSV that Raven reads.
fn csv_field(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

/// Register every text in the translation tables of Raven.
///
/// One CSV is handed to the library instead of thousands of single calls:
/// the window then reads the table already complete, and every widget whose
/// text is written `@key` follows the language from the first frame on.
pub fn register() {
    let mut csv = String::with_capacity(24_000);
    csv.push_str("key");
    for language in LANGUAGES {
        csv.push(',');
        csv.push_str(&csv_field(language.code));
    }
    csv.push('\n');
    for (entry, row) in STRINGS.iter().zip(TRANSLATIONS) {
        csv.push_str(&csv_field(entry.key));
        for value in *row {
            csv.push(',');
            csv.push_str(&csv_field(value));
        }
        csv.push('\n');
    }
    unsafe {
        Rlocale_set_fallback_language(cstr("en").as_ptr());
        if Rlocale_load_csv_from_memory(csv.as_ptr() as *const std::os::raw::c_char, csv.len()) < 0
        {
            // The table is still usable from `get`, so a bad CSV must not
            // stop the window from opening.
            eprintln!("vanish-buster-gui: the translation table was not loaded");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu offers thirty languages, and every text has one cell for
    /// each of them.
    #[test]
    fn thirty_languages_cover_every_text() {
        assert_eq!(languages().len(), 30);
        assert_eq!(TRANSLATIONS.len(), STRINGS.len());
        for (row, entry) in TRANSLATIONS.iter().zip(STRINGS) {
            assert_eq!(row.len(), 30);
            assert!(!row[0].is_empty(), "every text has English");
            assert_eq!(row[0], entry.en, "English cell of {}", entry.key);
            assert_eq!(row[1], entry.ar, "Arabic cell of {}", entry.key);
            assert!(
                row.iter().all(|cell| !cell.is_empty()),
                "{} is not translated in every language",
                entry.key
            );
        }
    }

    /// A regional locale still selects one of the thirty languages.
    #[test]
    fn a_regional_code_finds_its_language() {
        assert_eq!(find("pt-BR"), Some(5));
        assert_eq!(find("zh"), Some(2));
        assert_eq!(find("de_DE"), Some(10));
        assert_eq!(find("not-a-language"), None);
    }

    /// The languages that read right to left are the ones Raven mirrors.
    #[test]
    fn the_right_to_left_languages_are_marked() {
        for code in ["ar", "ur", "fa"] {
            assert!(is_rtl(code));
        }
        for code in ["en", "zh-CN", "es", "hi"] {
            assert!(!is_rtl(code));
        }
    }

    /// Product names are not words to translate: a package manager must name
    /// the same source in every language or the user cannot find it again.
    #[test]
    fn proper_names_are_the_same_in_every_language() {
        for key in [
            "app.title",
            "source.apt",
            "source.flatpak",
            "source.snap",
            "source.yum",
            "source.apk",
        ] {
            let position = STRINGS.iter().position(|entry| entry.key == key).unwrap();
            let row = TRANSLATIONS[position];
            assert!(
                row.iter().all(|cell| *cell == row[0]),
                "{key} was translated"
            );
        }
    }

    /// Editing an English text used to leave the old sentence in the other
    /// columns. A retired sentence is never a translation, whatever the
    /// language: the table must be updated in the same change as the source.
    #[test]
    fn no_language_keeps_a_retired_sentence() {
        const RETIRED: &[&str] = &[
            "The renderer is chosen when the window starts; the change takes effect after a restart.",
        ];
        for (entry, row) in STRINGS.iter().zip(TRANSLATIONS) {
            for (index, cell) in row.iter().enumerate().skip(1) {
                assert!(
                    !RETIRED.contains(cell),
                    "{} still has the retired text in {}",
                    entry.key,
                    languages()[index].code
                );
            }
        }
    }

    /// French used to call a software package a subscription (`forfait`) or a
    /// parcel (`colis`), which changes what the window promises to remove.
    #[test]
    fn french_names_packages_as_packages() {
        for (entry, row) in STRINGS.iter().zip(TRANSLATIONS) {
            let french = row[11].to_lowercase();
            assert!(!french.contains("forfait"), "{}: forfait", entry.key);
            assert!(!french.contains("colis"), "{}: colis", entry.key);
        }
    }
}

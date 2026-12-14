//! The printed forms of the CLI: package details, the removal preview,
//! the ambiguous-name messages and the JSON list document.
//!
//! Kept apart from the argument parser and the command dispatch, which
//! decide what runs; this module only decides how it is shown.

use crate::backends::{self, Backend};
use crate::json;
use crate::pkg::{Package, RemoveOpts};
use crate::safety;
use crate::ui;

/// Print the details of a package.
pub(super) fn print_details(pkg: &Package) {
    let label = |k: &str| ui::dim(k);
    let shown = if pkg.display.is_empty() {
        &pkg.name
    } else {
        &pkg.display
    };
    println!("{} {}", label("Package   :"), ui::bold(shown));
    if !pkg.version.is_empty() && pkg.version != "-" {
        println!("{} {}", label("Version   :"), pkg.version);
    }
    if !pkg.arch.is_empty() {
        println!("{} {}", label("Arch      :"), pkg.arch);
    }
    if pkg.removal_spec() != shown {
        println!("{} {}", label("Identifier:"), pkg.removal_spec());
    }
    println!("{} {}", label("Backend   :"), pkg.backend);
    if !pkg.description.is_empty() {
        println!("{} {}", label("Summary   :"), pkg.description);
    }
    if pkg.size_kb > 0 {
        println!("{} {}", label("Size      :"), ui::human_size(pkg.size_kb));
    }
    if !pkg.origin.is_empty() {
        println!("{} {}", label("Origin    :"), pkg.origin);
    }
    // The reason of the installation is noise for a package that cannot be
    // removed: the protection explains why it is there.
    if pkg.auto && !pkg.is_protected() {
        println!(
            "{} {}",
            label("Reason    :"),
            ui::dim(ui::tr("installed as a dependency", "مثبتة كاعتماد"))
        );
    }
    if let Some(path) = &pkg.path {
        println!("{} {}", label("Path      :"), path);
    }
    if let Some(reason) = &pkg.protected_reason {
        // Only the essential packages are protected; the others carry a
        // warning and stay removable.
        let label = if pkg.is_protected() {
            ui::tr("Protected :", "محمية    :")
        } else {
            ui::tr("Warning   :", "تحذير     :")
        };
        println!("{} {}", label, ui::yellow(reason));
    }
}

/// Show the whole transaction of one backend.
///
/// The cleanup list is kept apart from the packages the package manager has
/// to remove with the chosen ones: one is a consequence of the removal, the
/// other is the optional unused-dependency cleanup. The command is always
/// shown, because that is what really runs.
pub(super) fn print_removal_preview(
    backend: &dyn Backend,
    preview: &backends::RemovalPreview,
    selected: &[Package],
    opts: RemoveOpts,
) {
    let belongs_to_selection = |id: &str| {
        selected
            .iter()
            .any(|pkg| pkg.name == id || pkg.display == id || pkg.removal_spec() == id)
    };
    let cleanup: Vec<&String> = preview
        .cleanup
        .iter()
        .filter(|id| !belongs_to_selection(id))
        .collect();
    let extras: Vec<&String> = preview
        .affected
        .iter()
        .filter(|id| !belongs_to_selection(id) && !cleanup.contains(id))
        .collect();

    if !extras.is_empty() {
        // Not "the package manager" on purpose: a file-based backend has
        // none, and its own file and launcher are listed here too.
        let title = ui::tr("The removal will also take:", "ستشمل الإزالة أيضاً:");
        println!("{}", ui::dim(title));
        for name in extras {
            println!("  - {name}");
        }
    }
    if !preview.kept_broken.is_empty() {
        let title = ui::tr(
            "These programs stay installed but may stop working, because a program they need was removed:",
            "هذه البرامج تبقى مثبتة لكن قد تتوقف عن العمل، لأن برنامجاً تحتاجه قد أُزيل:",
        );
        println!("{}", ui::dim(title));
        for name in &preview.kept_broken {
            println!("  - {name}");
        }
    }
    if !preview.dependents.is_empty() {
        // These are other installed programs, not dependencies of the
        // choice. The removal is refused; the list says what it would take.
        let title = ui::tr(
            "Programs that need the selection and will be removed with it:",
            "البرامج التي تعتمد على الاختيار وستُزال معه:",
        );
        println!("{}", ui::dim(title));
        for name in &preview.dependents {
            println!("  - {name}");
        }
    }
    if !cleanup.is_empty() {
        let title = ui::tr(
            "Unused dependencies that will be removed:",
            "اعتماديات غير مستخدمة ستُزال:",
        );
        println!("{}", ui::dim(title));
        for name in cleanup {
            println!("  - {name}");
        }
    }
    if !preview.paths.is_empty() {
        let title = ui::tr(
            "These folders of your home move to the Trash:",
            "هذه المجلدات من مجلدك الرئيسي تنتقل إلى سلة المهملات:",
        );
        println!("{}", ui::dim(title));
        for path in &preview.paths {
            println!("  - {path}");
        }
    }
    if !preview.complete {
        let warning = ui::tr(
            "The package manager cannot show the whole transaction in advance; it may also remove or change other packages.",
            "لا يستطيع مدير الحزم عرض العملية كاملة مسبقاً؛ قد يزيل أو يغيّر حزماً أخرى أيضاً.",
        );
        ui::warn(warning);
    }
    if opts.purge {
        match backend.id() {
            "snap" => {
                let note = ui::tr(
                    "Snap removes all revisions and the data of a snap by default; --purge only skips the automatic snapshot.",
                    "يزيل Snap كل المراجعات وبيانات الحزمة افتراضياً؛ لا يُلغي --purge إلا اللقطة التلقائية.",
                );
                ui::info(note);
            }
            "dnf" | "yum" | "zypper" => {
                let note = ui::tr(
                    "This package manager has no separate purge step; it removes the files it owns. The folders of the program in your home move to the Trash.",
                    "لا يملك مدير الحزم هذا خطوة تطهير منفصلة؛ يزيل الملفات التي يملكها فقط. مجلدات البرنامج في مجلدك الرئيسي تنتقل إلى سلة المهملات.",
                );
                ui::info(note);
            }
            "appimage" | "manual" => {
                let note = ui::tr(
                    "A program in your home moves to the Trash with its launcher when it has one; a program installed system-wide is removed with the privilege of its folder. The folders it left in your home also move to the Trash.",
                    "ينتقل البرنامج الموجود في مجلدك الرئيسي إلى سلة المهملات ومعه مشغّله إن وُجد، ويُزال البرنامج المثبّت على مستوى النظام بصلاحية مجلده. تنتقل أيضاً المجلدات التي تركها في مجلدك الرئيسي إلى سلة المهملات.",
                );
                ui::info(note);
            }
            _ => {
                let note = ui::tr(
                    "The package manager removes the files and configuration it owns; the folders of the program in your home move to the Trash.",
                    "يزيل مدير الحزم الملفات والإعدادات التي يملكها؛ ومجلدات البرنامج في مجلدك الرئيسي تنتقل إلى سلة المهملات.",
                );
                ui::info(note);
            }
        }
    }
    println!("{}", ui::dim(ui::tr("Command:", "الأمر:")));
    for command in &preview.commands {
        println!("  {command}");
    }
    println!();
}

/// Message shown when a name matches packages in several package managers.
pub(super) fn ambiguous_message(name: &str, found: &[&Package]) -> String {
    let mut msg = format!("'{name}' exists in more than one package manager:\n");
    for p in found {
        msg.push_str(&format!(
            "  {:<9} {:<42} {}\n",
            p.backend,
            p.label(),
            p.removal_spec()
        ));
    }
    msg.push_str("Use --backend <id> to choose one.");
    msg
}

/// Message shown when a name matches more than one installed package of the
/// same package manager: two kernel versions, two architectures of a
/// multilib library, or several packages found by a substring.
pub(super) fn ambiguous_package_message(name: &str, found: &[&Package]) -> String {
    let mut msg = format!("'{name}' names more than one installed package:\n");
    for p in found {
        msg.push_str(&format!(
            "  {:<9} {:<42} {}\n",
            p.backend,
            p.label(),
            p.removal_spec()
        ));
    }
    msg.push_str("Use one of the exact identifiers above.");
    msg
}

/// Serialize packages as JSON.
pub(super) fn packages_json(packages: &[Package]) -> String {
    let items: Vec<String> = packages
        .iter()
        .map(|p| {
            format!(
                "{{{}}}",
                [
                    format!("\"name\":{}", json::string(&p.name)),
                    format!("\"display\":{}", json::string(&p.display)),
                    format!("\"native_id\":{}", json::string(p.removal_spec())),
                    format!("\"arch\":{}", json::string(&p.arch)),
                    format!("\"version\":{}", json::string(&p.version)),
                    format!("\"backend\":{}", json::string(p.backend)),
                    format!("\"description\":{}", json::string(&p.description)),
                    format!("\"size_kb\":{}", json::number(p.size_kb)),
                    format!("\"auto\":{}", json::boolean(p.auto)),
                    format!("\"protected\":{}", json::boolean(p.is_protected())),
                    format!(
                        "\"warning\":{}",
                        json::boolean(safety::removal_warning(p).is_some())
                    ),
                    format!(
                        "\"kind\":\"{}\"",
                        match safety::kind(p) {
                            safety::Kind::Essential => "essential",
                            safety::Kind::Driver => "driver",
                            safety::Kind::Library => "library",
                            safety::Kind::Dependency => "dependency",
                            safety::Kind::Application => "application",
                        }
                    ),
                    format!(
                        "\"protected_reason\":{}",
                        match (p.is_protected(), &p.protected_reason) {
                            (true, Some(r)) => json::string(r),
                            _ => json::null(),
                        }
                    ),
                    format!(
                        "\"warning_reason\":{}",
                        match safety::removal_warning(p) {
                            Some(r) => json::string(&r),
                            None => json::null(),
                        }
                    ),
                    format!("\"origin\":{}", json::string(&p.origin)),
                    format!(
                        "\"path\":{}",
                        match &p.path {
                            Some(v) => json::string(v),
                            None => json::null(),
                        }
                    ),
                ]
                .join(",")
            )
        })
        .collect();
    format!("{{\"packages\":[{}]}}", items.join(","))
}

//! Command line interface: argument parsing and command dispatch.

use std::io::{IsTerminal, Write};

use crate::backends::{self, Backend};
use crate::errors;
use crate::json;
use crate::picker::{self, Selection};
use crate::pkg::{GlobalOpts, Package, RemoveOpts};
use crate::safety;
use crate::t;
use crate::ui;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Print a failure with its cause and next step, when one is known.
///
/// The raw output comes first and is never replaced: the exact words of the
/// package manager are the evidence. The second line is the short advice.
fn report_failure(raw: &str) {
    ui::err(raw);
    if let Some(advice) = errors::explain(raw) {
        ui::info(ui::tr(advice.en, advice.ar));
    }
}

/// The requested operation.
#[derive(Clone, Debug)]
enum Command {
    Help,
    Version,
    Interactive,
    List(Option<String>),
    Search(String),
    Info(String),
    Remove { names: Vec<String>, purge: bool },
    Clean,
    History,
    HistoryClear,
    Backends,
}

/// Parsed command line.
struct Args {
    command: Command,
    opts: GlobalOpts,
    yes: bool,
    deps: bool,
}

/// Entry point for the CLI.
pub fn run(argv: &[String]) -> Result<i32, String> {
    let args = parse(argv)?;
    ui::init_lang(args.opts.lang.as_deref());
    ui::set_color(if args.opts.no_color {
        Some(false)
    } else {
        None
    });

    match args.command.clone() {
        Command::Help => {
            print_help();
            Ok(0)
        }
        Command::Version => {
            println!("vanish-buster {VERSION}");
            Ok(0)
        }
        Command::Backends => cmd_backends(&args.opts),
        Command::List(filter) => cmd_list(&args.opts, filter),
        Command::Search(q) => cmd_list(&args.opts, Some(q)),
        Command::Info(name) => cmd_info(&args.opts, &name),
        Command::Remove { names, purge } => cmd_remove(&args, names, purge),
        Command::Clean => cmd_clean(&args),
        Command::History => cmd_history(&args),
        Command::HistoryClear => cmd_history_clear(&args.opts),
        Command::Interactive => cmd_interactive(&args),
    }
}

// ---------------------------------------------------------------- arguments

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut opts = GlobalOpts::default();
    let mut yes = false;
    let mut deps = false;
    let mut purge = false;
    let mut positional: Vec<String> = Vec::new();
    let mut first: Option<String> = None;

    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        match a {
            "-h" | "--help" => {
                return Ok(Args {
                    command: Command::Help,
                    opts,
                    yes,
                    deps,
                })
            }
            "-V" | "--version" => {
                return Ok(Args {
                    command: Command::Version,
                    opts,
                    yes,
                    deps,
                })
            }
            "--json" => opts.json = true,
            "--dry-run" => opts.dry_run = true,
            "--no-color" => opts.no_color = true,
            "--all" | "-a" => opts.all = true,
            "-y" | "--yes" => yes = true,
            "--deps" => deps = true,
            "-p" | "--purge" => purge = true,
            "--lang" => {
                i += 1;
                let v = argv
                    .get(i)
                    .ok_or_else(|| "--lang requires a language code".to_string())?;
                opts.lang = Some(v.clone());
            }
            "-b" | "--backend" => {
                i += 1;
                let v = argv
                    .get(i)
                    .ok_or_else(|| "--backend requires a value".to_string())?;
                opts.backends.push(v.clone());
            }
            other if other.starts_with("--lang=") => {
                opts.lang = Some(other["--lang=".len()..].to_string());
            }
            other if other.starts_with("--backend=") => {
                opts.backends.push(other["--backend=".len()..].to_string());
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(format!("unknown option '{other}'"));
            }
            other => {
                if first.is_none() && positional.is_empty() {
                    first = Some(other.to_string());
                } else {
                    positional.push(other.to_string());
                }
            }
        }
        i += 1;
    }

    let command = match first.as_deref() {
        None => Command::Interactive,
        Some("help") => Command::Help,
        Some("version") => Command::Version,
        Some("list") | Some("ls") => {
            let filter = positional.join(" ");
            Command::List((!filter.is_empty()).then_some(filter))
        }
        Some("search") | Some("find") => {
            let q = positional.join(" ");
            if q.is_empty() {
                return Err("search requires a query".to_string());
            }
            Command::Search(q)
        }
        Some("info") | Some("show") => {
            let n = positional.join(" ");
            if n.is_empty() {
                return Err("info requires a package name".to_string());
            }
            Command::Info(n)
        }
        Some("remove") | Some("rm") | Some("uninstall") => Command::Remove {
            names: positional,
            purge,
        },
        Some("purge") => Command::Remove {
            names: positional,
            purge: true,
        },
        Some("clean") | Some("autoremove") => Command::Clean,
        Some("history") | Some("log") => {
            if positional.iter().any(|word| word == "clear") {
                Command::HistoryClear
            } else {
                Command::History
            }
        }
        Some("backends") | Some("env") => Command::Backends,
        // An unknown first word is treated as a package name, so that
        // `vanish-buster firefox` simply removes firefox.
        Some(name) => {
            let mut names = vec![name.to_string()];
            names.extend(positional);
            Command::Remove { names, purge }
        }
    };

    if matches!(&command, Command::Remove { names, .. } if names.is_empty()) {
        return Err("remove requires at least one package name".to_string());
    }

    Ok(Args {
        command,
        opts,
        yes,
        deps,
    })
}

// ------------------------------------------------------------------ helpers

/// The backends selected by the user, or all detected ones.
fn select_backends(opts: &GlobalOpts) -> Result<Vec<Box<dyn Backend>>, String> {
    let all = backends::all();
    if opts.backends.is_empty() {
        let detected: Vec<Box<dyn Backend>> = all.into_iter().filter(|b| b.available()).collect();
        if detected.is_empty() {
            return Err("no supported package manager was found on this system".to_string());
        }
        return Ok(detected);
    }

    let mut pool = backends::all();
    let mut selected: Vec<Box<dyn Backend>> = Vec::new();
    for id in &opts.backends {
        let idx = pool
            .iter()
            .position(|b| b.id() == id)
            .ok_or_else(|| format!("unknown backend '{id}'"))?;
        let b = pool.remove(idx);
        if !b.available() {
            return Err(format!(
                "backend '{id}' is not available on this system ({})",
                b.label()
            ));
        }
        selected.push(b);
    }
    Ok(selected)
}

/// Collect every package from the selected backends.
fn gather(backends: &[Box<dyn Backend>]) -> (Vec<Package>, Vec<String>) {
    let mut packages = Vec::new();
    let mut warnings = Vec::new();
    for b in backends {
        match b.list() {
            Ok(list) => packages.extend(list),
            Err(e) => warnings.push(format!("{}: {e}", b.label())),
        }
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    (packages, warnings)
}

/// Report the backends that failed to answer.
///
/// A warning is a diagnostic, not part of the answer: in JSON mode it goes to
/// standard error so that standard output stays one valid document.
fn report_warnings(warnings: &[String], json: bool) {
    for warning in warnings {
        if json {
            eprintln!("! {warning}");
        } else {
            ui::warn(warning);
        }
    }
}

/// Find packages matching a user supplied name.
///
/// An exact name, display name or removal identifier wins over a substring:
/// `vanish-buster info kernel` must show the kernel packages, not `kernel-core` and
/// `kernel-modules`. The display name is `name.arch` for multilib packages, so
/// the two rows can be chosen apart; the removal identifier is a NEVRA when
/// two installed versions share a name.
fn lookup<'a>(name: &str, packages: &'a [Package]) -> Vec<&'a Package> {
    let exact: Vec<&Package> = packages
        .iter()
        .filter(|p| p.matches_exactly(name))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let ci: Vec<&Package> = packages
        .iter()
        .filter(|p| p.matches_exactly_ignore_case(name))
        .collect();
    if !ci.is_empty() {
        return ci;
    }
    let needle = name.to_lowercase();
    packages
        .iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&needle)
                || p.display.to_lowercase().contains(&needle)
                || p.removal_spec().to_lowercase().contains(&needle)
        })
        .collect()
}

/// Resolve one command-line name to exactly one installed package.
///
/// A plain name that selects two installed versions or two architectures is
/// refused: silently picking the first would remove the wrong kernel or the
/// wrong multilib package. The message names the exact identifiers that work.
fn resolve_target(name: &str, packages: &[Package]) -> Result<Package, String> {
    let found = lookup(name, packages);
    if found.is_empty() {
        return Err(format!("package '{name}' was not found"));
    }

    let backends_hit: Vec<&str> = found
        .iter()
        .map(|p| p.backend)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if backends_hit.len() > 1 {
        return Err(ambiguous_message(name, &found));
    }

    // The same installed package can be reached by its name, its display
    // name and its identifier; it is still one target.
    let mut unique: Vec<&Package> = Vec::new();
    for package in found {
        if !unique
            .iter()
            .any(|seen| seen.identity() == package.identity())
        {
            unique.push(package);
        }
    }
    if unique.len() > 1 {
        return Err(ambiguous_package_message(name, &unique));
    }
    Ok(unique[0].clone())
}

/// Ask the user for confirmation.
fn confirm(prompt: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{prompt} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Print the details of a package.
fn print_details(pkg: &Package) {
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
fn print_removal_preview(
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

// ----------------------------------------------------------------- commands

fn cmd_backends(opts: &GlobalOpts) -> Result<i32, String> {
    let all = backends::all();
    if opts.json {
        let items: Vec<String> = all
            .iter()
            .map(|b| {
                format!(
                    "{{{}}}",
                    [
                        format!("\"id\":{}", json::string(b.id())),
                        format!("\"label\":{}", json::string(b.label())),
                        format!("\"available\":{}", json::boolean(b.available())),
                    ]
                    .join(",")
                )
            })
            .collect();
        println!("{{\"backends\":[{}]}}", items.join(","));
        return Ok(0);
    }

    let title = ui::tr("Detected package ecosystems", "بيئات الحزم المكتشفة");
    ui::header(title);
    for b in &all {
        let state = if b.available() {
            ui::green("available")
        } else {
            ui::dim("not found")
        };
        println!("  {:<10} {:<36} {}", ui::bold(b.id()), b.label(), state);
    }
    Ok(0)
}

fn cmd_list(opts: &GlobalOpts, query: Option<String>) -> Result<i32, String> {
    let backends = select_backends(opts)?;
    let (packages, warnings) = gather(&backends);
    report_warnings(&warnings, opts.json);

    let mut filtered: Vec<Package> = packages
        .into_iter()
        .filter(|p| opts.all || !p.auto)
        .collect();

    if let Some(q) = &query {
        let needle = q.to_lowercase();
        filtered.retain(|p| {
            p.name.to_lowercase().contains(&needle)
                || p.display.to_lowercase().contains(&needle)
                || p.removal_spec().to_lowercase().contains(&needle)
                || p.description.to_lowercase().contains(&needle)
        });
    }

    if opts.json {
        println!("{}", packages_json(&filtered));
        return Ok(0);
    }

    if filtered.is_empty() {
        let msg = ui::tr("No matching packages found.", "لا توجد حزم مطابقة.");
        ui::info(msg);
        return Ok(0);
    }

    // Group by backend, keeping the backend order stable.
    for b in &backends {
        let group: Vec<&Package> = filtered.iter().filter(|p| p.backend == b.id()).collect();
        if group.is_empty() {
            continue;
        }
        println!();
        ui::header(&format!("{}  ({})", b.label(), group.len()));
        let mut table = ui::Table::new(&["NAME", "ARCH", "VERSION", "SIZE", "SUMMARY"]);
        for p in group {
            table.push(vec![
                p.display.clone(),
                p.arch.clone(),
                p.version.clone(),
                ui::human_size(p.size_kb),
                p.description.clone(),
            ]);
        }
        print!("{}", table.render());
    }

    let total = filtered.len();
    println!();
    let note = t!(
        "{total} package(s). Use --all to include dependencies.",
        "{total} حزمة. استخدم --all لإظهار الاعتماديات."
    );
    ui::info(&note);
    Ok(0)
}

fn cmd_info(opts: &GlobalOpts, name: &str) -> Result<i32, String> {
    let backends = select_backends(opts)?;
    let (packages, warnings) = gather(&backends);
    report_warnings(&warnings, opts.json);
    let found = lookup(name, &packages);

    if found.is_empty() {
        return Err(format!("package '{name}' was not found"));
    }
    let backends_hit: Vec<&str> = found
        .iter()
        .map(|p| p.backend)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if backends_hit.len() > 1 {
        return Err(ambiguous_message(name, &found));
    }

    if opts.json {
        let owned: Vec<Package> = found.iter().map(|p| (*p).clone()).collect();
        println!("{}", packages_json(&owned));
        return Ok(0);
    }
    for pkg in &found {
        print_details(pkg);
        println!();
    }
    Ok(0)
}

fn cmd_remove(args: &Args, names: Vec<String>, purge: bool) -> Result<i32, String> {
    let backends = select_backends(&args.opts)?;
    let (packages, warnings) = gather(&backends);
    report_warnings(&warnings, args.opts.json);

    let mut targets: Vec<Package> = Vec::new();
    for name in &names {
        let target = resolve_target(name, &packages)?;
        if !targets
            .iter()
            .any(|seen| seen.identity() == target.identity())
        {
            targets.push(target);
        }
    }

    // The command line enforces the same rule as the graphical interface:
    // a system-critical package is never removed, even with --yes.
    if let Some(pkg) = targets.iter().find(|pkg| pkg.is_protected()) {
        let reason = pkg
            .protected_reason
            .clone()
            .unwrap_or_else(|| ui::tr("system-critical package", "حزمة نظام حرجة").to_string());
        return Err(format!(
            "{}: {reason}",
            t!(
                "'{}' is protected and cannot be removed",
                "'{}' محمية ولا يمكن إزالتها",
                pkg.display
            )
        ));
    }

    // A library, a driver or a dependency is not blocked: it is the user's
    // decision. The warning says what may break, before anything runs.
    for pkg in &targets {
        if safety::removal_warning(pkg).is_some() {
            let warning = t!(
                "Warning: '{}' is a library, a driver or a dependency. Removing it may affect other programs; the choice is yours.",
                "تحذير: «{}» مكتبة أو تعريف أو اعتمادية. قد تؤثر إزالتها على برامج أخرى؛ القرار لك.",
                pkg.display
            );
            ui::warn(&warning);
        }
    }

    // The packages of one package manager are shown and removed together:
    // the removal of several packages is one transaction, and apt must be
    // asked once for all of them.
    let mut groups: Vec<(&str, Vec<Package>)> = Vec::new();
    for package in &targets {
        match groups.iter_mut().find(|(id, _)| *id == package.backend) {
            Some((_, list)) => list.push(package.clone()),
            None => groups.push((package.backend, vec![package.clone()])),
        }
    }

    let opts = RemoveOpts {
        purge,
        deps: args.deps,
        assume_yes: args.yes,
    };

    // Show what will happen before doing anything. A JSON caller reads one
    // document instead: the same data, including the programs that will stay
    // installed with a broken dependency.
    struct RemovalView {
        backend: String,
        label: String,
        packages: Vec<String>,
        commands: Vec<String>,
        affected: Vec<String>,
        dependents: Vec<String>,
        kept_broken: Vec<String>,
        cleanup: Vec<String>,
        complete: bool,
    }
    let mut views: Vec<RemovalView> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut refused = false;
    for (id, group) in &groups {
        let backend = backends
            .iter()
            .find(|b| b.id() == *id)
            .ok_or_else(|| format!("no backend for '{id}'"))?;
        if !args.opts.json {
            for pkg in group {
                print_details(pkg);
            }
        }

        match backends::preview_with_data(backend.as_ref(), group, opts) {
            Ok(preview) => {
                if args.opts.json {
                    views.push(RemovalView {
                        backend: backend.id().to_string(),
                        label: backend.label().to_string(),
                        packages: group.iter().map(|pkg| pkg.name.clone()).collect(),
                        commands: preview.commands.clone(),
                        affected: preview.affected.clone(),
                        dependents: preview.dependents.clone(),
                        kept_broken: preview.kept_broken.clone(),
                        cleanup: preview.cleanup.clone(),
                        complete: preview.complete,
                    });
                } else {
                    print_removal_preview(backend.as_ref(), &preview, group, opts);
                }
                if !preview.dependents.is_empty() {
                    refused = true;
                    let names = group
                        .iter()
                        .map(|pkg| pkg.label())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let msg = t!(
                        "The removal of '{}' is refused: these programs need it and would be removed with it: {}",
                        "رُفضت إزالة '{}': هذه البرامج تعتمد عليها وستُزال معها: {}",
                        names,
                        preview.dependents.join(", ")
                    );
                    if args.opts.json {
                        errors.push(msg);
                    } else {
                        ui::err(&msg);
                    }
                }
            }
            Err(e) => {
                refused = true;
                errors.push(e.clone());
                if !args.opts.json {
                    ui::err(&e);
                }
            }
        }
    }

    if args.opts.json {
        let entries: Vec<String> = views
            .iter()
            .map(|view| {
                format!(
                    "{{\"backend\":{},\"label\":{},\"packages\":{},\"commands\":{},\"affected\":{},\"dependents\":{},\"kept_broken\":{},\"cleanup\":{},\"complete\":{}}}",
                    json::string(&view.backend),
                    json::string(&view.label),
                    json::string_array(&view.packages),
                    json::string_array(&view.commands),
                    json::string_array(&view.affected),
                    json::string_array(&view.dependents),
                    json::string_array(&view.kept_broken),
                    json::string_array(&view.cleanup),
                    json::boolean(view.complete),
                )
            })
            .collect();
        println!(
            "{{\"remove\":[{}],\"refused\":{},\"errors\":[{}]}}",
            entries.join(","),
            json::boolean(refused),
            errors
                .iter()
                .map(|e| json::string(e))
                .collect::<Vec<_>>()
                .join(",")
        );
        if refused || args.opts.dry_run || !args.yes {
            return Ok(if refused { 1 } else { 0 });
        }
    }

    if refused {
        // The reason is printed above, one line per group. The final line
        // only says that nothing ran, so a refusal that named its cause is
        // never described as a package manager that did not answer.
        return Err(ui::tr(
            "The removal was refused; nothing was removed.",
            "رُفضت الإزالة؛ لم يُزل شيء.",
        )
        .to_string());
    }

    if args.opts.dry_run {
        if !args.opts.json {
            let msg = ui::tr(
                "Dry run: nothing was changed.",
                "تجربة جافة: لم يتم تغيير شيء.",
            );
            ui::ok(msg);
        }
        return Ok(0);
    }

    if !args.yes {
        let prompt = t!(
            "Remove {} package(s)? [y/N]",
            "إزالة {} حزمة؟ [y/N]",
            targets.len()
        );
        if !confirm(&prompt) {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(msg);
            return Ok(0);
        }
    }

    let mut failed = 0;
    // One answer may span several managers. The lock is taken once for all
    // of them: a command-line removal cannot slip between two transactions
    // of this answer.
    let lock = crate::lock::RemovalLock::acquire()?;
    for (id, group) in &groups {
        let backend = backends
            .iter()
            .find(|b| b.id() == *id)
            .ok_or_else(|| format!("no backend for '{id}'"))?;
        let logged: Vec<String> = group.iter().map(|pkg| pkg.name.clone()).collect();
        match backends::execute_removal_locked(&lock, backend.as_ref(), group, opts) {
            Ok(()) => {
                let _ = crate::history::log("remove", backend.id(), &logged, "ok", "");
                let names = group
                    .iter()
                    .map(|pkg| pkg.label())
                    .collect::<Vec<_>>()
                    .join(", ");
                if !args.opts.json {
                    let msg = t!("removed '{}'", "تمت إزالة '{}'", names);
                    println!("{} {}", ui::green("✔"), msg);
                }
            }
            Err(e) => {
                failed += 1;
                let _ = crate::history::log("remove", backend.id(), &logged, "failed", &e);
                if !args.opts.json {
                    report_failure(&e);
                }
            }
        }
    }

    Ok(if failed == 0 { 0 } else { 1 })
}

fn cmd_clean(args: &Args) -> Result<i32, String> {
    let backends = select_backends(&args.opts)?;
    // The list the user is shown is the list that runs: it is read once,
    // and read again just before the commands. A list that changed while
    // the question was open is refused, because its new packages were never
    // shown.
    struct Target {
        id: String,
        label: String,
        commands: Vec<String>,
        packages: Vec<String>,
        complete: bool,
    }
    let mut targets: Vec<Target> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for backend in &backends {
        match backend.cleanup_plan() {
            Ok(plan) => {
                if plan.commands.is_empty() {
                    continue;
                }
                targets.push(Target {
                    id: backend.id().to_string(),
                    label: backend.label().to_string(),
                    commands: plan.commands,
                    packages: plan.packages,
                    complete: plan.complete,
                });
            }
            Err(error) => errors.push(format!("{}: {error}", backend.label())),
        }
    }

    let preview_json = || {
        let entries: Vec<String> = targets
            .iter()
            .map(|target| {
                format!(
                    "{{\"backend\":{},\"label\":{},\"commands\":{},\"packages\":{},\"complete\":{}}}",
                    json::string(&target.id),
                    json::string(&target.label),
                    json::string_array(&target.commands),
                    json::string_array(&target.packages),
                    json::boolean(target.complete),
                )
            })
            .collect();
        let errors_json: Vec<String> = errors.iter().map(|error| json::string(error)).collect();
        format!(
            "\"clean\":[{}],\"errors\":[{}]",
            entries.join(","),
            errors_json.join(",")
        )
    };

    if args.opts.json {
        // A json caller reads one document. The cleanup runs without a
        // question, so `--yes` is required; anything printed by the package
        // manager is captured instead of corrupting the document.
        if !args.opts.dry_run && !args.yes {
            return Err("--json runs the cleanup without a question: pass --yes as well".into());
        }
        if args.opts.dry_run {
            println!("{{{}}}", preview_json());
            return Ok(0);
        }
    } else {
        if targets.is_empty() && errors.is_empty() {
            let msg = ui::tr(
                "Nothing to clean up on this system.",
                "لا يوجد شيء لتنظيفه على هذا النظام.",
            );
            ui::info(msg);
            return Ok(0);
        }
        for target in &targets {
            ui::header(&target.label);
            for command in &target.commands {
                println!("  {command}");
            }
            if !target.packages.is_empty() {
                let title = ui::tr("These packages will be removed:", "ستُزال هذه الحزم:");
                println!("{}", ui::dim(title));
                for name in &target.packages {
                    println!("  - {name}");
                }
            }
            if !target.complete {
                let warning = ui::tr(
                    "The list may also name a runtime that flatpak keeps; only the runtimes nothing needs are removed.",
                    "قد تتضمن القائمة رندرة يحتفظ بها Flatpak؛ لا تُزال إلا الرندرات التي لا تحتاجها أي حزمة.",
                );
                ui::warn(warning);
            }
        }
        for error in &errors {
            ui::warn(error);
        }
        println!();
    }

    if args.opts.dry_run {
        if !args.opts.json {
            let msg = ui::tr(
                "Dry run: nothing was changed.",
                "تجربة جافة: لم يتم تغيير شيء.",
            );
            ui::ok(msg);
        }
        return Ok(0);
    }

    let mut failed = !errors.is_empty();
    let mut results: Vec<(String, bool, String)> = Vec::new();
    if !targets.is_empty() && !args.yes {
        let prompt = ui::tr("Run cleanup? [y/N]", "تشغيل التنظيف؟ [y/N]");
        if !confirm(prompt) {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(msg);
            return Ok(0);
        }
    }
    // A cleanup runs package-manager commands too. It takes the same lock as
    // a removal, for the whole set of managers, so it cannot race the window
    // or another terminal.
    let _lock = crate::lock::RemovalLock::acquire()?;
    for backend in &backends {
        let Some(target) = targets.iter().find(|target| target.id == backend.id()) else {
            continue;
        };
        let logged = target.packages.clone();
        // The plan is proved again: a package that appeared between the
        // question and the answer was never part of what the user agreed to.
        match backend.cleanup_plan() {
            Ok(plan) if plan.packages == target.packages => {}
            Ok(_) => {
                let changed = ui::tr(
                    "the list of unused packages changed; nothing was removed",
                    "تغيّرت قائمة الحزم غير المستخدمة؛ لم يُزل شيء",
                );
                ui::err(&format!("{}: {changed}", backend.label()));
                let _ = crate::history::log("clean", backend.id(), &logged, "failed", changed);
                results.push((backend.id().to_string(), false, changed.to_string()));
                failed = true;
                continue;
            }
            Err(error) => {
                ui::err(&format!("{}: {error}", backend.label()));
                let _ = crate::history::log("clean", backend.id(), &logged, "failed", &error);
                results.push((backend.id().to_string(), false, error));
                failed = true;
                continue;
            }
        }
        let commands = backend.cleanup_actions(&target.packages);
        if commands.is_empty() && !target.packages.is_empty() {
            let changed = ui::tr(
                "this package manager cannot remove only the chosen packages",
                "مدير الحزم هذا لا يستطيع إزالة الحزم المختارة وحدها",
            );
            ui::err(&format!("{}: {changed}", backend.label()));
            let _ = crate::history::log("clean", backend.id(), &logged, "failed", changed);
            results.push((backend.id().to_string(), false, changed.to_string()));
            failed = true;
            continue;
        }
        let mut detail = String::new();
        for command in commands {
            // The command line of a json caller must stay one document: the
            // output of the package manager is collected, never inherited.
            let outcome = if args.opts.json {
                command.run_captured().map(|_| ())
            } else {
                command.run()
            };
            if let Err(error) = outcome {
                if !detail.is_empty() {
                    detail.push_str(" | ");
                }
                detail.push_str(&error);
                report_failure(&error);
                failed = true;
            }
        }
        let _ = crate::history::log(
            "clean",
            backend.id(),
            &logged,
            if detail.is_empty() { "ok" } else { "failed" },
            &detail,
        );
        results.push((backend.id().to_string(), detail.is_empty(), detail));
    }

    if args.opts.json {
        let results_json: Vec<String> = results
            .iter()
            .map(|(backend, success, detail)| {
                format!(
                    "{{\"backend\":{},\"success\":{},\"detail\":{}}}",
                    json::string(backend),
                    json::boolean(*success),
                    json::string(detail),
                )
            })
            .collect();
        println!(
            "{{{},\"results\":[{}]}}",
            preview_json(),
            results_json.join(",")
        );
    }
    Ok(if failed { 1 } else { 0 })
}

fn cmd_history(args: &Args) -> Result<i32, String> {
    let entries = crate::history::entries(200)
        .map_err(|error| format!("the history could not be read: {error}"))?;
    if entries.is_empty() {
        if args.opts.json {
            println!("[]");
            return Ok(0);
        }
        let msg = ui::tr("The history is empty.", "السجل فارغ.");
        ui::info(msg);
        return Ok(0);
    }

    if args.opts.json {
        let items: Vec<String> = entries
            .iter()
            .map(|entry| {
                format!(
                    "{{\"time\":{},\"action\":{},\"backend\":{},\"packages\":{},\"result\":{},\"detail\":{}}}",
                    json::string(&entry.time),
                    json::string(&entry.action),
                    json::string(&entry.backend),
                    json::string_array(&entry.packages),
                    json::string(&entry.result),
                    json::string(&entry.detail),
                )
            })
            .collect();
        println!("[{}]", items.join(","));
        return Ok(0);
    }

    for entry in &entries {
        let mark = if entry.result == "ok" {
            ui::green("\u{2714}")
        } else {
            ui::red("\u{2716}")
        };
        println!(
            "{mark} {}  {}  [{}]  {}",
            entry.time,
            entry.action,
            entry.backend,
            entry.packages.join(", ")
        );
        if !entry.detail.is_empty() {
            println!("   {}", entry.detail);
        }
    }
    Ok(0)
}

fn cmd_history_clear(opts: &GlobalOpts) -> Result<i32, String> {
    crate::history::clear()
        .map_err(|error| format!("the history could not be cleared: {error}"))?;
    if opts.json {
        println!("{{\"cleared\":true}}");
        return Ok(0);
    }
    let msg = ui::tr("The history was cleared.", "تم مسح السجل.");
    ui::ok(msg);
    Ok(0)
}

fn cmd_interactive(args: &Args) -> Result<i32, String> {
    let backends = select_backends(&args.opts)?;
    let (packages, warnings) = gather(&backends);
    report_warnings(&warnings, args.opts.json);

    // The picker shows applications, not libraries or dependencies.
    let mut candidates: Vec<Package> = packages
        .into_iter()
        .filter(|p| args.opts.all || (!p.auto && safety::looks_like_app(p)))
        .collect();

    if candidates.is_empty() {
        let msg = ui::tr(
            "No removable applications were found.",
            "لم يُعثر على تطبيقات قابلة للإزالة.",
        );
        ui::info(msg);
        return Ok(0);
    }

    // Applications first, then the remaining packages.
    candidates.sort_by(|a, b| {
        let rank = |p: &Package| if safety::looks_like_app(p) { 0 } else { 1 };
        rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
    });

    let selection = picker::pick(&candidates);
    let pkg = match selection {
        Selection::Picked(p) => *p,
        Selection::Cancelled => {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(msg);
            return Ok(0);
        }
    };

    let backend = backends
        .iter()
        .find(|b| b.id() == pkg.backend)
        .ok_or_else(|| format!("no backend for '{}'", pkg.name))?;

    println!();
    print_details(&pkg);

    let opts = RemoveOpts {
        purge: false,
        deps: args.deps,
        assume_yes: args.yes,
    };
    let group = std::slice::from_ref(&pkg);
    let preview = match backends::preview_with_data(backend.as_ref(), group, opts) {
        Ok(preview) => preview,
        Err(e) => {
            ui::err(&e);
            return Ok(1);
        }
    };
    print_removal_preview(backend.as_ref(), &preview, group, opts);
    if !preview.dependents.is_empty() {
        let msg = t!(
            "The removal of '{}' is refused: these programs need it and would be removed with it: {}",
            "رُفضت إزالة '{}': هذه البرامج تعتمد عليها وستُزال معها: {}",
            pkg.label(),
            preview.dependents.join(", ")
        );
        ui::err(&msg);
        return Ok(1);
    }

    if args.opts.dry_run {
        let msg = ui::tr(
            "Dry run: nothing was changed.",
            "تجربة جافة: لم يتم تغيير شيء.",
        );
        ui::ok(msg);
        return Ok(0);
    }

    if !args.yes {
        let prompt = t!("Remove '{}'? [y/N]", "إزالة '{}'? [y/N]", pkg.label());
        if !confirm(&prompt) {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(msg);
            return Ok(0);
        }
    }

    let logged = vec![pkg.name.clone()];
    match backends::execute_removal(backend.as_ref(), group, opts) {
        Ok(()) => {
            let _ = crate::history::log("remove", backend.id(), &logged, "ok", "");
            let msg = t!("removed '{}'", "تمت إزالة '{}'", pkg.label());
            ui::ok(&msg);
            Ok(0)
        }
        Err(e) => {
            let _ = crate::history::log("remove", backend.id(), &logged, "failed", &e);
            report_failure(&e);
            Ok(1)
        }
    }
}

/// Message shown when a name matches packages in several package managers.
fn ambiguous_message(name: &str, found: &[&Package]) -> String {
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
fn ambiguous_package_message(name: &str, found: &[&Package]) -> String {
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
fn packages_json(packages: &[Package]) -> String {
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

/// Print the help text.
fn print_help() {
    let title = ui::tr(
        "VanishBuster — a lightweight unified uninstaller for Linux",
        "VanishBuster — برنامج خفيف موحّد لإزالة البرامج على لينكس",
    );
    println!("{}", ui::bold_cyan(title));
    println!();

    let usage = ui::tr("USAGE", "الاستخدام");
    println!("{}", ui::bold(usage));
    println!("  vanish-buster                       interactive picker");
    println!("  vanish-buster list [filter]         list installed packages");
    println!("  vanish-buster search <query>        search installed packages");
    println!("  vanish-buster info <name>           show package details");
    println!("  vanish-buster remove <name>...      remove packages");
    println!("  vanish-buster purge <name>...       remove packages and their configuration");
    println!("  vanish-buster clean                 remove orphaned / unused packages");
    println!("  vanish-buster history               show what this program removed");
    println!("  vanish-buster history clear         empty the log");
    println!("  vanish-buster backends              show detected package ecosystems");
    println!();

    let opts = ui::tr("OPTIONS", "الخيارات");
    println!("{}", ui::bold(opts));
    println!("  -b, --backend <id>   limit to one ecosystem (apt, dnf, yum, pacman,");
    println!("                       zypper, apk, flatpak, snap, appimage, manual)");
    println!("  -a, --all            include packages installed as dependencies");
    println!("  -p, --purge          also delete configuration and data (where supported)");
    println!("      --deps           clean up dependencies that become unused");
    println!("  -y, --yes            do not ask for confirmation");
    println!("      --dry-run        show what would happen, change nothing");
    println!("      --json           machine readable output");
    println!("      --no-color       disable colored output");
    println!("      --lang <code>   interface language (30 in the window; en/ar here)");
    println!("  -h, --help           show this help");
    println!("  -V, --version        show the version");
    println!();
    println!(
        "{}",
        ui::tr(
            "A name that matches two installed versions or architectures is refused; use the exact identifier shown by `vanish-buster info <name>`.",
            "يُرفض الاسم الذي يطابق إصدارين أو معماريتين مثبتتين؛ استخدم المعرّف الدقيق الذي يعرضه `vanish-buster info <name>`."
        )
    );
    println!();

    let note = ui::tr(
        "Supported ecosystems: APT/DPKG, DNF, YUM, PACMAN, ZYPPER, APK, FLATPAK, SNAP, APPIMAGE, SOURCE/MANUAL.",
        "البيئات المدعومة: APT/DPKG، DNF، YUM، PACMAN، ZYPPER، APK، FLATPAK، SNAP، APPIMAGE، المصدر/اليدوي.",
    );
    println!("{}", ui::dim(note));
    let safety = ui::tr(
        "System-critical packages are always protected and cannot be removed. Libraries, drivers and dependencies can be removed, with a warning.",
        "الحزم الحرجة للنظام محمية دائماً ولا يمكن إزالتها. المكتبات والتعريفات والاعتماديات يمكن إزالتها مع تحذير.",
    );
    println!("{}", ui::dim(safety));
}

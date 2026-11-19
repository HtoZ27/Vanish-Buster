//! Command line interface: argument parsing and command dispatch.

use std::io::{IsTerminal, Write};

use crate::backends::{self, Backend};
use crate::json;
use crate::picker::{self, Selection};
use crate::pkg::{GlobalOpts, Package, RemoveOpts};
use crate::safety;
use crate::t;
use crate::ui;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The requested operation.
#[derive(Clone, Debug)]
enum Command {
    Help,
    Version,
    Interactive,
    List,
    Search(String),
    Info(String),
    Remove { names: Vec<String>, purge: bool },
    Clean,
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
        Command::List => cmd_list(&args.opts, None),
        Command::Search(q) => cmd_list(&args.opts, Some(q)),
        Command::Info(name) => cmd_info(&args.opts, &name),
        Command::Remove { names, purge } => cmd_remove(&args, names, purge),
        Command::Clean => cmd_clean(&args),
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
            "--purge" => purge = true,
            "--lang" => {
                i += 1;
                let v = argv
                    .get(i)
                    .ok_or_else(|| "--lang requires a value (ar or en)".to_string())?;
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
        Some("list") | Some("ls") => Command::List,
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
        if !unique.iter().any(|seen| {
            seen.backend == package.backend && seen.removal_spec() == package.removal_spec()
        }) {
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
            ui::dim(ui::tr("installed as a dependency", "مثبَّتة كاعتماد"))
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
        .filter(|id| !belongs_to_selection(id) && !cleanup.iter().any(|clean| *clean == *id))
        .collect();

    if !extras.is_empty() {
        let title = ui::tr(
            "The package manager will also remove:",
            "سيزيل مدير الحزم أيضاً:",
        );
        println!("{}", ui::dim(title));
        for name in extras {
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
                    "This package manager has no separate purge step; it removes the files it owns.",
                    "لا يملك مدير الحزم هذا خطوة تطهير منفصلة؛ يزيل الملفات التي يملكها فقط.",
                );
                ui::info(note);
            }
            _ => {}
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
    for w in &warnings {
        ui::warn(w);
    }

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
        ui::info(&msg);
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
    let (packages, _) = gather(&backends);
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
    for w in &warnings {
        ui::warn(w);
    }

    let mut targets: Vec<Package> = Vec::new();
    for name in &names {
        let target = resolve_target(name, &packages)?;
        if !targets.iter().any(|seen| {
            seen.backend == target.backend && seen.removal_spec() == target.removal_spec()
        }) {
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

    // Show what will happen before doing anything.
    let mut refused = false;
    for (id, group) in &groups {
        let backend = backends
            .iter()
            .find(|b| b.id() == *id)
            .ok_or_else(|| format!("no backend for '{id}'"))?;
        for pkg in group {
            print_details(pkg);
        }

        match backend.removal_preview(group, opts) {
            Ok(preview) => print_removal_preview(backend.as_ref(), &preview, group, opts),
            Err(e) => {
                refused = true;
                ui::err(&e);
            }
        }
    }

    if refused {
        return Err(ui::tr(
            "The removal was refused: the package manager did not answer.",
            "رُفضت الإزالة: لم يجب مدير الحزم.",
        )
        .to_string());
    }

    if args.opts.dry_run {
        let msg = ui::tr(
            "Dry run: nothing was changed.",
            "تجربة جافة: لم يتم تغيير شيء.",
        );
        ui::ok(&msg);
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
            ui::info(&msg);
            return Ok(0);
        }
    }

    let mut failed = 0;
    for (id, group) in &groups {
        let backend = backends
            .iter()
            .find(|b| b.id() == *id)
            .ok_or_else(|| format!("no backend for '{id}'"))?;
        match backends::execute_removal(backend.as_ref(), group, opts) {
            Ok(()) => {
                let names = group
                    .iter()
                    .map(|pkg| pkg.label())
                    .collect::<Vec<_>>()
                    .join(", ");
                let msg = t!("removed '{}'", "تمت إزالة '{}'", names);
                println!("{} {}", ui::green("✔"), msg);
            }
            Err(e) => {
                failed += 1;
                ui::err(&e);
            }
        }
    }

    Ok(if failed == 0 { 0 } else { 1 })
}

fn cmd_clean(args: &Args) -> Result<i32, String> {
    let backends = select_backends(&args.opts)?;
    let mut pending: Vec<(String, Vec<String>)> = Vec::new();

    for b in &backends {
        let cmds = b.cleanup_cmds();
        if cmds.is_empty() {
            continue;
        }
        pending.push((
            b.label().to_string(),
            cmds.iter().map(|c| c.display_full()).collect(),
        ));
    }

    if pending.is_empty() {
        let msg = ui::tr(
            "Nothing to clean up on this system.",
            "لا يوجد شيء لتنظيفه على هذا النظام.",
        );
        ui::info(&msg);
        return Ok(0);
    }

    for (label, cmds) in &pending {
        ui::header(label);
        for c in cmds {
            println!("  {c}");
        }
    }
    println!();

    if args.opts.dry_run {
        let msg = ui::tr(
            "Dry run: nothing was changed.",
            "تجربة جافة: لم يتم تغيير شيء.",
        );
        ui::ok(&msg);
        return Ok(0);
    }

    if !args.yes {
        let prompt = ui::tr("Run cleanup? [y/N]", "تشغيل التنظيف؟ [y/N]");
        if !confirm(&prompt) {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(&msg);
            return Ok(0);
        }
    }

    for b in &backends {
        for cmd in b.cleanup_cmds() {
            if let Err(e) = cmd.run() {
                ui::err(&e);
            }
        }
    }
    Ok(0)
}

fn cmd_interactive(args: &Args) -> Result<i32, String> {
    let backends = select_backends(&args.opts)?;
    let (packages, warnings) = gather(&backends);
    for w in &warnings {
        ui::warn(w);
    }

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
        ui::info(&msg);
        return Ok(0);
    }

    // Applications first, then the remaining packages.
    candidates.sort_by(|a, b| {
        let rank = |p: &Package| if safety::looks_like_app(p) { 0 } else { 1 };
        rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
    });

    let selection = picker::pick(&candidates);
    let pkg = match selection {
        Selection::Picked(p) => p,
        Selection::Cancelled => {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(&msg);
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
    let preview = match backend.removal_preview(group, opts) {
        Ok(preview) => preview,
        Err(e) => {
            ui::err(&e);
            return Ok(1);
        }
    };
    print_removal_preview(backend.as_ref(), &preview, group, opts);

    if args.opts.dry_run {
        let msg = ui::tr(
            "Dry run: nothing was changed.",
            "تجربة جافة: لم يتم تغيير شيء.",
        );
        ui::ok(&msg);
        return Ok(0);
    }

    if !args.yes {
        let prompt = t!("Remove '{}'? [y/N]", "إزالة '{}'? [y/N]", pkg.label());
        if !confirm(&prompt) {
            let msg = ui::tr("Cancelled.", "تم الإلغاء.");
            ui::info(&msg);
            return Ok(0);
        }
    }

    match backends::execute_removal(backend.as_ref(), group, opts) {
        Ok(()) => {
            let msg = t!("removed '{}'", "تمت إزالة '{}'", pkg.label());
            ui::ok(&msg);
            Ok(0)
        }
        Err(e) => {
            ui::err(&e);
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
    println!("  vanish-buster backends              show detected package ecosystems");
    println!();

    let opts = ui::tr("OPTIONS", "الخيارات");
    println!("{}", ui::bold(opts));
    println!("  -b, --backend <id>   limit to one ecosystem (apt, dnf, yum, pacman,");
    println!("                       zypper, apk, flatpak, snap, appimage)");
    println!("  -a, --all            include packages installed as dependencies");
    println!("  -p, --purge          also delete configuration and data (where supported)");
    println!("      --deps           clean up dependencies that become unused");
    println!("  -y, --yes            do not ask for confirmation");
    println!("      --dry-run        show what would happen, change nothing");
    println!("      --json           machine readable output");
    println!("      --no-color       disable colored output");
    println!("      --lang <ar|en>   interface language");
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
        "Supported ecosystems: APT/DPKG, DNF, YUM, PACMAN, ZYPPER, APK, FLATPAK, SNAP, APPIMAGE.",
        "البيئات المدعومة: APT/DPKG، DNF، YUM، PACMAN، ZYPPER، APK، FLATPAK، SNAP، APPIMAGE.",
    );
    println!("{}", ui::dim(note));
    let safety = ui::tr(
        "System-critical packages are always protected and cannot be removed. Libraries, drivers and dependencies can be removed, with a warning.",
        "الحزم الحرجة للنظام محمية دائماً ولا يمكن إزالتها. المكتبات والتعريفات والاعتماديات يمكن إزالتها مع تحذير.",
    );
    println!("{}", ui::dim(safety));
}

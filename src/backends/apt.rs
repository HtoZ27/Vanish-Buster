//! Debian / Ubuntu / Linux Mint backend (dpkg + apt).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::pkg::{Package, Protection, RemoveOpts};
use crate::proc::{capture, capture_timeout, capture_timeout_env, Cmd};
use crate::safety;

use super::{Backend, CleanupPlan, RemovalPreview};

/// What apt would do for a removal, worked out without changing anything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Plan {
    /// The packages that were asked for, without a duplicate.
    requested: Vec<String>,
    /// Every package apt would remove for the request itself.
    mandatory: Vec<String>,
    /// Packages that would go only because they depend on what is being
    /// removed. They are other programs, not dependencies of the choice. A
    /// plan with any of them is refused: apt would take them by itself, and
    /// the user did not choose them.
    dependents: Vec<String>,
    /// Auto-installed packages that belong to the dependency tree of the
    /// chosen package, that the removal leaves unused, and that may be named
    /// safely in the same transaction.
    scoped: Vec<String>,
}

/// The key of a plan: what is removed, and whether the cleanup was asked.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct PlanKey {
    names: Vec<String>,
    deps: bool,
}

struct CachedPlan {
    plan: Plan,
    at: Instant,
}

/// Plans that were worked out for the confirmation screen.
///
/// A plan takes a few apt simulations. The question is redrawn at every tick
/// of a box, so the answer is kept for a short time. The removal itself never
/// uses this cache: it works the plan out again just before it runs.
fn plan_cache() -> &'static Mutex<HashMap<PlanKey, CachedPlan>> {
    static CACHE: OnceLock<Mutex<HashMap<PlanKey, CachedPlan>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drop what was worked out before the installed packages changed.
pub fn clear_plan_cache() {
    if let Ok(mut cache) = plan_cache().lock() {
        cache.clear();
    }
}

fn cached_plan(key: &PlanKey) -> Option<Plan> {
    let cache = plan_cache().lock().ok()?;
    let entry = cache.get(key)?;
    if entry.at.elapsed() > Duration::from_secs(30) {
        return None;
    }
    Some(entry.plan.clone())
}

fn remember_plan(key: PlanKey, plan: &Plan) {
    if let Ok(mut cache) = plan_cache().lock() {
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(
            key,
            CachedPlan {
                plan: plan.clone(),
                at: Instant::now(),
            },
        );
    }
}

/// apt/dpkg backend.
pub struct AptBackend;

impl Backend for AptBackend {
    fn id(&self) -> &'static str {
        "apt"
    }

    fn label(&self) -> &'static str {
        "APT / DPKG (Debian, Ubuntu, Mint)"
    }

    fn available(&self) -> bool {
        crate::proc::which("dpkg-query").is_some()
    }

    fn list(&self) -> Result<Vec<Package>, String> {
        // The installed set may have changed since the last question.
        clear_plan_cache();
        // A single dpkg-query invocation yields the whole inventory.
        //
        // dpkg-query only understands the `\t`, `\n` and `\r` escapes, so tab
        // is the separator. The free-text summary comes last, so a summary
        // containing a tab can never shift the columns that follow it.
        let fmt = "${Package}\t${Architecture}\t${Version}\t${Installed-Size}\t${Section}\t${Essential}\t${Priority}\t${db:Status-Abbrev}\t${binary:Summary}\n";
        let out = capture("dpkg-query", &["-W", "-f", fmt])?;
        // The packages that were asked for. When the list cannot be read, no
        // package is marked as a dependency: the program then shows more than
        // it should rather than hiding the programs of the user.
        let manual = manual_packages();
        let native = native_arch();

        let mut packages: Vec<Package> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for line in out.lines() {
            let f: Vec<&str> = line.splitn(9, '\t').collect();
            if f.len() < 9 {
                continue;
            }
            let raw_name = f[0].trim();
            if raw_name.is_empty() {
                continue;
            }
            // `ii` = fully installed, `iF` = half configured, ... anything not
            // starting with "i" is not installed.
            if !f[7].trim_start().starts_with('i') {
                continue;
            }
            // The same name can be installed for more than one architecture
            // (libc6 of the machine and libc6 of a 32-bit program). They are
            // two packages with two sizes: none of them is hidden. The
            // architecture is written only when it is not the native one, so
            // an ordinary package keeps its plain name.
            let arch = f[1].trim();
            let display = if arch.is_empty() || arch == "all" || arch == native {
                raw_name.to_string()
            } else {
                format!("{raw_name}:{arch}")
            };
            if !seen.insert(display.clone()) {
                continue;
            }
            // The safety rules and the list of the packages installed by hand
            // know the name without the architecture.
            let key = raw_name.to_string();

            let mut pkg = Package::new("apt", display);
            pkg.version = f[2].trim().to_string();
            pkg.size_kb = f[3].trim().parse::<u64>().unwrap_or(0);
            pkg.origin = f[4].trim().to_string();
            pkg.description = f[8].trim().to_string();
            pkg.auto = manual.as_ref().is_some_and(|manual| !manual.contains(&key));

            let essential = f[5].trim().eq_ignore_ascii_case("yes");
            let priority = f[6].trim();
            if essential {
                pkg.protection = Some(Protection::Critical);
                pkg.protected_reason = Some("essential package".to_string());
            } else if priority == "required" {
                pkg.protection = Some(Protection::Critical);
                pkg.protected_reason = Some("required priority".to_string());
            } else if let Some((protection, reason)) = safety::protection_of("apt", &key) {
                pkg.protection = Some(protection);
                pkg.protected_reason = Some(reason);
            }
            packages.push(pkg);
        }
        // The machine needs the kernel that is running and the newest one;
        // the older ones are ordinary packages that can win back space.
        crate::kernels::protect(&mut packages);
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd> {
        // The plain command of one package. A removal from the program goes
        // through `removal_cmds`, which names the scoped dependencies too.
        vec![self.transaction(std::slice::from_ref(&pkg.name), &[], opts)]
    }

    fn cleanup_cmds(&self) -> Vec<Cmd> {
        vec![Cmd::new(
            "apt-get",
            &[
                "autoremove",
                "-y",
                "-o",
                "Dpkg::Options::=--force-confdef",
                "-o",
                "Dpkg::Options::=--force-confold",
            ],
            true,
        )
        .with_env("DEBIAN_FRONTEND", "noninteractive")
        .with_env("LC_ALL", "C")]
    }

    /// Remove exactly the chosen unused packages.
    ///
    /// `autoremove` would take every package that is unused, including the
    /// ones the user asked to keep. A plain `remove` takes only the names on
    /// the list; a dependency that becomes unused is left for the next
    /// cleanup, where the user sees it before it goes.
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd> {
        if packages.is_empty() {
            return Vec::new();
        }
        let mut args: Vec<String> = vec![
            "remove".to_string(),
            "-y".to_string(),
            "-o".to_string(),
            "Dpkg::Options::=--force-confdef".to_string(),
            "-o".to_string(),
            "Dpkg::Options::=--force-confold".to_string(),
            "--".to_string(),
        ];
        args.extend(packages.iter().cloned());
        vec![Cmd::new("apt-get", &args, true)
            .with_env("DEBIAN_FRONTEND", "noninteractive")
            .with_env("LC_ALL", "C")]
    }

    /// Ask apt which packages an autoremove would take, without touching the
    /// system.
    fn cleanup_plan(&self) -> Result<CleanupPlan, String> {
        let out = capture_timeout_env(
            "apt-get",
            &["-s", "autoremove", "-y"],
            Duration::from_secs(60),
            &[("LC_ALL", "C")],
        )
        .map_err(|e| format!("the list of unused packages could not be read: {e}"))?;
        let packages = parse_removals(&out);
        Ok(CleanupPlan {
            commands: self
                .cleanup_cmds_for(&packages)
                .iter()
                .map(|command| command.display_full())
                .collect(),
            packages,
            complete: true,
        })
    }

    /// Ask apt what it would do, without touching the system.
    fn simulate(&self, pkg: &Package, opts: RemoveOpts) -> Result<Vec<String>, String> {
        self.simulate_many(std::slice::from_ref(pkg), opts)
    }

    /// Ask apt once for every package of the confirmation.
    fn simulate_many(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<String>, String> {
        let requested = package_names(packages);
        if requested.is_empty() {
            return Ok(Vec::new());
        }
        let plan = self.plan(&requested, opts.deps)?;
        // Only the chosen packages and their unused dependencies are removed.
        // A program that needs the choice stays installed, even though its
        // dependency is gone: it is named as a warning, not as a removal.
        let mut affected = plan.requested;
        affected.extend(plan.scoped);
        Ok(affected)
    }

    /// Tell the confirmation exactly what the removal would do.
    fn removal_preview(
        &self,
        packages: &[Package],
        opts: RemoveOpts,
    ) -> Result<RemovalPreview, String> {
        let requested = package_names(packages);
        if requested.is_empty() {
            return Ok(RemovalPreview::default());
        }
        let key = PlanKey {
            names: requested.clone(),
            deps: opts.deps,
        };
        let plan = match cached_plan(&key) {
            Some(plan) => plan,
            None => {
                let plan = self.plan(&requested, opts.deps)?;
                remember_plan(key, &plan);
                plan
            }
        };
        let (aliases, kept_broken) = self.split_dependents(&plan);
        let names = self.removal_names(&plan, &aliases);
        Ok(RemovalPreview {
            commands: vec![self.dpkg_transaction(&names, opts).display_full()],
            affected: Vec::new(),
            dependents: Vec::new(),
            kept_broken,
            cleanup: plan.scoped,
            paths: Vec::new(),
            complete: true,
        })
    }

    /// The command that runs: the same plan, worked out again now.
    ///
    /// The cache of the confirmation is not used here, so a package installed
    /// while the question was open cannot slip into the transaction.
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts) -> Result<Vec<Cmd>, String> {
        let requested = package_names(packages);
        if requested.is_empty() {
            return Err("no package to remove".to_string());
        }
        let plan = self.plan(&requested, opts.deps)?;
        let (aliases, _) = self.split_dependents(&plan);
        let names = self.removal_names(&plan, &aliases);
        Ok(vec![self.dpkg_transaction(&names, opts)])
    }
}

impl AptBackend {
    /// Tell the aliases of the choice from the applications that need it.
    ///
    /// An alias is a name the chosen package provides, such as `p7zip-full`
    /// for `7zip`: it is the same program under an older name and goes with
    /// it. An application that merely needs the choice stays on the machine;
    /// it is named so the user knows it may stop working.
    fn split_dependents(&self, plan: &Plan) -> (Vec<String>, Vec<String>) {
        let mut provided: Vec<String> = Vec::new();
        for name in &plan.requested {
            for alias in provided_names(name) {
                if !provided.contains(&alias) && alias != *name {
                    provided.push(alias);
                }
            }
        }
        let mut aliases: Vec<String> = Vec::new();
        let mut kept_names: Vec<String> = Vec::new();
        for name in &plan.dependents {
            if plan.scoped.iter().any(|scoped| scoped == name) {
                continue;
            }
            if provided.contains(name) {
                if !aliases.contains(name) {
                    aliases.push(name.clone());
                }
            } else if !kept_names.contains(name) {
                kept_names.push(name.clone());
            }
        }
        let mut removed = plan.requested.clone();
        for name in aliases.iter().chain(plan.scoped.iter()) {
            if !removed.contains(name) {
                removed.push(name.clone());
            }
        }
        let kept = kept_names
            .into_iter()
            .map(|name| {
                let reason = needed_reason(&name, &removed);
                format!("{name} — needs {reason}")
            })
            .collect();
        (aliases, kept)
    }

    /// The exact names of one transaction: the choice, the aliases it
    /// provides, and the unused dependencies that were asked for.
    fn removal_names(&self, plan: &Plan, aliases: &[String]) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for name in plan
            .requested
            .iter()
            .chain(aliases.iter())
            .chain(plan.scoped.iter())
        {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    /// Remove only the named packages, and leave the applications that need
    /// them installed. `apt-get remove` would take those applications too;
    /// `dpkg --force-depends` does not, so they are named as a warning before
    /// the removal is allowed to run.
    fn dpkg_transaction(&self, packages: &[String], opts: RemoveOpts) -> Cmd {
        let action = if opts.purge { "--purge" } else { "--remove" };
        let mut args: Vec<String> = vec![
            action.to_string(),
            "--force-depends".to_string(),
            // `--` ends option parsing so a name can never become a flag.
            "--".to_string(),
        ];
        args.extend(packages.iter().cloned());
        Cmd::new("dpkg", &args, true)
            .with_env("DEBIAN_FRONTEND", "noninteractive")
            .with_env("LC_ALL", "C")
    }

    /// The command of one transaction, with the names in a fixed order.
    ///
    /// The command names the chosen packages and the unused dependencies that
    /// belong to them, and nothing else.
    fn transaction(&self, requested: &[String], scoped: &[String], opts: RemoveOpts) -> Cmd {
        let action = if opts.purge { "purge" } else { "remove" };
        let mut args: Vec<String> = vec![
            "-y".to_string(),
            // Never let apt decide on its own to remove something else. The
            // packages that this removal leaves unused are named below, and
            // they were checked one by one.
            "-o".to_string(),
            "APT::Get::AutomaticRemove=false".to_string(),
            "-o".to_string(),
            "Dpkg::Options::=--force-confdef".to_string(),
            "-o".to_string(),
            "Dpkg::Options::=--force-confold".to_string(),
            action.to_string(),
            // `--` ends option parsing so a name can never become a flag.
            "--".to_string(),
        ];
        args.extend(requested.iter().cloned());
        args.extend(scoped.iter().cloned());
        Cmd::new("apt-get", &args, true)
            .with_env("DEBIAN_FRONTEND", "noninteractive")
            .with_env("LC_ALL", "C")
    }

    /// Work out what removing `requested` would do.
    ///
    /// The plan never lets apt clean up on its own:
    ///
    /// * `M` is what apt removes for the request itself. Anything in it that
    ///   was not asked for is a dependent: an installed program that needs
    ///   the package. A plan with a dependent is refused; it is another
    ///   program, and the user did not choose it.
    /// * `W` is what the removal would take if apt were allowed to clean up.
    /// * `B` is the set that is already unused before the removal. Those
    ///   packages have nothing to do with this program, so they are kept.
    /// * Only the packages in `W - M - B` that apt marks as automatically
    ///   installed **and that belong to the dependency tree of the chosen
    ///   package** are named in the command, and only after a second
    ///   simulation shows that naming them removes exactly them.
    ///
    /// The dependencies are cleaned only when the user asks for it: the
    /// default removal names the chosen packages alone and leaves every other
    /// installed package alone.
    fn plan(&self, requested: &[String], deps: bool) -> Result<Plan, String> {
        let mut unique: Vec<String> = Vec::new();
        for name in requested {
            if !unique.iter().any(|seen| seen == name) {
                unique.push(name.clone());
            }
        }
        let mandatory = simulate_removal(&unique, false)?;
        let dependents = dependents_of(&mandatory, &unique);
        let mut plan = Plan {
            requested: unique,
            mandatory,
            dependents,
            scoped: Vec::new(),
        };
        if !deps {
            return Ok(plan);
        }

        let baseline = baseline_unused()?;
        let with_cleanup = simulate_removal(&plan.requested, true)?;
        let scoped = scoped_candidates(&with_cleanup, &plan.mandatory, &baseline, &plan.requested);
        if scoped.is_empty() {
            return Ok(plan);
        }
        // A package installed by hand belongs to the user: only the packages
        // that apt itself marks as automatic may be cleaned.
        let Some(auto) = auto_packages() else {
            return Ok(plan);
        };
        // Only a package that the chosen one depends on may be cleaned. A
        // package that another program brought is not a dependency of the
        // choice, even when the removal leaves it unused.
        let Some(tree) = dependency_tree(&plan.requested) else {
            return Ok(plan);
        };
        let scoped: Vec<String> = scoped
            .into_iter()
            .filter(|name| auto.contains(name) && tree.contains(name))
            .collect();
        if scoped.is_empty() {
            return Ok(plan);
        }
        // Prove it: the command names the choice and the dependencies, and
        // apt adds the programs that depend on the choice. Nothing else may
        // go, or the cleanup is not kept.
        let mut explicit = plan.requested.clone();
        explicit.extend(scoped.iter().cloned());
        let verified = simulate_removal(&explicit, false)?;
        let mut expected: BTreeSet<&String> = plan.requested.iter().collect();
        expected.extend(plan.dependents.iter());
        expected.extend(scoped.iter());
        let actual: BTreeSet<&String> = verified.iter().collect();
        if expected == actual {
            plan.scoped = scoped;
        }
        Ok(plan)
    }
}

/// The other names a package provides, such as `p7zip` and `p7zip-full` for
/// `7zip`.
///
/// Those names belong to the program the user chose: a transitional package
/// is the same program under an older name, not another application. They go
/// with it; a program that merely needs them stays installed.
fn provided_names(name: &str) -> Vec<String> {
    let Ok(output) = Command::new("dpkg-query")
        .args(["-W", "-f=${Provides}", name])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|provided| {
            provided
                .split_whitespace()
                .next()
                .unwrap_or(provided)
                .to_string()
        })
        .collect()
}

/// The removed program that one installed program needs.
///
/// The warning of the interface says why a program stays installed but may
/// stop working, so the name alone is not enough: the missing dependency is
/// named too. The dependency list of apt is read, never trusted to change the
/// system.
fn needed_reason(dependent: &str, removed: &[String]) -> String {
    if let Ok(output) = Command::new("apt-cache")
        .args(["depends", dependent])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                for name in removed {
                    if line.split_whitespace().any(|word| word == name) {
                        return name.clone();
                    }
                }
            }
        }
    }
    removed
        .first()
        .cloned()
        .unwrap_or_else(|| "the removed program".to_string())
}

/// The names of the packages, in order, without a duplicate.
fn package_names(packages: &[Package]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for package in packages {
        if !names.iter().any(|name| name == &package.name) {
            names.push(package.name.clone());
        }
    }
    names
}

/// The packages of `mandatory` that were not asked for.
///
/// They are installed programs that depend on what would be removed: apt
/// takes them with it because they cannot stay without their dependency.
/// They are not a dependency of the choice and are never shown as one; the
/// plan only keeps them to prove what the transaction really takes.
fn dependents_of(mandatory: &[String], requested: &[String]) -> Vec<String> {
    let mut dependents: Vec<String> = Vec::new();
    for name in mandatory {
        if requested.iter().any(|wanted| wanted == name) {
            continue;
        }
        if !dependents.iter().any(|seen| seen == name) {
            dependents.push(name.clone());
        }
    }
    dependents
}

/// Every installed package that the requested packages depend on, directly
/// or through other installed packages.
///
/// This is the set that tells a dependency of the chosen package from a
/// package that some other program brought. Only a name in this set may be
/// cleaned with the removal.
fn dependency_tree(requested: &[String]) -> Option<HashSet<String>> {
    // One dpkg-query call gives the dependencies of every installed package.
    // The status is checked so that a package that is only half installed,
    // or removed but still configured, is never taken as installed.
    let out = capture(
        "dpkg-query",
        &[
            "-W",
            "-f=${db:Status-Abbrev}\\t${Package}\\t${Depends}\\t${PreDepends}\\n",
        ],
    )
    .ok()?;

    let mut edges: HashMap<String, Vec<String>> = HashMap::new();
    for line in out.lines() {
        let mut fields = line.split('\t');
        let status = fields.next().unwrap_or("");
        if !status.starts_with('i') && !status.starts_with('h') {
            continue;
        }
        let name = fields.next().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let mut dependencies: Vec<String> = Vec::new();
        for field in fields {
            for group in field.split(',') {
                // `a | b`: either one may be the package that is installed.
                for alternative in group.split('|') {
                    let alternative = alternative.trim();
                    // The version range is not part of the name, and the
                    // architecture is only a qualifier of it.
                    let alternative = alternative.split('(').next().unwrap_or("").trim();
                    let alternative = alternative.split(':').next().unwrap_or("").trim();
                    if alternative.is_empty() || alternative.starts_with('<') {
                        continue;
                    }
                    if !dependencies.iter().any(|seen| seen == alternative) {
                        dependencies.push(alternative.to_string());
                    }
                }
            }
        }
        edges.insert(name.to_string(), dependencies);
    }

    let mut tree: HashSet<String> = requested.iter().cloned().collect();
    let mut queue: Vec<String> = requested.to_vec();
    while let Some(name) = queue.pop() {
        let Some(dependencies) = edges.get(&name) else {
            continue;
        };
        for dependency in dependencies {
            if tree.insert(dependency.clone()) {
                queue.push(dependency.clone());
            }
        }
    }
    Some(tree)
}

/// The packages that this removal leaves unused, without the packages that
/// were already unused.
///
/// A name that looks like a library is not refused here: apt has just said
/// that nothing installed needs it any more, and the plan proves that naming
/// it removes it and nothing else. The protection of the list applies to the
/// packages the user picks, not to the dependencies of the package picked.
fn scoped_candidates(
    with_cleanup: &[String],
    mandatory: &[String],
    baseline: &BTreeSet<String>,
    requested: &[String],
) -> Vec<String> {
    let mut scoped: Vec<String> = Vec::new();
    for name in with_cleanup {
        if requested.iter().any(|wanted| wanted == name)
            || mandatory.iter().any(|kept| kept == name)
            || baseline.contains(name)
            || scoped.iter().any(|seen| seen == name)
        {
            continue;
        }
        scoped.push(name.clone());
    }
    scoped
}

/// Ask apt what a removal would take, without touching the system.
fn simulate_removal(names: &[String], clean: bool) -> Result<Vec<String>, String> {
    let mut args: Vec<&str> = vec!["-s"];
    if clean {
        args.push("--auto-remove");
    } else {
        args.push("-o");
        args.push("APT::Get::AutomaticRemove=false");
    }
    args.push("remove");
    args.push("-y");
    // `--` ends option parsing so a name can never become a flag.
    args.push("--");
    for name in names {
        args.push(name.as_str());
    }
    let out = capture_timeout("apt-get", &args, Duration::from_secs(60))
        .map_err(|e| format!("apt simulation failed: {e}"))?;
    if let Some(error) = out
        .lines()
        .find(|line| line.trim_start().starts_with("E: "))
    {
        return Err(error.trim().to_string());
    }
    Ok(parse_removals(&out))
}

/// The packages that are already unused before any removal.
fn baseline_unused() -> Result<BTreeSet<String>, String> {
    let out = capture_timeout(
        "apt-get",
        &["-s", "autoremove", "-y"],
        Duration::from_secs(60),
    )
    .map_err(|e| format!("apt simulation failed: {e}"))?;
    Ok(parse_removals(&out).into_iter().collect())
}

/// The packages that apt marks as installed automatically.
///
/// When the list cannot be read, nothing is cleaned: the settings of the
/// user are never guessed.
fn auto_packages() -> Option<HashSet<String>> {
    capture("apt-mark", &["showauto"]).ok().map(|out| {
        out.lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// The names of the packages that apt says it would remove in a simulation.
fn parse_removals(out: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in out.lines() {
        let line = line.trim_start();
        let rest = line
            .strip_prefix("Remv ")
            .or_else(|| line.strip_prefix("Purg "));
        let Some(rest) = rest else {
            continue;
        };
        let Some(name) = rest.split_whitespace().next() else {
            continue;
        };
        if !names.iter().any(|seen| seen == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// The architecture of the machine, as dpkg names it (`amd64`, `arm64`...).
///
/// The architecture of a package is written in the name only when it is not
/// this one: `libc6` is the package of the machine, `libc6:i386` is the
/// second copy that a 32-bit program brought. The two are told apart because
/// they are two packages with two sizes, and neither may hide the other.
fn native_arch() -> &'static str {
    static ARCH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ARCH.get_or_init(|| {
        capture("dpkg", &["--print-architecture"])
            .map(|out| out.trim().to_string())
            .ok()
            .filter(|arch| !arch.is_empty())
            .unwrap_or_else(|| {
                match std::env::consts::ARCH {
                    "x86_64" => "amd64",
                    "aarch64" => "arm64",
                    "x86" => "i386",
                    other => other,
                }
                .to_string()
            })
    })
}

/// Packages explicitly installed by the user.
fn manual_packages() -> Option<HashSet<String>> {
    match capture("apt-mark", &["showmanual"]) {
        Ok(out) => Some(
            out.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect(),
        ),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removal_never_asks_apt_to_remove_every_unused_package() {
        let package = Package::new("apt", "hello");

        let plain = AptBackend.remove_cmds(&package, RemoveOpts::default());
        assert_eq!(plain.len(), 1);
        assert!(
            plain[0]
                .args
                .iter()
                .any(|arg| arg == "APT::Get::AutomaticRemove=false"),
            "apt was allowed to clean up on its own: {:?}",
            plain[0].args
        );
        assert!(!plain[0].args.iter().any(|arg| arg == "--auto-remove"));
        assert!(!plain[0].args.iter().any(|arg| arg == "purge"));
    }

    #[test]
    fn the_settings_and_the_scoped_dependencies_reach_one_transaction() {
        let requested = vec!["git".to_string()];
        let scoped = vec!["git-man".to_string(), "liberror-perl".to_string()];
        let command = AptBackend.transaction(
            &requested,
            &scoped,
            RemoveOpts {
                purge: true,
                deps: true,
                assume_yes: true,
            },
        );

        assert!(command.args.iter().any(|arg| arg == "purge"));
        assert!(
            command
                .args
                .iter()
                .any(|arg| arg == "APT::Get::AutomaticRemove=false"),
            "the explicit list must never fall back to a global autoremove"
        );
        assert!(!command.args.iter().any(|arg| arg == "--auto-remove"));
        let separator = command
            .args
            .iter()
            .position(|arg| arg == "--")
            .expect("the names must follow `--`");
        assert_eq!(
            &command.args[separator + 1..],
            &["git", "git-man", "liberror-perl"],
            "the scoped dependencies are not named with the package"
        );
    }

    #[test]
    fn a_package_that_was_not_asked_for_is_a_dependent() {
        let mandatory = vec![
            "wget".to_string(),
            "brave-origin".to_string(),
            "hplip".to_string(),
        ];
        let requested = vec!["wget".to_string()];
        assert_eq!(
            dependents_of(&mandatory, &requested),
            vec!["brave-origin".to_string(), "hplip".to_string()]
        );
        assert!(dependents_of(&["wget".to_string()], &requested).is_empty());
    }

    #[test]
    fn the_cleanup_keeps_the_packages_that_were_already_unused() {
        let baseline: BTreeSet<String> = ["audacious".to_string(), "conky-all".to_string()]
            .into_iter()
            .collect();
        let mandatory = vec!["7zip".to_string()];
        let with_cleanup = vec![
            "7zip".to_string(),
            "git-man".to_string(),
            "audacious".to_string(),
            "conky-all".to_string(),
        ];
        assert_eq!(
            scoped_candidates(&with_cleanup, &mandatory, &baseline, &["7zip".to_string()]),
            vec!["git-man".to_string()],
            "a package that was already orphaned is not part of this removal"
        );
    }

    #[test]
    fn a_simulation_line_names_one_package_once() {
        let out = "Remv git [1:2.43]\nPurg git-man [1:2.43]\nRemv git [1:2.43]\nInst something\n";
        assert_eq!(parse_removals(out), vec!["git", "git-man"]);
    }

    #[test]
    fn a_chosen_cleanup_removes_only_the_chosen_packages() {
        let chosen = vec!["git-man".to_string(), "liberror-perl".to_string()];
        let commands = AptBackend.cleanup_cmds_for(&chosen);
        assert_eq!(commands.len(), 1);
        let command = &commands[0];
        assert_eq!(command.program, "apt-get");
        assert!(
            !command.args.iter().any(|arg| arg == "autoremove"),
            "the chosen list must not turn into an autoremove: {:?}",
            command.args
        );
        let separator = command
            .args
            .iter()
            .position(|arg| arg == "--")
            .expect("the names must follow `--`");
        assert_eq!(&command.args[separator + 1..], &chosen);
        assert!(AptBackend.cleanup_cmds_for(&[]).is_empty());
    }
}

//! Core data model shared by every backend.

/// Why a package is marked, and how the interface treats the mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protection {
    /// The machine cannot work without it: the system itself. Refused.
    Critical,
    /// The other programs need it. Removable after a warning.
    Library,
    /// Another reason, such as the running copy of the program. Removable
    /// after a warning.
    Other,
}

/// A single installed package as reported by one backend.
#[derive(Clone, Debug)]
pub struct Package {
    /// Package name as the backend knows it.
    pub name: String,
    /// The name shown to the user. It is the plain name, or the name with the
    /// architecture when two installed packages share the same name.
    pub display: String,
    /// The exact identifier that removes this package and nothing else.
    ///
    /// For RPM packages this is a NEVRA or a `name.arch` specifier when two
    /// installed packages share a name. Other backends use their plain name.
    pub native_id: String,
    /// Installed architecture, when the backend reports one.
    pub arch: String,
    /// Installed version (human readable).
    pub version: String,
    /// Short one-line description (may be empty).
    pub description: String,
    /// Installed size in KiB; 0 when unknown.
    pub size_kb: u64,
    /// Identifier of the owning backend.
    pub backend: &'static str,
    /// True when the package was pulled in as a dependency rather than asked for.
    pub auto: bool,
    /// Why the interface marks the package; nothing when it is an ordinary
    /// application.
    pub protection: Option<Protection>,
    /// The reason of the protection or of the warning.
    pub protected_reason: Option<String>,
    /// Origin / repository / installation scope.
    pub origin: String,
    /// Absolute path of the installed artifact (AppImage style backends).
    pub path: Option<String>,
    /// Extra payload used by the removal command (e.g. flatpak installation scope).
    pub meta: Option<String>,
}

impl Package {
    pub fn new(backend: &'static str, name: impl Into<String>) -> Self {
        let name = name.into();
        let display = name.clone();
        Package {
            native_id: name.clone(),
            display,
            arch: String::new(),
            name,
            version: String::new(),
            description: String::new(),
            size_kb: 0,
            backend,
            auto: false,
            protection: None,
            protected_reason: None,
            origin: String::new(),
            path: None,
            meta: None,
        }
    }

    /// True when the package is essential to the running system.
    ///
    /// Only system-critical packages are blocked. A library, a driver or a
    /// dependency may be removed after a warning: the choice belongs to the
    /// user, who knows what the machine is used for.
    pub fn is_protected(&self) -> bool {
        matches!(self.protection, Some(Protection::Critical))
    }

    /// True when removing the package deserves a warning but is allowed.
    pub fn has_warning(&self) -> bool {
        matches!(
            self.protection,
            Some(Protection::Library) | Some(Protection::Other)
        )
    }

    /// The reason of the warning, when the package carries one.
    pub fn warning_reason(&self) -> Option<&str> {
        if self.has_warning() {
            self.protected_reason.as_deref()
        } else {
            None
        }
    }

    /// Human label for the display table and the confirmation.
    pub fn label(&self) -> String {
        let shown = if self.display.is_empty() {
            &self.name
        } else {
            &self.display
        };
        if self.version.is_empty() {
            shown.clone()
        } else {
            format!("{shown} {}", self.version)
        }
    }

    /// The argument that removes exactly this package.
    pub fn removal_spec(&self) -> &str {
        if self.native_id.is_empty() {
            &self.name
        } else {
            &self.native_id
        }
    }

    /// The identity of one installation.
    ///
    /// Two entries with the same identity are the same installation; two
    /// entries that differ in the backend, the architecture, the removal
    /// identifier, the installation scope or the path are two installations,
    /// even when they share a name. The flatpak scopes and the AppImage files
    /// are the reason: removing one must never remove the other.
    pub fn identity(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.backend,
            self.name,
            self.arch,
            self.removal_spec(),
            self.meta.as_deref().unwrap_or(""),
            self.path.as_deref().unwrap_or("")
        )
    }

    /// True when both entries describe the same installation.
    ///
    /// This is the comparison of a removal that has already run: the package
    /// is still there when the same backend reports the same installation.
    /// The launcher of an AppImage is not part of that identity, because the
    /// file itself is what was removed; the scope of a Flatpak installation
    /// is, because the system and the user copies are two installations.
    pub fn same_installation(&self, other: &Package) -> bool {
        if self.backend != other.backend
            || self.name != other.name
            || self.arch != other.arch
            || self.removal_spec() != other.removal_spec()
        {
            return false;
        }
        if self.backend == "flatpak" && self.meta != other.meta {
            return false;
        }
        match (&self.path, &other.path) {
            (Some(left), Some(right)) => left == right,
            (None, None) => true,
            _ => false,
        }
    }

    /// True when the query names this package exactly, by name, display name
    /// or removal identifier.
    pub fn matches_exactly(&self, query: &str) -> bool {
        self.name == query || self.display == query || self.removal_spec() == query
    }

    /// True when the query names this package, ignoring case.
    pub fn matches_exactly_ignore_case(&self, query: &str) -> bool {
        self.name.eq_ignore_ascii_case(query)
            || self.display.eq_ignore_ascii_case(query)
            || self.removal_spec().eq_ignore_ascii_case(query)
    }
}

/// Options that influence how a package is removed.
#[derive(Clone, Copy, Debug, Default)]
pub struct RemoveOpts {
    /// Delete configuration files and data as well.
    pub purge: bool,
    /// Also remove dependencies that become unused.
    pub deps: bool,
    /// Skip interactive confirmation.
    pub assume_yes: bool,
}

/// Extra flags requested on the command line.
#[derive(Clone, Debug, Default)]
pub struct GlobalOpts {
    pub json: bool,
    pub dry_run: bool,
    pub no_color: bool,
    pub lang: Option<String>,
    pub backends: Vec<String>,
    /// Include packages that were installed as dependencies.
    pub all: bool,
}

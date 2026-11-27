//! Safety rules.
//!
//! Every destructive path funnels through this module. The checks are
//! deliberately implemented **inside the backend layer** rather than in the
//! UI, so that no code path — interactive, scripted, or crafted — can remove a
//! system-critical package.
//!
//! The rules follow the approach used by the `scope` project: a deny-list of
//! critical packages, kernel-package prefixes, and a shared-library heuristic
//! that lets applications whose name merely starts with "lib" through.

use crate::pkg::{Package, Protection};

/// Packages whose removal breaks the OS, the desktop session, or the tool
/// itself.
pub const APT_CRITICAL: &[&str] = &[
    "apt",
    "apt-utils",
    "aptitude",
    "dpkg",
    "base-files",
    "base-passwd",
    "bash",
    "coreutils",
    "dash",
    "debianutils",
    "diffutils",
    "findutils",
    "grep",
    "gzip",
    "init-system-helpers",
    "libc-bin",
    "libc6",
    "login",
    "passwd",
    "shadow",
    "adduser",
    "mount",
    "tar",
    "util-linux",
    "zlib1g",
    "sudo",
    "systemd",
    "systemd-sysv",
    "systemd-resolved",
    "systemd-logind",
    "systemd-timesyncd",
    "polkitd",
    "policykit-1",
    "polkit",
    "pkexec",
    "snapd",
    "flatpak",
    "ubuntu-desktop",
    "ubuntu-desktop-minimal",
    "ubuntu-standard",
    "ubuntu-minimal",
    "ubuntu-session",
    "ubuntu-release-upgrader-core",
    "gnome-shell",
    "gnome-session",
    "gnome-control-center",
    "gdm3",
    "gdm",
    "xorg",
    "xserver-xorg-core",
    "xserver-xorg",
    "wayland",
    "network-manager",
    "network-manager-gnome",
    "netplan.io",
    "iproute2",
    "linux-generic",
    "linux-headers-generic",
    "libssl3",
    "libgtk-3-0",
    "libgtk-4-1",
    "libglib2.0-0",
    "libstdc++6",
    "gcc-12-base",
    "gcc-13-base",
    "gcc-14-base",
    "gnupg",
    "perl-base",
    "mawk",
    "ncurses-base",
    "ncurses-bin",
    "zstd",
    "lzma",
    "xz-utils",
];

/// Critical packages on rpm based systems (Fedora, RHEL, openSUSE).
pub const RPM_CRITICAL: &[&str] = &[
    "bash",
    "coreutils",
    "filesystem",
    "glibc",
    "glibc-common",
    "glibc-minimal-langpack",
    "setup",
    "rpm",
    "rpm-libs",
    "dnf",
    "dnf-plugins-core",
    "yum",
    "systemd",
    "util-linux",
    "util-linux-core",
    "shadow-utils",
    "basesystem",
    "fedora-release",
    "redhat-release",
    "sles-release",
    "opensuse-release",
    "libstdc++",
    "zlib",
    "sudo",
    "polkit",
    "polkitd",
    "libgcc",
    "libselinux",
    "pcre2",
    "gawk",
    "sed",
    "grep",
    "tar",
    "gzip",
    "shadow-utils",
];

/// Critical packages on Arch based systems.
pub const PACMAN_CRITICAL: &[&str] = &[
    "bash",
    "coreutils",
    "filesystem",
    "glibc",
    "pacman",
    "systemd",
    "util-linux",
    "util-linux-libs",
    "shadow",
    "sudo",
    "linux",
    "linux-firmware",
    "gcc",
    "gcc-libs",
    "binutils",
    "make",
    "fakeroot",
    "glibc-headers",
    "arch-install-scripts",
];

/// Critical packages on Alpine.
pub const APK_CRITICAL: &[&str] = &[
    "alpine-baselayout",
    "alpine-keys",
    "apk",
    "apk-tools",
    "busybox",
    "busybox-binsh",
    "ca-certificates-bundle",
    "libc-utils",
    "musl",
    "musl-utils",
    "ssl_client",
    "zlib",
    "alpine-conf",
    "openrc",
    "alpine-base",
];

/// Snap base runtimes and shared content snaps other snaps depend on.
pub const SNAP_PROTECTED: &[&str] = &[
    "snapd", "bare", "core", "core16", "core18", "core20", "core22", "core24", "core26",
];

/// Reject package names that could be interpreted as options or shell input.
///
/// Package managers are invoked without a shell, but a name starting with `-`
/// would still be parsed as a flag, and a name containing path separators could
/// point at an arbitrary file for the file-based backends.
pub fn validate_package_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("package name cannot be empty".to_string());
    }
    if name.len() > 200 {
        return Err("package name is too long".to_string());
    }
    if name.starts_with('-') {
        return Err(format!("invalid package name '{name}'"));
    }
    if name.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '/' | '\\' | '<' | '>' | '|' | '&' | ';' | '`' | '$' | '\0' | '"' | '\''
            )
    }) {
        return Err(format!("invalid package name '{name}'"));
    }
    // A space is allowed: an AppImage is named after its file, and the file
    // of a release often carries one. Every package manager is invoked
    // without a shell and with `--` before the names, so a space is data,
    // not a second argument.

    Ok(())
}

/// Reason why a package must not be removed, or `None` when it is safe.
pub fn protection_reason(backend: &str, name: &str) -> Option<String> {
    protection_of(backend, name).map(|(_, reason)| reason)
}

/// The same answer, with the version of the package.
///
/// An RPM kernel is not one package but one name with several installed
/// versions: `kernel-core-6.12.5-200.fc41` and `kernel-core-6.12.5-300.fc41`
/// are both installed, and only the version tells the old one from the one
/// the machine needs. The name alone cannot answer that question.
pub fn protection_reason_versioned(backend: &str, name: &str, version: &str) -> Option<String> {
    let base = name.split(':').next().unwrap_or(name);
    let lower = base.to_ascii_lowercase();
    match backend {
        "rpm" | "dnf" | "yum" | "zypper" => {
            rpm_protection_versioned(&lower, version).map(|(_, reason)| reason)
        }
        "pacman" if crate::kernels::is_pacman_kernel(&lower) => {
            match crate::kernels::known_kernel("pacman", &lower, version) {
                Some(false) => None,
                Some(true) => Some(format!("'{lower}' is the kernel that is running now")),
                None => Some(format!("'{lower}' is a kernel package")),
            }
        }
        "apk" if crate::kernels::is_apk_kernel(&lower) => {
            match crate::kernels::known_kernel("apk", &lower, version) {
                Some(false) => None,
                Some(true) => Some(format!("'{lower}' is the kernel that is running now")),
                None => Some(format!("'{lower}' is a kernel package")),
            }
        }
        _ => protection_reason(backend, name),
    }
}

/// Why a package must not be removed, and the reason why.
///
/// The two are told apart because the user has to know them apart: the
/// packages the system needs are essential, the libraries are needed by the
/// other programs.
pub fn protection_of(backend: &str, name: &str) -> Option<(Protection, String)> {
    // Multiarch qualified names such as "libc6:amd64" refer to the same package.
    let base = name.split(':').next().unwrap_or(name);
    let lower = base.to_ascii_lowercase();

    match backend {
        "apt" => apt_protection(&lower),
        "rpm" | "dnf" | "yum" | "zypper" => rpm_protection(&lower),
        "pacman" => pacman_protection(&lower),
        "apk" => apk_protection(&lower),
        "snap" => snap_protection(&lower),
        "flatpak" => None,
        "appimage" => appimage_protection(base),
        _ => None,
    }
}

/// Convenience wrapper for a listed package.
pub fn package_protection(pkg: &Package) -> Option<String> {
    protection_reason(pkg.backend, &pkg.name)
}

fn apt_protection(n: &str) -> Option<(Protection, String)> {
    if APT_CRITICAL.contains(&n) {
        return Some((
            Protection::Critical,
            format!("'{n}' is a system-critical package"),
        ));
    }
    // The metapackages of the kernels point at the kernel that is installed
    // next: removing one stops the updates of the kernel.
    if n == "linux-generic"
        || n.starts_with("linux-generic-")
        || n == "linux-image-generic"
        || n.starts_with("linux-image-generic-")
        || n == "linux-headers-generic"
        || n.starts_with("linux-headers-generic-")
    {
        return Some((
            Protection::Critical,
            format!("'{n}' is a kernel metapackage"),
        ));
    }
    // A versioned kernel is protected only while the machine runs it. Every
    // other installed kernel is offered in the kernel dialog with a warning,
    // so an old one can be removed to win back space.
    if crate::kernels::is_kernel_package(n) {
        return match crate::kernels::known_kernel("apt", n, "") {
            Some(false) => None,
            Some(true) => Some((
                Protection::Critical,
                format!("'{n}' is a kernel the system needs to start"),
            )),
            // The list of the kernels has not been read: keep the name.
            None => Some((Protection::Critical, format!("'{n}' is a kernel package"))),
        };
    }
    // Shared libraries are not applications; removing them breaks other apps.
    // "libreoffice-*" and friends are applications and stay allowed.
    if is_library_name(n) {
        return Some((Protection::Library, format!("'{n}' is a shared library")));
    }
    None
}

fn rpm_protection(n: &str) -> Option<(Protection, String)> {
    rpm_protection_versioned(n, "")
}

/// The RPM protection of one installed version of a package.
///
/// A kernel that is not the one the machine runs is an ordinary package:
/// removing it wins back disk space without touching the kernel that starts
/// the machine. The list of the kernels is read by the backend before the
/// safety rules run; a kernel that is not in that list is kept.
fn rpm_protection_versioned(n: &str, version: &str) -> Option<(Protection, String)> {
    if RPM_CRITICAL.contains(&n) {
        return Some((
            Protection::Critical,
            format!("'{n}' is a system-critical package"),
        ));
    }
    // The firmware the kernel loads for the hardware is not a kernel image,
    // but removing it can leave a machine without its disk or network. It is
    // kept, and it never appears in the kernel dialog.
    if n.starts_with("kernel-firmware") {
        return Some((
            Protection::Critical,
            format!("'{n}' is firmware the kernel loads"),
        ));
    }
    if is_rpm_kernel(n) {
        return match crate::kernels::known_kernel("rpm", n, version) {
            Some(false) => None,
            Some(true) => Some((
                Protection::Critical,
                format!("'{n}' is a kernel the system needs to start"),
            )),
            None => Some((Protection::Critical, format!("'{n}' is a kernel package"))),
        };
    }
    // The boot chain and the tool that writes its entries: removing one
    // leaves a machine that cannot start.
    if n.starts_with("grub2")
        || n.starts_with("shim")
        || n == "efibootmgr"
        || n == "systemd-boot"
        || n.starts_with("dracut")
    {
        return Some((
            Protection::Critical,
            format!("'{n}' is part of the boot chain"),
        ));
    }
    if n.starts_with("glibc") || n.starts_with("libgcc") {
        return Some((
            Protection::Library,
            format!("'{n}' is a core runtime library"),
        ));
    }
    None
}

/// True when an RPM name is a kernel or one of its parts.
///
/// The names of the families are not listed: `kernel-core`, `kernel-default`,
/// `kernel-rt` and a derivative kernel such as `kernel-cachyos` all follow the
/// same rule. The kernel module explains how a name is read.
fn is_rpm_kernel(n: &str) -> bool {
    // A Debian-style kernel name can reach an RPM backend when a package of
    // another ecosystem is described by it; keeping it protected is safe.
    n.starts_with("linux-image-")
        || n.starts_with("linux-headers-")
        || crate::kernels::is_rpm_kernel_package(n)
}

fn pacman_protection(n: &str) -> Option<(Protection, String)> {
    if PACMAN_CRITICAL.contains(&n) {
        return Some((
            Protection::Critical,
            format!("'{n}' is a system-critical package"),
        ));
    }
    if n.starts_with("linux") || n.starts_with("mkinitcpio") || n.starts_with("systemd") {
        return Some((
            Protection::Critical,
            format!("'{n}' is a kernel or boot component"),
        ));
    }
    if n.starts_with("glibc") {
        return Some((
            Protection::Library,
            format!("'{n}' is a core runtime library"),
        ));
    }
    None
}

fn apk_protection(n: &str) -> Option<(Protection, String)> {
    if APK_CRITICAL.contains(&n) {
        return Some((
            Protection::Critical,
            format!("'{n}' is a system-critical package"),
        ));
    }
    if n.starts_with("linux-") {
        return Some((Protection::Critical, format!("'{n}' is a kernel package")));
    }
    None
}

fn snap_protection(n: &str) -> Option<(Protection, String)> {
    if SNAP_PROTECTED.contains(&n) {
        return Some((
            Protection::Critical,
            format!("'{n}' is a Snap base runtime"),
        ));
    }
    if n.starts_with("gtk-") || n.starts_with("gnome-") || n.ends_with("-gtk3") {
        return Some((
            Protection::Library,
            format!("'{n}' is a shared Snap runtime"),
        ));
    }
    None
}

fn appimage_protection(path: &str) -> Option<(Protection, String)> {
    // Never let the program delete the copy of itself that is currently running.
    if let Some(running) = std::env::var_os("APPIMAGE") {
        if std::path::Path::new(&running) == std::path::Path::new(path) {
            return Some((
                Protection::Other,
                "this is the running copy of the program".to_string(),
            ));
        }
    }
    None
}

/// True when the package looks like an application rather than a library or a
/// metapackage. Used to decide what to show in the interactive picker.
pub fn looks_like_app(pkg: &Package) -> bool {
    if pkg.is_protected() {
        return false;
    }
    !is_library_name(&pkg.name)
}

/// What a package is, from the point of view of the person who removes it.
///
/// The kinds are what the interface tells apart: the packages the system
/// needs are never removed, the drivers carry the hardware, the libraries are
/// needed by other programs, the dependencies were pulled in by themselves,
/// and the applications are the programs the user asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The system needs it: removing it would break the machine.
    Essential,
    /// A driver: a kernel module, or the part of the display, printing or
    /// sound stack that talks to the hardware.
    Driver,
    /// A library: other programs need it.
    Library,
    /// A package that was pulled in automatically, as a dependency.
    Dependency,
    /// A program that was asked for.
    Application,
}

/// True when the name of a package is the one of a shared library.
///
/// The libraries of a system start with "lib" and hold a version or a dash:
/// "libgtk-3-0", "libc6". The programs whose name only starts with "lib"
/// are not libraries: "libreoffice", "librewolf".
pub fn is_library_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let base = n.split(':').next().unwrap_or(&n);
    if !base.starts_with("lib") || base.starts_with("libre") || base.len() <= 3 {
        return false;
    }
    // A package that carries runnable tools is a program, whatever its name
    // begins with: `libnotify-bin`, `libinput-bin` and the like are commands
    // the user may remove. The packages of shared libraries themselves are
    // libraries, and the interface warns before removing them.
    if base.ends_with("-bin") || base.ends_with("-utils") || base.ends_with("-tools") {
        return false;
    }
    let after = &base[3..];
    after.contains('-') || after.chars().any(|c| c.is_ascii_digit())
}

/// True when the package carries a driver.
///
/// Linux has no single field that says "driver". The kernel keeps its drivers
/// in modules, and every distribution packages those modules its own way; the
/// display, printing, scanning and video-acceleration drivers are ordinary
/// packages that their name tells apart. The rules follow the conventions of
/// each family instead of guessing from the description, which is translated
/// and often says "driver" for a tool that is not one.
///
/// Firmware is deliberately not a driver: it is data the driver loads, and
/// removing it can leave the hardware without a working driver. The kernel
/// images and the kernel module collections are not drivers either: they
/// carry the modules of the machine, they are not a driver of a device.
pub fn is_driver(pkg: &Package) -> bool {
    let base = pkg.name.split(':').next().unwrap_or(&pkg.name);
    let n = base.to_ascii_lowercase();
    if n.is_empty() {
        return false;
    }

    // A kernel module is not always a driver of hardware. The file systems
    // and the packet filters build modules too, and they belong to the
    // storage and the network stacks, not to the drivers of a device.
    if matches!(
        n.as_str(),
        "zfs-dkms" | "spl-dkms" | "openafs-modules-dkms" | "xtables-addons-dkms"
    ) {
        return false;
    }

    // The conventions that are the same everywhere: a module built for the
    // running kernel, the X drivers, the printer and scanner drivers, and
    // the user-space parts of the graphics stack.
    let common = (n != "dkms" && (n.ends_with("-dkms") || n.contains("-dkms-")))
        || (n != "kmod"
            && !n.starts_with("kmod-libs")
            && !n.starts_with("kmod-devel")
            && !n.starts_with("kmod-tools")
            && (n.starts_with("kmod-") || n.starts_with("akmod-")))
        || n.contains("-kmp-")
        || n.starts_with("xserver-xorg-video-")
        || n.starts_with("xserver-xorg-input-")
        || n.starts_with("xorg-x11-drv-")
        || n.starts_with("xf86-video-")
        || n.starts_with("xf86-input-")
        || n.starts_with("printer-driver-")
        || n.starts_with("scanner-driver-")
        || n.ends_with("-va-driver")
        || n.ends_with("-va-drivers")
        || n.contains("-va-driver-")
        || n.ends_with("-vdpau-driver")
        || n.ends_with("-vdpau-drivers")
        || n.ends_with("-vulkan-drivers")
        || n.ends_with("-vaapi-driver")
        || n.ends_with("-dri-drivers")
        || n.ends_with("-omx-drivers")
        || n.ends_with("-dri")
        || n == "mesa-dri"
        || n.ends_with("-mesa-dri")
        // The metapackages that pull in the video-acceleration drivers.
        || n.starts_with("va-driver-")
        || n.starts_with("vdpau-driver-")
        // The printer and scanner drivers that do not use the
        // `printer-driver-` prefix of Debian: the vendor stacks and the
        // backends of SANE. Data, tools and the printing system itself are
        // not drivers.
        || n == "hplip"
        || n == "sane-airscan"
        || n == "libsane-hpaio"
        || n == "bluez-cups"
        || n.starts_with("epson-inkjet-printer-")
        || n.starts_with("canon-cups-")
        || n.starts_with("canon-lbp")
        || n.starts_with("canon-print-")
        || n.starts_with("cnijfilter-")
        || n.starts_with("scangearmp")
        || n.starts_with("brother-cups-wrapper-")
        || n.starts_with("brother-lpr-drivers-")
        || n.starts_with("brscan")
        || n.starts_with("samsung-unified-driver")
        // A biometric reader and the drivers of an LCD panel are drivers of
        // a device too.
        || n.starts_with("biometric-driver-")
        || n == "lcdproc-extra-drivers"
        // The names that end in `-driver` or `-drivers` are not all drivers:
        // a database or a browser calls its backend a driver too. The part
        // before the suffix must name hardware.
        || driver_suffix_names_hardware(&n)
        // The vendor packages that do not use the suffix.
        || n.starts_with("mir-graphics-drivers-")
        || n == "libvdpau-va-gl"
        || n == "libvdpau-va-gl1"
        || n == "libvdpau_va_gl1"
        || n == "gutenprint"
        || n == "gutenprint-cups"
        || n == "splix"
        || n == "sane"
        || n.starts_with("sane-backends-drivers-")
        || n.starts_with("libfprint-2-tod1-")
        || n == "amdvlk"
        || n == "lib32-amdvlk"
        || n.starts_with("intel-media-driver")
        || n == "mesa-vdpau"
        || n == "lib32-mesa-vdpau"
        || n == "xorgxrdp"
        || n == "r8168"
        || n == "r8101"
        || n == "r8125"
        || n == "acpi_call"
        || n == "bbswitch"
        || n == "tp_smapi"
        || n == "v4l2loopback"
        || n.starts_with("nvidia-headless-")
        || n.starts_with("nvidia-legacy-")
        || n == "ipp-usb";
    if common {
        return true;
    }

    match pkg.backend {
        // Debian and Ubuntu name the metapackage of the card's stack and the
        // source of the module after the card. The modules themselves are
        // shipped for each kernel in a package of their own.
        "apt" => {
            n.starts_with("nvidia-driver-")
                || n.starts_with("nvidia-kernel-")
                || n.starts_with("nvidia-open-")
                || n.starts_with("linux-modules-nvidia-")
                || n.starts_with("linux-objects-nvidia-")
                || n.starts_with("linux-signatures-nvidia-")
                || n.starts_with("linux-main-modules-nvidia-")
                || n.starts_with("linux-main-modules-v4l2loopback-")
                || n == "bcmwl-kernel-source"
                || n.starts_with("virtualbox-guest-x11")
        }
        // Fedora and openSUSE add the X driver of the card to the module.
        "rpm" | "dnf" | "yum" | "zypper" => {
            n.starts_with("nvidia-driver-")
                || n.starts_with("nvidia-kernel-")
                || n.starts_with("nvidia-open-")
                || n.starts_with("nvidia-video-")
        }
        // Arch names the driver itself, and its Vulkan drivers by the API.
        // The 32-bit packages follow the same names after `lib32-`.
        "pacman" => {
            is_pacman_nvidia(&n)
                || n == "broadcom-wl"
                || n.starts_with("broadcom-wl-")
                // Arch keeps the DRI drivers of the free stacks in `mesa`
                // itself, so the package is the graphics driver there.
                || n == "mesa"
                || n == "lib32-mesa"
                || is_vulkan_driver(&n)
                || n.strip_prefix("lib32-").is_some_and(is_vulkan_driver)
        }
        // Alpine follows the same names as Arch for the cards and the API,
        // and adds the Mesa packages that carry the DRI and Vulkan drivers.
        "apk" => {
            is_pacman_nvidia(&n)
                || is_vulkan_driver(&n)
                || n.starts_with("mesa-vulkan-")
                || n.starts_with("mesa-dri-")
                || n.starts_with("mesa-va-")
                || n.starts_with("mesa-vdpau-")
        }
        // A Flatpak, a Snap, an AppImage or a program in the home carries no
        // driver of the machine: the drivers of the machine are not inside an
        // application sandbox.
        _ => false,
    }
}

/// The names Arch gives the NVIDIA driver: `nvidia`, `nvidia-lts`,
/// `nvidia-open`, and the branches `nvidia-390xx`.
///
/// The utilities and the settings of the card are not the driver: their name
/// starts with `nvidia-` too, but not with one of these words.
fn is_pacman_nvidia(n: &str) -> bool {
    if n == "nvidia" {
        return true;
    }
    let Some(rest) = n.strip_prefix("nvidia-") else {
        return false;
    };
    rest.starts_with("lts")
        || rest.starts_with("open")
        || rest.starts_with("dkms")
        || rest.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// The Vulkan drivers of Arch and Alpine: `vulkan-intel`, `vulkan-radeon`,
/// `vulkan-nouveau`, `vulkan-swrast`.
///
/// The loader, the headers, the tools and the validation layers start with
/// `vulkan-` too and are not drivers.
fn is_vulkan_driver(n: &str) -> bool {
    if !n.starts_with("vulkan-") {
        return false;
    }
    // The loaders, the headers, the tools, the documentation and the layers
    // are not drivers, whatever the vendor of the card.
    !n.contains("layer")
        && !n.contains("loader")
        && !n.contains("header")
        && !n.contains("tool")
        && !n.contains("util")
        && !n.contains("doc")
        && !n.contains("sample")
        && !n.contains("test")
        && !matches!(n, "vulkan-validationlayers")
}

/// True when a name that ends in `-driver` or `-drivers` names hardware.
///
/// The suffix alone is not enough: a database, a browser or a plotting
/// library calls its backend a driver too. The part before the suffix must
/// carry a word of the hardware stacks.
fn driver_suffix_names_hardware(n: &str) -> bool {
    let Some(prefix) = n
        .strip_suffix("-drivers")
        .or_else(|| n.strip_suffix("-driver"))
    else {
        return false;
    };
    const HARDWARE: &[&str] = &[
        "acpi",
        "alsa",
        "amd",
        "amdgpu",
        "asus",
        "atheros",
        "audio",
        "backlight",
        "battery",
        "bcm",
        "biometric",
        "bluetooth",
        "bochs",
        "broadcom",
        "brother",
        "camera",
        "canon",
        "catalyst",
        "cirrus",
        "clevo",
        "controller",
        "corsair",
        "cuda",
        "dell",
        "display",
        "displaylink",
        "dri",
        "drm",
        "dvb",
        "elan",
        "epson",
        "ethernet",
        "fbdev",
        "fglrx",
        "fingerprint",
        "gamepad",
        "gigabyte",
        "gpio",
        "gpu",
        "graphics",
        "goodix",
        "hda",
        "hid",
        "hp",
        "hplip",
        "hwmon",
        "hyperv",
        "i2c",
        "i915",
        "input",
        "intel",
        "joystick",
        "kernel",
        "kyocera",
        "lcd",
        "lenovo",
        "lexmark",
        "logitech",
        "marvell",
        "media",
        "mediatek",
        "mellanox",
        "mesa",
        "msi",
        "netronome",
        "network",
        "nouveau",
        "nuvoton",
        "nvidia",
        "oki",
        "opengl",
        "pci",
        "printer",
        "qlogic",
        "qxl",
        "qualcomm",
        "radeon",
        "razer",
        "realtek",
        "ricoh",
        "rocm",
        "rtl",
        "rtw",
        "samsung",
        "sane",
        "scanner",
        "snd",
        "sof",
        "sound",
        "spi",
        "steelseries",
        "synaptics",
        "system76",
        "tablet",
        "thermal",
        "toshiba",
        "touchpad",
        "touchscreen",
        "tuxedo",
        "usb",
        "uvc",
        "v4l",
        "vaapi",
        "vdpau",
        "vesa",
        "video",
        "virtio",
        "vmware",
        "vulkan",
        "wacom",
        "webcam",
        "wifi",
        "wireless",
        "xen",
        "xf86",
        "xorg",
        "xserver",
        "xerox",
    ];
    prefix
        .split(['-', '_', '.'])
        .any(|part| HARDWARE.contains(&part))
}

/// Why removing the package deserves a warning even when it is allowed.
///
/// The system-critical packages return nothing because they are refused
/// outright. A shared library, a driver or a package that was pulled in as a
/// dependency is the user's decision: the interface must warn, not block.
pub fn removal_warning(pkg: &Package) -> Option<String> {
    if pkg.is_protected() {
        return None;
    }
    if let Some(reason) = pkg.warning_reason() {
        return Some(reason.to_string());
    }
    match kind(pkg) {
        Kind::Driver => Some(format!("'{}' is a driver", pkg.name)),
        Kind::Library => Some(format!("'{}' is a shared library", pkg.name)),
        Kind::Dependency => Some(format!("'{}' was installed as a dependency", pkg.name)),
        Kind::Essential | Kind::Application => None,
    }
}

/// The kind of a package.
///
/// A package the system cannot work without is essential. A driver is a
/// driver, whatever installed it, and even when its name makes it look like a
/// library: the interface tells the user what it is and warns before the
/// removal. A library is a library. A package that was pulled in
/// automatically is a dependency. The rest are the programs.
pub fn kind(pkg: &Package) -> Kind {
    if matches!(pkg.protection, Some(Protection::Critical)) {
        return Kind::Essential;
    }
    if is_driver(pkg) {
        return Kind::Driver;
    }
    if matches!(pkg.protection, Some(Protection::Library)) || is_library_name(&pkg.name) {
        return Kind::Library;
    }
    if pkg.auto {
        Kind::Dependency
    } else {
        Kind::Application
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(backend: &'static str, name: &str) -> Package {
        Package::new(backend, name)
    }

    /// A package of tools is a program the user may remove, even when its
    /// name begins with "lib"; a shared library keeps its library kind.
    #[test]
    fn the_tools_that_look_like_libraries_are_programs() {
        for name in [
            "libnotify-bin",
            "libinput-bin",
            "libimobiledevice-utils",
            "libguestfs-tools",
        ] {
            assert!(!is_library_name(name), "{name} carries commands");
            assert!(
                protection_of("apt", name).is_none(),
                "{name} must stay removable"
            );
        }
        for name in [
            "libnotify4",
            "libinput10",
            "libc6",
            "libssl3",
            "libgl1-mesa-dri",
        ] {
            assert!(is_library_name(name), "{name} is a shared library");
        }
    }

    /// The names the families use for the drivers are told apart from the
    /// tools that merely share the word.
    #[test]
    fn drivers_are_recognized_by_the_name_of_each_family() {
        // Debian and Ubuntu.
        for name in [
            "nvidia-dkms-580",
            "nvidia-driver-580",
            "nvidia-kernel-common-580",
            "nvidia-kernel-source-580",
            "xserver-xorg-video-nvidia-580",
            "xserver-xorg-input-wacom",
            "printer-driver-hpcups",
            "i965-va-driver",
            "intel-media-va-driver-non-free",
            "mesa-vulkan-drivers",
            "libgl1-mesa-dri",
            "libgl1-amber-dri",
            "rtl8812au-dkms",
            "linux-modules-nvidia-580-generic",
            "linux-objects-nvidia-580-generic",
            "linux-signatures-nvidia-6.8.0-31-generic",
            "linux-main-modules-v4l2loopback-7.0.0-38-generic",
            "nvidia-headless-580",
            "nvidia-legacy-340xx",
            "bcmwl-kernel-source",
            "mir-graphics-drivers-desktop",
            "libvdpau-va-gl1",
            "libfprint-2-tod1-goodix",
            "gutenprint",
            "splix",
            "sane",
            "xorgxrdp",
            "r8168",
            "virtualbox-guest-x11",
            "ipp-usb",
            "bluez-cups",
            "hplip",
            "sane-airscan",
            "libsane-hpaio",
            "va-driver-all",
        ] {
            assert!(is_driver(&package("apt", name)), "{name} is a driver");
        }
        // Tools, firmware, kernels and libraries are not drivers.
        for name in [
            "dkms",
            "kmod",
            "linux-firmware",
            "nvidia-utils-580",
            "nvidia-prime",
            "libnvidia-gl-580",
            "linux-modules-8.0.0-38-generic",
            "zfs-dkms",
            "spl-dkms",
            "xtables-addons-dkms",
        ] {
            assert!(!is_driver(&package("apt", name)), "{name} is not a driver");
        }

        // Fedora and openSUSE.
        for name in [
            "akmod-nvidia",
            "kmod-nvidia",
            "xorg-x11-drv-nvidia",
            "nvidia-driver-G06-kmp-default",
            "nvidia-video-G06",
            "mesa-dri-drivers",
            "intel-media-driver",
            "libva-intel-driver",
            "libva-vdpau-driver",
            "libva-mesa-driver",
            "libvdpau-va-gl",
            "sane-backends-drivers-scanners",
            "gutenprint",
            "splix",
            "ipp-usb",
            "xorgxrdp",
        ] {
            assert!(is_driver(&package("dnf", name)), "{name} is a driver");
        }
        assert!(!is_driver(&package("dnf", "kernel-modules-extra")));
        assert!(!is_driver(&package("dnf", "kmod-libs")));
        assert!(!is_driver(&package("dnf", "kmod-devel")));
        assert!(!is_driver(&package("zypper", "kernel-default")));
        assert!(!is_driver(&package("zypper", "kmod")));

        // Arch.
        for name in [
            "nvidia",
            "nvidia-lts",
            "nvidia-open-dkms",
            "nvidia-390xx",
            "xf86-video-intel",
            "vulkan-intel",
            "lib32-vulkan-intel",
            "lib32-vulkan-radeon",
            "broadcom-wl",
            "mesa",
            "lib32-mesa",
            "mesa-vdpau",
            "lib32-mesa-vdpau",
            "amdvlk",
            "lib32-amdvlk",
            "intel-media-driver",
            "libva-intel-driver",
            "libva-vdpau-driver",
            "libva-mesa-driver",
            "lib32-libva-intel-driver",
            "lib32-libva-mesa-driver",
            "sane",
            "gutenprint",
            "splix",
            "ipp-usb",
            "xorgxrdp",
            "r8168",
            "acpi_call",
            "bbswitch",
            "tp_smapi",
            "v4l2loopback",
        ] {
            assert!(is_driver(&package("pacman", name)), "{name} is a driver");
        }
        for name in [
            "nvidia-settings",
            "nvidia-utils",
            "vulkan-icd-loader",
            "lib32-vulkan-icd-loader",
            "vulkan-tools",
            "linux-firmware",
            "dkms",
        ] {
            assert!(
                !is_driver(&package("pacman", name)),
                "{name} is not a driver"
            );
        }

        // Alpine.
        assert!(is_driver(&package("apk", "mesa-vulkan-intel")));
        assert!(is_driver(&package("apk", "mesa-dri-gallium")));
        assert!(is_driver(&package("apk", "mesa-va-gallium")));
        assert!(is_driver(&package("apk", "mesa-vdpau-gallium")));
        assert!(is_driver(&package("apk", "nvidia-open")));
        assert!(is_driver(&package("apk", "xf86-video-sis")));
        for name in [
            "intel-media-driver",
            "libva-intel-driver",
            "libva-vdpau-driver",
            "libva-mesa-driver",
            "libvdpau-va-gl",
            "sane",
            "gutenprint",
            "splix",
            "ipp-usb",
            "xorgxrdp",
        ] {
            assert!(is_driver(&package("apk", name)), "{name} is a driver");
        }

        // A sandboxed application carries no driver of the machine.
        assert!(!is_driver(&package("flatpak", "org.nvidia.Driver")));
        assert!(!is_driver(&package("snap", "nvidia-driver-580")));
    }

    /// The word "driver" is not enough: a database, a browser or a plotting
    /// library uses it for a backend that is not hardware.
    #[test]
    fn the_driver_suffix_needs_a_hardware_word() {
        for name in [
            "intel-media-driver",
            "libva-intel-driver",
            "libva-vdpau-driver",
            "libva-mesa-driver",
            "displaylink-driver",
            "system76-driver",
            "tuxedo-drivers",
            "clevo-drivers",
            "nvidia-drivers",
            "mesa-vulkan-drivers",
            "printer-drivers",
            "scanner-drivers",
        ] {
            assert!(is_driver(&package("apt", name)), "{name} is a driver");
        }
        for name in [
            "onedriver",
            "driverctl",
            "mintdrivers",
            "ubuntu-drivers-common",
            "kexi-mysql-driver",
            "python3-clickhouse-driver",
            "node-log-driver",
            "node-websocket-driver",
            "libglobus-xio-gridftp-driver",
            "webkit2gtk-driver",
            "libvirt-daemon-driver-qemu",
            "plplot-driver-cairo",
            "libgutenprint9",
            "libhpmud0",
            "mesa-libgallium",
            "alsa-base",
            "linux-firmware",
            "nvidia-utils-580",
            "nvidia-prime",
            "libnvidia-gl-580",
            "nvidia-firmware-580",
            "cups-core-drivers",
            "cups-filters-core-drivers",
            "libsane1",
            "sane-utils",
            "libvulkan1",
            "vulkan-tools",
            "vulkan-validation-layers",
            "vulkan-mesa-layers",
            "vulkan-extensionlayer",
            "vulkan-samples",
        ] {
            assert!(!is_driver(&package("apt", name)), "{name} is not a driver");
        }
    }

    /// A driver that was pulled in automatically is still a driver, and a
    /// library marked as such keeps its safety kind.
    #[test]
    fn the_kind_tells_the_driver_from_the_dependency() {
        let mut driver = package("apt", "nvidia-dkms-580");
        driver.auto = true;
        assert_eq!(kind(&driver), Kind::Driver);

        let mut library = package("apt", "libnvidia-gl-580");
        library.protection = Some(Protection::Library);
        assert_eq!(kind(&library), Kind::Library);

        // The Mesa DRI package carries the graphics drivers, even though its
        // name starts with "lib". It is a driver, and a warning is enough:
        // only the essential packages are locked.
        let mut dri = package("apt", "libgl1-mesa-dri");
        dri.protection = Some(Protection::Library);
        assert_eq!(kind(&dri), Kind::Driver);
        assert!(dri.has_warning());
        assert!(!dri.is_protected());

        let mut essential = package("apt", "xserver-xorg-video-intel");
        essential.protection = Some(Protection::Critical);
        assert_eq!(kind(&essential), Kind::Essential);
    }

    /// Only the packages the system cannot start without are refused. The
    /// libraries, the drivers and the dependencies are the user's decision
    /// and carry a warning instead.
    #[test]
    fn only_essential_packages_are_blocked() {
        let mut essential = package("rpm", "glibc");
        essential.protection = Some(Protection::Critical);
        assert!(essential.is_protected());
        assert!(removal_warning(&essential).is_none());

        let mut library = package("rpm", "libpng16-16");
        library.protection = Some(Protection::Library);
        assert!(!library.is_protected());
        assert!(library.has_warning());
        assert!(removal_warning(&library).is_some());

        let mut dependency = package("rpm", "sl");
        dependency.auto = true;
        assert!(!dependency.is_protected());
        assert!(removal_warning(&dependency).is_some());

        // A plain application is removed without a warning.
        let application = package("rpm", "firefox");
        assert!(removal_warning(&application).is_none());
    }

    /// The base runtimes of Snap are the system of the snaps: they are
    /// refused like the essential packages of the machine. A shared runtime
    /// is a library, and an application is the user's decision.
    #[test]
    fn snap_runtimes_are_protected_and_applications_are_not() {
        for name in [
            "snapd", "bare", "core", "core16", "core18", "core20", "core22", "core24", "core26",
        ] {
            let (level, _) = protection_of("snap", name).expect(name);
            assert_eq!(level, Protection::Critical, "{name}");
        }
        assert!(protection_of("snap", "firefox").is_none());
        let (level, _) = protection_of("snap", "gnome-46-2404").expect("gnome runtime");
        assert_eq!(level, Protection::Library);
    }

    /// Every name a kernel carries on Fedora and openSUSE is refused, and the
    /// tools that merely share the word stay removable.
    #[test]
    fn every_kernel_name_of_rpm_is_protected() {
        for backend in ["rpm", "dnf", "yum", "zypper"] {
            for name in [
                "kernel",
                "kernel-core",
                "kernel-modules",
                "kernel-modules-core",
                "kernel-modules-extra",
                "kernel-devel",
                "kernel-default",
                "kernel-default-base",
                "kernel-default-extra",
                "kernel-rt",
                "kernel-rt-base",
                "kernel-firmware",
                "kernel-firmware-all",
                "kernel-source",
                "kernel-syms",
                "linux-image-6.8.0-38-generic",
                "linux-headers-6.8.0-38-generic",
            ] {
                let (level, _) = protection_of(backend, name).expect(name);
                assert_eq!(level, Protection::Critical, "{backend}: {name}");
            }
            for name in ["kernel-tools", "kernel-tools-libs", "kmod", "kmod-nvidia"] {
                assert!(
                    protection_of(backend, name).is_none(),
                    "{backend}: {name} must stay removable"
                );
            }
        }
    }

    /// The boot chain is refused on the distributions that use GRUB and shim.
    #[test]
    fn the_boot_chain_of_rpm_is_protected() {
        for name in [
            "grub2",
            "grub2-efi-x64",
            "grub2-tools",
            "shim",
            "shim-x64",
            "efibootmgr",
            "dracut",
            "dracut-network",
            "systemd-boot",
        ] {
            let (level, _) = protection_of("dnf", name).expect(name);
            assert_eq!(level, Protection::Critical, "{name}");
        }
    }

    /// A name with a space is the name of an AppImage file, not an injection:
    /// it stays a single argument because no shell is used.
    #[test]
    fn a_file_name_with_a_space_is_valid() {
        assert!(validate_package_name("Brave Browser-1.0.AppImage").is_ok());
        assert!(validate_package_name("-danger").is_err());
        assert!(validate_package_name("a/b").is_err());
        assert!(validate_package_name("a\nb").is_err());
    }
}

//! Tests of the rules that decide what a backend reports and what it refuses.
//!
//! They run alone, without a window and without the system: the folders they
//! need are made in a temporary directory of the test.

use vanish_buster_core::backends::{self, validate_removal};
use vanish_buster_core::pkg::{Package, Protection, RemoveOpts};
use vanish_buster_core::safety::{
    looks_like_app, protection_of, protection_reason, protection_reason_versioned,
    validate_package_name,
};

#[test]
fn a_program_installed_by_hand_is_an_application() {
    let mut package = Package::new("manual", "tuxpaint");
    assert!(looks_like_app(&package));

    // A library that only dependencies need is not one.
    package = Package::new("apt", "libsoundtouch1");
    assert!(!looks_like_app(&package));
    // A library whose name is a program ("libreoffice") is one.
    package = Package::new("apt", "libreoffice");
    assert!(looks_like_app(&package));
}

#[test]
fn the_packages_the_system_needs_are_protected() {
    assert!(protection_reason("apt", "apt").is_some());
    assert!(protection_reason("apt", "dpkg").is_some());
    assert!(protection_reason("apt", "libc6").is_some());
    assert!(protection_reason("apt", "systemd").is_some());
    // A program the user asked for is not.
    assert_eq!(protection_reason("apt", "tuxpaint"), None);
}

#[test]
fn a_name_that_could_hide_a_command_is_refused() {
    assert!(validate_package_name("7zip").is_ok());
    assert!(validate_package_name("").is_err());
    assert!(validate_package_name("a;rm -rf /").is_err());
    assert!(validate_package_name("../etc/passwd").is_err());
    // A name with a space is a real name: AppImages and launchers carry one.
    // It is passed as one argument and never through a shell.
    assert!(validate_package_name("name with spaces").is_ok());
    assert!(validate_package_name("a|b").is_err());
    assert!(validate_package_name("a&b").is_err());
    assert!(validate_package_name("a$(id)").is_err());
    assert!(validate_package_name("a\nb").is_err());
    assert!(validate_package_name("../../bin/sh").is_err());
}

/// The window refuses the same rows the engine refuses. The choice of
/// `--yes` never reaches this check: it runs again after the answer.
#[test]
fn no_manager_removes_an_essential_package_even_with_yes() {
    let cases: &[(&str, &str)] = &[
        ("apt", "libc6"),
        ("dnf", "glibc"),
        ("yum", "glibc"),
        ("zypper", "glibc"),
        ("pacman", "glibc"),
        ("apk", "musl"),
        ("snap", "snapd"),
    ];
    let backends = backends::all();
    for (id, name) in cases {
        let backend = backends
            .iter()
            .find(|backend| backend.id() == *id)
            .unwrap_or_else(|| panic!("no backend {id}"));
        let (level, _) = protection_of(id, name).unwrap_or_else(|| panic!("{id}: {name}"));
        assert_eq!(level, Protection::Critical, "{id}: {name}");

        let mut package = Package::new(id, *name);
        package.protection = Some(level);
        assert!(
            package.is_protected(),
            "the window must refuse {id}: {name}"
        );

        // The engine refuses regardless of what the confirmation said.
        let opts = RemoveOpts {
            assume_yes: true,
            ..RemoveOpts::default()
        };
        assert!(opts.assume_yes);
        let error = validate_removal(backend.as_ref(), std::slice::from_ref(&package))
            .expect_err("--yes must not remove an essential package");
        assert!(error.contains("refusing"), "{id}: {error}");
    }

    // Flatpak, AppImage and hand-installed programs own no part of the
    // system: they never mark a row essential, so the window has nothing to
    // refuse there.
    for id in ["flatpak", "appimage", "manual"] {
        assert!(protection_of(id, "org.example.App").is_none(), "{id}");
        assert!(protection_of(id, "tool").is_none(), "{id}");
    }
}

/// The running kernel and the boot chain are refused by every manager that
/// owns them, whatever version the list reports.
#[test]
fn kernels_and_the_boot_chain_are_refused_by_every_manager() {
    let cases: &[(&str, &str)] = &[
        ("apt", "linux-image-generic"),
        ("dnf", "kernel-core"),
        ("yum", "kernel"),
        ("zypper", "kernel-default"),
        ("rpm", "kernel-modules-extra"),
        ("pacman", "linux"),
        ("apk", "linux-lts"),
    ];
    for (id, name) in cases {
        let (level, _) = protection_of(id, name).unwrap_or_else(|| panic!("{id}: {name}"));
        assert_eq!(level, Protection::Critical, "{id}: {name}");
        assert!(
            protection_reason_versioned(id, name, "1.0-1").is_some(),
            "{id}: {name} must be refused with any version"
        );
    }

    for name in [
        "grub2",
        "grub2-efi-x64",
        "shim",
        "shim-x64",
        "dracut",
        "systemd-boot",
    ] {
        assert!(
            protection_reason_versioned("dnf", name, "").is_some(),
            "{name} is part of the boot chain"
        );
    }
}

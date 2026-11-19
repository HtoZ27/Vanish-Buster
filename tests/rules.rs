//! Tests of the rules that decide what a backend reports and what it refuses.
//!
//! They run alone, without a window and without the system: the folders they
//! need are made in a temporary directory of the test.

use vanish_buster_core::pkg::Package;
use vanish_buster_core::safety::{looks_like_app, protection_reason, validate_package_name};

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

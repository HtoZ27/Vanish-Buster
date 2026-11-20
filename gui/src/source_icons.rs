//! The mark of the package manager a package belongs to.
//!
//! A package that a person can start carries its own icon in its desktop
//! file. A library, a driver and a dependency carry none, and the card used
//! to fall back to the first letter of the name. The pictures here say more:
//! they name the ecosystem the package came from, so an `apt` package, a
//! Flatpak and a program built by hand are told apart at a glance.
//!
//! The pictures are embedded in the binary: the window must work before any
//! icon theme is installed, and the mark of a source must not depend on the
//! files of the machine. They are drawn in the list of the table (with
//! `texture`) and in the card of a package (`bytes`).

use std::sync::{Mutex, OnceLock};

use raven::{Rid, Rtexture_create, Rtexture_destroy, Rtexture_is_valid, R_INVALID_ID};

/// The picture of a package manager, by the identifier of its backend.
///
/// A backend without a picture returns nothing; the card then keeps the
/// first letter, which always works.
pub fn bytes(backend: &str) -> Option<&'static [u8]> {
    Some(match backend {
        "apt" => APT,
        "dnf" | "yum" => RPM,
        "zypper" => OPENSUSE,
        "pacman" => ARCH,
        "apk" => APK,
        "flatpak" => FLATPAK,
        "snap" => SNAP,
        "appimage" => APPIMAGE,
        "manual" => MANUAL,
        _ => return None,
    })
}

/// The texture of a package manager, drawn in the list of the table.
///
/// The texture is made once per backend and kept in a cache: the caller is
/// the thread that draws the window, and the icons of the table ask while a
/// row is drawn.
pub fn texture(backend: &str) -> Rid {
    static CACHE: OnceLock<Mutex<Vec<(String, Rid)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut cache = cache.lock().unwrap();

    if let Some(position) = cache.iter().position(|(kept, _)| kept == backend) {
        let (_, texture) = cache.remove(position);
        if unsafe { Rtexture_is_valid(texture) } != 0 {
            cache.push((backend.to_string(), texture));
            return texture;
        }
        unsafe { Rtexture_destroy(texture) };
    }

    let Some(bytes) = bytes(backend) else {
        return R_INVALID_ID;
    };
    let texture =
        unsafe { Rtexture_create(bytes.as_ptr() as *const std::os::raw::c_char, bytes.len()) };
    if unsafe { Rtexture_is_valid(texture) } == 0 {
        return R_INVALID_ID;
    }
    cache.push((backend.to_string(), texture));
    texture
}

const APT: &[u8] = include_bytes!("../../assets/sources/apt.png");
const RPM: &[u8] = include_bytes!("../../assets/sources/rpm.png");
const OPENSUSE: &[u8] = include_bytes!("../../assets/sources/opensuse.png");
const ARCH: &[u8] = include_bytes!("../../assets/sources/arch.png");
const APK: &[u8] = include_bytes!("../../assets/sources/apk.png");
const FLATPAK: &[u8] = include_bytes!("../../assets/sources/flatpak.png");
const SNAP: &[u8] = include_bytes!("../../assets/sources/snap.png");
const APPIMAGE: &[u8] = include_bytes!("../../assets/sources/appimage.png");
const MANUAL: &[u8] = include_bytes!("../../assets/sources/manual.png");

#[cfg(test)]
mod tests {
    use super::*;

    const BACKENDS: [&str; 10] = [
        "apt", "dnf", "yum", "zypper", "pacman", "apk", "flatpak", "snap", "appimage", "manual",
    ];

    #[test]
    fn every_backend_has_a_png() {
        for backend in BACKENDS {
            let picture = bytes(backend).unwrap_or_else(|| panic!("{backend} has no picture"));
            assert_eq!(&picture[..4], b"\x89PNG", "{backend} is not a PNG");
            assert_eq!(picture[25], 6, "{backend} has no alpha channel");
            assert!(picture.len() > 1000, "{backend} is too small to be an icon");
        }
    }

    #[test]
    fn a_backend_without_a_picture_is_left_to_its_letter() {
        assert!(bytes("fake").is_none());
        assert!(bytes("").is_none());
    }
}

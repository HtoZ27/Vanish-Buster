//! Keeps the Vulkan loader from opening the drivers of GPUs this machine does
//! not have.
//!
//! The loader enumerates every ICD manifest it finds and maps each driver
//! library. `libvulkan_lvp` (the software renderer) and `libvulkan_radeon`
//! both link LLVM, so on an NVIDIA machine the process maps about 45 MB of
//! LLVM that it never uses. The loader has its own switch for this:
//! `VK_LOADER_DRIVERS_DISABLE`. The program names the drivers of the vendors
//! that are not in the machine and leaves every other driver alone. An older
//! loader that does not know the variable ignores it, which only means the
//! old memory use.
//!
//! The filter is a hint, never a requirement. When a card cannot be read, or
//! the filtered start fails, the program retries with the full list.

use std::path::Path;

/// The variable the Vulkan loader reads before it creates an instance.
const DISABLE_VAR: &str = "VK_LOADER_DRIVERS_DISABLE";

/// The variables a user, a launcher or a sandbox can use to choose drivers.
/// When one of them is set, the program must not put its own list on top.
const USER_VARS: &[&str] = &[
    "VK_ICD_FILENAMES",
    "VK_DRIVER_FILES",
    "VK_LOADER_DRIVERS_SELECT",
    "VK_LOADER_DRIVERS_DISABLE",
];

/// The known PCI vendors and the ICD manifests that belong to them.
///
/// The loader matches the patterns against the manifest file name. A `*`
/// keeps them working when a distribution adds an architecture suffix
/// (`radeon_icd.x86_64.json`).
const VENDORS: &[(u32, &[&str])] = &[
    (0x10de, &["*nvidia*", "*nouveau*"]),
    (0x1002, &["*radeon*"]),
    (0x8086, &["*intel*"]),
    (0x13b5, &["*asahi*"]),
    (0x1af4, &["*virtio*"]),
    (0x1ae0, &["*gfxstream*"]),
];

/// Software renderers: useful only when the machine has no GPU driver.
const SOFTWARE: &[&str] = &["*lvp*", "*lavapipe*", "*swiftshader*"];

/// The value for `VK_LOADER_DRIVERS_DISABLE`, or `None` when the program
/// should leave the loader alone.
///
/// `drm` is normally `/sys/class/drm`; the argument lets the tests use a
/// small tree of their own.
pub fn disable_list(drm: &Path) -> Option<String> {
    let vendors = present_vendors(drm);
    if vendors.is_empty() {
        // A container or a virtual machine may hide /sys/class/drm. Without a
        // card to reason about, disabling anything could remove the only
        // working driver; the software renderer stays available.
        return None;
    }
    let mut patterns: Vec<&str> = SOFTWARE.to_vec();
    for (vendor, icds) in VENDORS {
        if !vendors.contains(vendor) {
            patterns.extend_from_slice(icds);
        }
    }
    Some(patterns.join(","))
}

/// The PCI vendor ids of the DRM cards in `drm`.
fn present_vendors(drm: &Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut vendors = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !is_card(&name) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path().join("device/vendor")) else {
            continue;
        };
        if let Some(vendor) = parse_vendor(&text) {
            if !vendors.contains(&vendor) {
                vendors.push(vendor);
            }
        }
    }
    vendors
}

/// `card0`, `card1`, … but not `card0-DP-1` and not `renderD128`.
fn is_card(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("card") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit())
}

/// `0x10de\n` → `0x10de`.
fn parse_vendor(text: &str) -> Option<u32> {
    let text = text.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))?;
    u32::from_str_radix(hex, 16).ok()
}

/// Add the filter for this run. Returns the list when the program set the
/// variable; the caller must call [`clear`] once the renderer has started.
pub fn apply() -> Option<String> {
    if USER_VARS
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        return None;
    }
    let list = disable_list(Path::new("/sys/class/drm"))?;
    std::env::set_var(DISABLE_VAR, &list);
    Some(list)
}

/// Remove the filter after the Vulkan instance exists, so that the package
/// managers and the browser the program starts do not inherit it.
pub fn clear() {
    std::env::remove_var(DISABLE_VAR);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("vanish-buster-drm-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn card(dir: &Path, name: &str, vendor: &str) {
        let device = dir.join(name).join("device");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::write(device.join("vendor"), vendor).unwrap();
    }

    #[test]
    fn a_card_is_not_a_connector_or_a_render_node() {
        assert!(is_card("card0"));
        assert!(is_card("card12"));
        assert!(!is_card("card"));
        assert!(!is_card("card0-DP-1"));
        assert!(!is_card("renderD128"));
    }

    #[test]
    fn a_vendor_is_read_in_hex() {
        assert_eq!(parse_vendor("0x10de\n"), Some(0x10de));
        assert_eq!(parse_vendor("0X1002"), Some(0x1002));
        assert_eq!(parse_vendor("10de"), None);
        assert_eq!(parse_vendor("0xzz"), None);
    }

    #[test]
    fn an_nvidia_machine_keeps_nvidia_and_disables_the_others() {
        let dir = fixture("nvidia");
        card(&dir, "card0", "0x10de\n");
        let list = disable_list(&dir).expect("a filter");
        assert!(list.contains("*lvp*"));
        assert!(list.contains("*radeon*"));
        assert!(list.contains("*intel*"));
        assert!(!list.contains("*nvidia*"));
        assert!(!list.contains("*nouveau*"));
    }

    #[test]
    fn a_machine_with_two_gpus_keeps_both() {
        let dir = fixture("hybrid");
        card(&dir, "card0", "0x1002\n");
        card(&dir, "card1", "0x10de\n");
        let list = disable_list(&dir).expect("a filter");
        assert!(!list.contains("*radeon*"));
        assert!(!list.contains("*nvidia*"));
        assert!(list.contains("*intel*"));
        assert!(list.contains("*lvp*"));
    }

    #[test]
    fn an_empty_or_unreadable_tree_leaves_the_loader_alone() {
        let dir = fixture("empty");
        assert_eq!(disable_list(&dir), None);
        assert_eq!(disable_list(&dir.join("missing")), None);
    }

    #[test]
    fn a_connector_with_a_vendor_file_is_not_a_card() {
        let dir = fixture("connector");
        card(&dir, "card0-DP-1", "0x10de\n");
        assert_eq!(disable_list(&dir), None);
    }
}

// Tells cargo where the Raven library is.
//
//   RAVEN_LIB_DIR   the folder that holds libraven.so / raven.lib / libraven.a
//   RAVEN_STATIC    set to 1 to link the static library (and what it needs)
//
// Local change (this copy of Raven is vendored in the project): when the
// static library is missing, it is built from the C sources that sit two
// folders up, so that a fresh checkout builds with a single "cargo build".
// The build needs cmake and a C compiler; the archive lands in
// RAVEN_LIB_DIR and the objects in a "build" folder next to it.

use std::env;
use std::fs::read_dir;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=RAVEN_LIB_DIR");
    println!("cargo:rerun-if-env-changed=RAVEN_STATIC");
    if let Ok(dir) = env::var("RAVEN_LIB_DIR") {
        println!("cargo:rustc-link-search=native={}", dir);
    }
    let is_static = env::var("RAVEN_STATIC")
        .map(|value| value == "1")
        .unwrap_or(false);
    println!(
        "cargo:rustc-link-lib={}=raven",
        if is_static { "static" } else { "dylib" }
    );
    if is_static {
        if let Ok(dir) = env::var("RAVEN_LIB_DIR") {
            let folder = library_folder(&dir);
            build_if_needed(&folder);
        }
        // the library is copied into the rlib of this crate: cargo must see when it changes
        if let Ok(dir) = env::var("RAVEN_LIB_DIR") {
            for name in &["libraven.a", "raven.lib"] {
                let path = Path::new(&dir).join(name);
                if path.exists() {
                    println!("cargo:rerun-if-changed={}", path.display());
                }
            }
        }
        let target = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        let (libs, frameworks): (&[&str], &[&str]) = match target.as_str() {
            "windows" => (&["user32", "gdi32", "shell32", "comdlg32", "ole32"], &[]),
            "linux" => (&["X11", "dl", "pthread", "m"], &[]),
            "macos" => (
                &["objc"],
                &[
                    "AppKit",
                    "QuartzCore",
                    "Metal",
                    "UserNotifications",
                    "Foundation",
                    "CoreFoundation",
                ],
            ),
            _ => (&[], &[]),
        };
        for lib in libs {
            println!("cargo:rustc-link-lib={}", lib);
        }
        for framework in frameworks {
            println!("cargo:rustc-link-lib=framework={}", framework);
        }
    }
}

/// The folder of the library, as an absolute path.
fn library_folder(dir: &str) -> PathBuf {
    let path = PathBuf::from(dir);
    if path.is_absolute() {
        return path;
    }
    // A relative path is relative to the root of the workspace, which is four
    // folders above the output directory of this build script.
    let out = env::var("OUT_DIR").unwrap_or_default();
    match Path::new(&out).ancestors().nth(4) {
        Some(root) => root.join(path),
        None => path,
    }
}

/// Build the C library when it is out of date.
///
/// "Out of date" means the archive is missing, or a source of Raven (the
/// `src` and `include` folders under its root, the `CMakeLists.txt`) is
/// newer than the archive. The folders stay watched by cargo the same way:
/// a local change to the vendored library then rebuilds it, instead of
/// waiting with an old binary.
fn build_if_needed(lib_dir: &Path) {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    // bindings/rust -> bindings -> the root of Raven
    let source = match manifest.ancestors().nth(2) {
        Some(root) => root.to_path_buf(),
        None => {
            println!("cargo:warning=the sources of Raven are not next to this crate");
            return;
        }
    };
    if !source.join("CMakeLists.txt").exists() {
        println!("cargo:warning=the sources of Raven are missing; libraven.a was not built");
        return;
    }
    // watched even when nothing has to be built, so the next build of the
    // crate sees a change of the C sources
    println!(
        "cargo:rerun-if-changed={}",
        source.join("CMakeLists.txt").display()
    );
    println!("cargo:rerun-if-changed={}", source.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        source.join("include").display()
    );

    let archive = lib_dir.join("libraven.a");
    if archive.exists() && !sources_newer(&archive, &source) {
        return;
    }

    let build_dir = lib_dir
        .parent()
        .map(|parent| parent.join("build"))
        .unwrap_or_else(|| lib_dir.join("build"));

    println!(
        "cargo:rerun-if-changed={}",
        source.join("CMakeLists.txt").display()
    );
    println!("cargo:rerun-if-changed={}", source.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        source.join("include").display()
    );

    let _ = std::fs::create_dir_all(lib_dir);

    let configure = Command::new("cmake")
        .arg("-S")
        .arg(&source)
        .arg("-B")
        .arg(&build_dir)
        .args(["-DCMAKE_BUILD_TYPE=Release"])
        .args(["-DRAVEN_BUILD_SHARED=OFF"])
        .args(["-DRAVEN_BUILD_EXAMPLES=OFF"])
        .args(["-DRAVEN_BUILD_TOOLS=OFF"])
        .args(["-DRAVEN_BUILD_TESTS=OFF"])
        .args(["-DRAVEN_BUILD_WEB=OFF"])
        .args(["-DRAVEN_FETCH_VULKAN_HEADERS=OFF"])
        .arg(format!(
            "-DCMAKE_ARCHIVE_OUTPUT_DIRECTORY={}",
            lib_dir.display()
        ))
        .arg(format!(
            "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY={}",
            lib_dir.display()
        ))
        .status();
    match configure {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("cmake could not prepare Raven ({})", status),
        Err(error) => panic!("cmake is needed to build Raven: {}", error),
    }

    let jobs = env::var("NUM_JOBS").unwrap_or_else(|_| "4".to_string());
    let build = Command::new("cmake")
        .arg("--build")
        .arg(&build_dir)
        .arg("--config")
        .arg("Release")
        .arg("-j")
        .arg(&jobs)
        .status();
    match build {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("the build of Raven failed ({})", status),
        Err(error) => panic!("cmake is needed to build Raven: {}", error),
    }

    if !archive.exists() {
        panic!("Raven was built but {} is missing", archive.display());
    }
    println!("cargo:rerun-if-changed={}", archive.display());
}

/// R_TRUE when any file of the sources of Raven is newer than the archive.
fn sources_newer(archive: &Path, source: &Path) -> bool {
    let archive_time = match archive.metadata().and_then(|m| m.modified()) {
        Ok(time) => time,
        Err(_) => return true,
    };
    let entries = match read_dir(source) {
        Ok(entries) => entries,
        Err(_) => return true,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                if sources_newer(archive, &path) {
                    return true;
                }
            }
            _ => {
                if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                    if modified > archive_time {
                        return true;
                    }
                }
            }
        }
    }
    false
}

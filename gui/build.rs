// Builds the optional OpenGL backend.
//
// Raven has no OpenGL renderer: the application registers a custom one when
// `--gl` is asked for. The renderer is plain C and needs no GL/EGL development
// packages — libEGL is loaded at run time and the GL functions come from
// eglGetProcAddress. The only generated piece is the GLSL source: Raven's
// WebGL shaders are reused, with the ES version line changed to desktop GLSL.
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let gl = manifest.join("gl");
    let generated = out.join("gl");
    fs::create_dir_all(&generated).expect("cannot create the OpenGL build folder");

    println!("cargo:rerun-if-changed={}", gl.join("gl_defs.h").display());
    println!(
        "cargo:rerun-if-changed={}",
        gl.join("gl_loader.c").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        gl.join("gl_backend.c").display()
    );

    for name in ["shaders.h", "effects.h"] {
        let file = manifest.join("../vendor/raven/src/render/webgl").join(name);
        println!("cargo:rerun-if-changed={}", file.display());
        let source = fs::read_to_string(&file).expect("Raven's WebGL GLSL is missing");
        let mut source = source.replace("#version 300 es\\n", "#version 330 core\\n");
        if name == "shaders.h" {
            // One value decides the transparency of a glass card. The stock
            // shader derives it from what is behind the card; on desktop GL
            // that makes the words wash out. Make cards fully opaque here.
            source = source
                .replace("\\tvec3 color = mix(sharp, blurred, frost);\\n",
                         "\\tvec3 color = vec3(0.0);\\n")
                .replace("\\tcolor += around * (1.0 - color) * bend * 0.45 * v_border_color.a;\\n",
                         "\\tcolor += vec3(0.0);\\n")
                .replace("\\tfloat alpha = clamp(1.0 - (1.0 - v_color.a) * (1.0 - behind) + v_border_color.a * line * line * lit, 0.0, 1.0);\\n",
                         "\\tfloat alpha = 1.0;\\n");
        }
        fs::write(generated.join(name), source).expect("cannot write the GLSL header");
    }

    let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let raven_include = manifest.join("../vendor/raven/include");
    let mut objects = Vec::new();
    for name in ["gl_loader.c", "gl_backend.c"] {
        let object = generated.join(format!("{}.o", name));
        let status = Command::new(&cc)
            .arg("-O2")
            .arg("-std=gnu11")
            .arg("-fPIC")
            .arg("-pthread")
            .arg("-I")
            .arg(&gl)
            .arg("-I")
            .arg(&generated)
            .arg("-I")
            .arg(&raven_include)
            .arg("-I")
            .arg(manifest.join("../vendor/raven/src"))
            .arg("-c")
            .arg(gl.join(name))
            .arg("-o")
            .arg(&object)
            .status()
            .expect("a C compiler is needed for the OpenGL backend");
        assert!(status.success(), "cannot compile {}", name);
        objects.push(object);
    }

    let archive = generated.join("libvanishgl.a");
    let _ = fs::remove_file(&archive);
    let ar = env::var("AR").unwrap_or_else(|_| "ar".to_string());
    let status = Command::new(ar)
        .arg("rcs")
        .arg(&archive)
        .args(&objects)
        .status()
        .expect("ar is needed for the OpenGL backend");
    assert!(status.success(), "cannot archive the OpenGL backend");

    println!("cargo:rustc-link-search=native={}", generated.display());
    println!("cargo:rustc-link-lib=static=vanishgl");
    println!("cargo:rustc-link-lib=dl");
    println!("cargo:rustc-link-lib=pthread");
}

use std::{env, path::PathBuf, process::Command};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ghostty = root.join("vendor/ghostty");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("vt");
    let lib = out.join("lib/libghostty-vt.a");

    // Zig defaults to the build machine's own CPU, which crashes (SIGILL) on older CPUs. Build for a baseline CPU
    // unless asked otherwise (e.g. LMUX_ZIG_CPU=native for a local-only build).
    let cpu = env::var("LMUX_ZIG_CPU").unwrap_or_else(|_| "baseline".into());
    let stamp = out.join(format!(".cpu-{cpu}"));

    if !lib.exists() || !stamp.exists() {
        let _ = std::fs::remove_dir_all(&out);
        let zig = env::var("ZIG").unwrap_or_else(|_| "zig".into());
        let status = Command::new(&zig)
            .current_dir(&ghostty)
            .args(["build", "-Demit-lib-vt", "-Doptimize=ReleaseFast"])
            .arg(format!("-Dcpu={cpu}"))
            .arg("--prefix")
            .arg(&out)
            .status()
            .expect("failed to run zig (install Zig 0.17.0 and put it on PATH)");
        assert!(status.success(), "zig build of libghostty-vt failed");
        // Force static linking: ld64 prefers a dylib over the .a when both are in the search path.
        if let Ok(rd) = std::fs::read_dir(out.join("lib")) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.contains(".dylib") || n.contains(".so") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        std::fs::write(&stamp, b"").expect("write cpu stamp");
    }

    cc::Build::new()
        .file("csrc/shim.c")
        .include(out.join("include"))
        .warnings(false)
        .compile("lmuxshim");

    println!("cargo:rustc-link-search=native={}", out.join("lib").display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Room for dylibbundler to rewrite install names when packaging the .app.
        println!("cargo:rustc-link-arg=-Wl,-headerpad_max_install_names");
    }
    println!("cargo:rerun-if-env-changed=LMUX_ZIG_CPU");
    println!("cargo:rerun-if-changed=csrc/shim.c");
    println!("cargo:rerun-if-changed=build.rs");
}

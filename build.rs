use std::{env, path::PathBuf, process::Command};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ghostty = root.join("vendor/ghostty");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("vt");
    let lib = out.join("lib/libghostty-vt.a");

    if !lib.exists() {
        let zig = env::var("ZIG").unwrap_or_else(|_| "zig".into());
        let status = Command::new(&zig)
            .current_dir(&ghostty)
            .args(["build", "-Demit-lib-vt", "-Doptimize=ReleaseFast", "--prefix"])
            .arg(&out)
            .status()
            .expect("failed to run zig (install Zig 0.17.0 and put it on PATH)");
        assert!(status.success(), "zig build of libghostty-vt failed");
    }

    cc::Build::new()
        .file("csrc/shim.c")
        .include(out.join("include"))
        .warnings(false)
        .compile("lmuxshim");

    println!("cargo:rustc-link-search=native={}", out.join("lib").display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
    println!("cargo:rerun-if-changed=csrc/shim.c");
    println!("cargo:rerun-if-changed=build.rs");
}

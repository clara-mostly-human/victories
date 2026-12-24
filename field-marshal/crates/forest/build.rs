// Builds the kernels' functions for the processor (every machine) and, on macOS with a macOS 26 SDK (Metal 4), the Objective-C shim.
// Where the shim does not compile the crate is built without it, and `metal` is not there. The kernels are compiled from source at run
// time by Metal, so no Xcode is needed.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../gpusearch/src/gs.h");
    println!("cargo:rustc-check-cfg=cfg(forest_metal)");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    let ran = |c: &mut Command| c.status().map(|s| s.success()).unwrap_or(false);
    let (cpp, objc, lib) = (out.join("forest.o"), out.join("shim.o"), out.join("libforest.a"));
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O3", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-Wno-pass-failed", "-ffp-contract=off", "-I../gpusearch/src", "-c", "src/forest.cpp", "-o"]).arg(&cpp)), "src/forest.cpp did not compile");
    let _ = std::fs::remove_file(&lib);
    let mut ar = Command::new("ar");
    ar.arg("rcs").arg(&lib).arg(&cpp);
    if mac {
        println!("cargo:rustc-link-lib=c++");
        if ran(Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"]).arg(&objc)) {
            ar.arg(&objc);
            println!("cargo:rustc-cfg=forest_metal");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=Foundation");
        } else {
            println!("cargo:warning=the GPU's part (crates/forest/src/shim.m) did not compile: built without it");
        }
    } else {
        println!("cargo:rustc-link-lib=stdc++");
    }
    assert!(ran(&mut ar));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=forest");
}

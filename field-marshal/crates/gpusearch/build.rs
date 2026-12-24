// Builds the C++ side (the tree, and the kernels' functions for the processor: every machine) and,
// on macOS with a macOS 26 SDK (Metal 4), the Objective-C shim. Where the shim does not compile the
// crate is built without it and `flow::open` says so: the bot then plays as it does without this
// search. The kernels are compiled from source at run time by Metal, so no Xcode is needed.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=GPUSEARCH_APART");
    println!("cargo:rustc-check-cfg=cfg(gpusearch)");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    let ran = |c: &mut Command| c.status().map(|s| s.success()).unwrap_or(false);
    let (cpp, lines, wave, cores, objc, lib) = (out.join("cpu.o"), out.join("lines.o"), out.join("wave.o"), out.join("cores.o"), out.join("shim.o"), out.join("libgsearch.a"));
    // (-ffp-contract=off: no fused steps, so that every machine and compiler gets the same sums. With them two turns that are due alike in `flow_reply` part)
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O2", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-ffp-contract=off", "-c", "src/cpu.cpp", "-o"]).arg(&cpp).args(std::env::var_os("GPUSEARCH_APART").map(|_| "-DAPART"))), "src/cpu.cpp did not compile");
    // (half floats, which every x86 processor of the last ten years has)
    let vectors: &[&str] = if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") { &["-mavx2", "-mf16c"] } else { &[] };
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O3", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-ffp-contract=off", "-c", "src/lines.cpp", "-o"]).arg(&lines).args(vectors)), "src/lines.cpp did not compile");
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O3", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-Wno-pass-failed", "-ffp-contract=off", "-c", "src/wave.cpp", "-o"]).arg(&wave)), "src/wave.cpp did not compile");
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O3", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-Wno-pass-failed", "-c", "src/cores.cpp", "-o"]).arg(&cores)), "src/cores.cpp did not compile");
    // (-O3 -fno-math-errno: whole vectors at a time)
    let core = out.join("corenet.o");
    assert!(ran(Command::new(if mac { "clang" } else { "cc" }).args(["-std=gnu11", "-O3", "-fno-math-errno", "-Wall", "-DACCELERATE_NEW_LAPACK", "-c", "src/corenet.c", "-o"]).arg(&core)), "src/corenet.c did not compile");
    let _ = std::fs::remove_file(&lib);
    let mut ar = Command::new("ar");
    ar.arg("rcs").arg(&lib).arg(&cpp).arg(&lines).arg(&wave).arg(&cores).arg(&core);
    if mac {
        println!("cargo:rustc-link-lib=c++");
        println!("cargo:rustc-link-lib=framework=Accelerate");
        if ran(Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"]).arg(&objc)) {
            ar.arg(&objc);
            println!("cargo:rustc-cfg=gpusearch");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=CoreML");
            println!("cargo:rustc-link-lib=framework=CoreVideo");
        } else {
            println!("cargo:warning=the GPU search (crates/gpusearch/src/shim.m) did not compile: built without it");
        }
    } else {
        println!("cargo:rustc-link-lib=stdc++");
    }
    assert!(ran(&mut ar));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=gsearch");
}

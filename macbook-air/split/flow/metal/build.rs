// The C++ copy of the kernels (every machine) and the Metal shim (macOS). The kernels themselves are compiled from source at
// run time by Metal, so no Xcode is needed.
use std::process::Command;
fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rustc-check-cfg=cfg(gpu)");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    let ran = |c: &mut Command| c.status().map(|s| s.success()).unwrap_or(false);
    let (cpp, objc) = (out.join("cpu.o"), out.join("shim.o"));
    assert!(ran(Command::new(if mac { "clang++" } else { "c++" }).args(["-std=c++17", "-O2", "-g", "-Wall", "-Wno-unknown-pragmas", "-Wno-unused-function", "-c", "src/cpu.cpp", "-o"]).arg(&cpp)), "src/cpu.cpp did not compile");
    let lib = out.join("libgsearch.a");
    let _ = std::fs::remove_file(&lib);
    let mut ar = Command::new("ar");
    ar.arg("rcs").arg(&lib).arg(&cpp);
    if mac {
        assert!(ran(Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"]).arg(&objc)), "src/shim.m did not compile");
        ar.arg(&objc);
        println!("cargo:rustc-cfg=gpu");
        println!("cargo:rustc-link-lib=framework=Metal");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=c++");
    } else {
        println!("cargo:rustc-link-lib=stdc++");
    }
    assert!(ran(&mut ar));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=gsearch");
}

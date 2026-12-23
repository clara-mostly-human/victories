// Builds the Objective-C shim and links Metal (macOS only; elsewhere `MoveGpu::open` says there is no GPU). The kernels are
// compiled from source at run time by Metal, so no Xcode is needed.

fn main() {
    println!("cargo:rerun-if-changed=src/shim.m");
    println!("cargo:rustc-check-cfg=cfg(movegpu)");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let (obj, lib) = (out.join("movegpu.o"), out.join("libmovegpushim.a"));
    let _ = std::fs::remove_file(&lib);
    let ran = |c: &mut std::process::Command| c.status().map(|s| s.success()).unwrap_or(false);
    if !ran(std::process::Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"]).arg(&obj)) || !ran(std::process::Command::new("ar").arg("rcs").arg(&lib).arg(&obj)) {
        println!("cargo:warning=crates/movegpu/src/shim.m did not compile: built without the GPU");
        return;
    }
    println!("cargo:rustc-cfg=movegpu");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=movegpushim");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=Foundation");
}

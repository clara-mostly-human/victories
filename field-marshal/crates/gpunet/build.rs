// Builds the Objective-C shim and links Metal, on macOS with a macOS 26 SDK (Metal 4). Anywhere
// else, or when the shim does not compile, the crate is built without it and `GpuNet::open`
// says so: the bot then plays as it does without a GPU. The kernels are compiled from source at
// run time by Metal, so no Xcode is needed.

fn main() {
    println!("cargo:rerun-if-changed=src/shim.m");
    println!("cargo:rerun-if-changed=src/ane.m");
    println!("cargo:rustc-check-cfg=cfg(gpunet)");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let (obj, ane) = (out.join("gpunet.o"), out.join("anenet.o"));
    let lib = out.join("libgpunetshim.a");
    let _ = std::fs::remove_file(&lib);
    let ran = |c: &mut std::process::Command| c.status().map(|s| s.success()).unwrap_or(false);
    if !ran(std::process::Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"]).arg(&obj)) || !ran(std::process::Command::new("xcrun").args(["clang", "-fobjc-arc", "-O2", "-c", "src/ane.m", "-o"]).arg(&ane)) || !ran(std::process::Command::new("ar").arg("rcs").arg(&lib).arg(&obj).arg(&ane)) {
        println!("cargo:warning=the GPU reader (crates/gpunet/src/shim.m) did not compile: built without it");
        return;
    }
    println!("cargo:rustc-cfg=gpunet");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=gpunetshim");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=CoreML");
    println!("cargo:rustc-link-lib=framework=CoreVideo");
}

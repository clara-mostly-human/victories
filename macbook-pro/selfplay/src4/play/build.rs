// Builds the Objective-C shim into a static library and links Metal (macOS only). The kernel
// itself is compiled from source at run time by Metal, so no Xcode is needed.

fn main() {
    println!("cargo:rerun-if-changed=src/shim.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let obj = out.join("shim.o");
    let lib = out.join("libnetshim.a");
    let st = std::process::Command::new("xcrun")
        .args(["clang", "-fobjc-arc", "-O2", "-c", "src/shim.m", "-o"])
        .arg(&obj)
        .status()
        .expect("cannot run clang");
    assert!(st.success(), "shim.m did not compile");
    let _ = std::fs::remove_file(&lib);
    let st = std::process::Command::new("ar").arg("rcs").arg(&lib).arg(&obj).status().expect("cannot run ar");
    assert!(st.success(), "ar failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=netshim");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=CoreML");
    println!("cargo:rustc-link-lib=framework=CoreVideo");
    println!("cargo:rustc-link-lib=framework=Foundation");
}

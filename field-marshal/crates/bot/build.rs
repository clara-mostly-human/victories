//! The solver lives in `src/bin/grow3.rs`. The bot solves positions live with the very same code
//! (`storeplay`), so it is taken into the library as a module: its text, with the doc comments of
//! the file as plain comments and `main` under another name.
fn main() {
    let from = "src/bin/grow3.rs";
    println!("cargo:rerun-if-changed={from}");
    println!("cargo:rerun-if-changed=build.rs");
    let text = std::fs::read_to_string(from).expect("src/bin/grow3.rs");
    let mut out = String::with_capacity(text.len());
    let mut renamed = 0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("//!") {
            out.push_str("//");
            out.push_str(rest);
        } else if line == "fn main() {" {
            renamed += 1;
            out.push_str("pub fn grow3_main() {");
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    assert_eq!(renamed, 1, "src/bin/grow3.rs has no plain `fn main() {{`");
    let to = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("grow3_solver.rs");
    std::fs::write(to, out).unwrap();
}

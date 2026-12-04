//! hashchk FILE...: re-simulate each replay on this engine and report the first tick whose state hash differs.
use victris_engine::replay::{parse_replay, verify_replay};
fn main() {
    for f in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&f).unwrap();
        let name = f.rsplit('/').next().unwrap().to_string();
        match parse_replay(&text) {
            Err(e) => println!("{name} PARSE {e}"),
            Ok(r) => match verify_replay(&r) {
                Ok(v) => println!("{name} OK ticks {} hashes {}", v.ticks, v.hashes_checked),
                Err(d) => {
                    println!("{name} DIVERGE tick {} {}", d.tick, d.message);
                    if let Some(o) = d.ours { println!("   ours: {}", &o[..o.len().min(1500)]); }
                }
            },
        }
    }
}

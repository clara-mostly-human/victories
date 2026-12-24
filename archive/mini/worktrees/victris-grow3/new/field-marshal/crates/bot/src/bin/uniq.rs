//! Counts positions in replays and how many are distinct under the store's fingerprint.
//! uniq LIST.txt DEPTH OUT_PREFIX : LIST holds .jsonl.gz replay paths. Each tick gives one
//! position per fighter (the fighter to move's view). Prints totals for all positions and for
//! fighters within 6 tiles, and writes the sorted distinct keys (u64, folded) to OUT_PREFIX.all
//! and OUT_PREFIX.near so several lists can be merged afterwards.
use marshal::store;
use std::io::Write;
use victris_engine::replay::parse_replay;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let list = std::fs::read_to_string(&a[1]).expect("list");
    let depth: u32 = a[2].parse().expect("depth");
    let prefix = &a[3];
    let (mut all, mut near): (Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new());
    let (mut games, mut bad) = (0u64, 0u64);
    for path in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(o) = std::process::Command::new("gzip").arg("-dc").arg(path).output() else { bad += 1; continue };
        let Ok(text) = String::from_utf8(o.stdout) else { bad += 1; continue };
        let r = match parse_replay(&text) { Ok(r) => r, Err(er) => { if bad < 3 { eprintln!("{path}: {er:?}"); } bad += 1; continue } };
        games += 1;
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        for t in r.ticks.iter() {
            if s.result.is_some() { break; }
            let (pa, pb) = (s.fighters[0].pos, s.fighters[1].pos);
            let d = (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs());
            for x in 0..2 {
                let (k, _) = store::pattern(e, &s, x, depth);
                let k = (k as u64) ^ ((k >> 64) as u64);
                all.push(k);
                if d <= 6 { near.push(k); }
            }
            e.step(&mut s, &t.turns);
        }
    }
    let (na, nn) = (all.len(), near.len());
    all.sort_unstable(); all.dedup();
    near.sort_unstable(); near.dedup();
    println!("games {games} unreadable {bad}; positions {na}, distinct {}; within 6 tiles {nn}, distinct {}", all.len(), near.len());
    for (name, v) in [("all", &all), ("near", &near)] {
        let mut f = std::io::BufWriter::new(std::fs::File::create(format!("{prefix}.{name}")).expect("out"));
        for k in v.iter() { f.write_all(&k.to_le_bytes()).unwrap(); }
    }
}

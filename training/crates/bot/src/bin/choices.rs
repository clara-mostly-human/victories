//! choices MAP NET LINES MANY OUT FILE.own...: what the training's search chooses, for another search to be checked against. MANY positions of lesson games
//! with the other in sight (at most two a game, both free to act), each searched afresh with LINES lines as a training turn is (`ownplay`'s book). A line of
//! JSON each: the position (`situation::to_json`) with when its side last saw the other and the pads (`State::since`), the lines, the network's value and the search's for fighter 0 (the mean of the lines, and the root solved
//! as a table), and for both fighters every turn with its lines, its mean result and its share of the solved table.
//! CHECK=1: also counts the positions where the value is the very one written in the lesson, for games of `ownplay` with FRESH=1 and --no-store.
use serde_json::json;
use std::io::Write;
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{Engine, FState};

/// A training turn's search on MAP: the open map has no shot mask, no second set of odds and no summed aims.
pub fn training(map: &str) -> PvConfig {
    let walls = map != "arena-21";
    PvConfig {
        c: 1.5, fpu: 0.2, even: 0.05, even_root: 0.25, depth: 80, max_nodes: 150_000, lead_at: 256, corner: if walls { [3; 2] } else { [0; 2] }, reach: true, whole: true,
        dodge: walls, dodge_into: walls, sum_aims: walls as u8, ..Default::default()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // (as `ownplay` reads the network: its second layer in whole numbers of 16 bits, the same scores to about 0.0001)
    victris_engine::pvnet::SHORT.store(true, Relaxed);
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let (lines, many): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut turns = Vec::new();
    for mut g in a[5..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        g.with_since(&e);
        let l: Vec<_> = g.recs.iter().filter(|r| r.kind == SEEN && r.s.fighters.iter().all(|f| f.state == FState::Idle)).collect();
        for k in [l.len() / 3, l.len() * 2 / 3] {
            if let Some(r) = l.get(k) { turns.push((r.s, r.q)) }
        }
    }
    turns.truncate(many);
    let (check, same) = (std::env::var("CHECK").is_ok(), AtomicUsize::new(0));
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![String::new(); turns.len()]));
    std::thread::scope(|sc| for _ in 0..4 {
        sc.spawn(|| while let Some((i, s, was)) = { let i = next.fetch_add(1, Relaxed); turns.get(i).map(|s| (i, &s.0, s.1)) } {
            let mut search = Search::new(&e, &net, training(&a[0]));
            search.iterate(s, lines);
            let (table, worth) = search.root_settled(s);
            // (games played without a kept tree and without stored positions: the value in the lesson is this search's)
            if let Some(q) = was.filter(|_| check) {
                if q == worth || q == search.value() { same.fetch_add(1, Relaxed); }
            }
            let list = search.root();
            let side = |x: usize| list[x].iter().map(|t| json!({ "turn": format!("{:x}", t.0.pack().unwrap()), "lines": t.1, "mean": t.2,
                "table": table[x].iter().find(|u| u.0 == t.0).map_or(0.0, |u| u.1) })).collect::<Vec<_>>();
            let line = json!({ "map": a[0], "state": marshal::situation::to_json(&e, s), "since": { "who": s.since.who, "other": s.since.other, "pads": s.since.pads }, "lines": lines, "net_value": search.net_value(), "value": search.value(), "table_value": worth, "turns": [side(0), side(1)] });
            out.lock().unwrap()[i] = line.to_string();
        });
    });
    let mut f = std::fs::File::create(&a[4]).unwrap();
    out.into_inner().unwrap().iter().for_each(|l| writeln!(f, "{l}").unwrap());
    println!("{} positions of {} searched with {lines} lines{}", turns.len(), a[0], if check { format!("; {} with the very value of their lesson", same.load(Relaxed)) } else { String::new() });
}

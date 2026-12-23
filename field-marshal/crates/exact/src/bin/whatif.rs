//! whatif DIR LIST NET OUT [--lines 400] [--tries 8] [--ticks 24] [--ms 60] [--at-once 4] [--deep 6] [--ours MS]: what each move really brings. From positions of recorded
//! games (LIST: name TAB replay TAB tick TAB seat) every move the three layers offer is made once, then both play on with today's network search, `lines` a
//! tick, their turns drawn by its shares; everything in sight. The other's first turn and the draws are the same for every move of a position.
//! `--ours`: our side goes on with the three layers instead, the exact solver having MS milliseconds a tick.
//! `--aims`: in place of the offered moves every tile our frost can be thrown at, with the move of our best way that throws it, and that move without.
//! A line of json for each position in OUT: `ways` with what the layers say of each, whether it is the turn of the network's own search ("today") or the
//! one really played, the hp dealt less those taken, healed ones too, after 6, 12 and `ticks` ticks, and what the search says of the position 1, 6, 12 and `ticks` ticks later (from -1 to 1), each as the mean of all tries.

use serde_json::json;
use std::io::Write;
use std::sync::Mutex;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng, Search};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::movemap::turn_of;
use victris_engine::setupbook::weapons;
use victris_engine::state::State;
use victris_engine::tactics::{attack_of, played};
use victris_engine::turn::{AttackIn, TargetIn};
use victris_engine::{Engine, RawTurn};
use victris_exact::{go_of, layers::Layers};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (lines, tries, ticks, ms) = (number("--lines", 400) as u32, number("--tries", 8), number("--ticks", 24), number("--ms", 60));
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", number("--deep", 6)).unwrap();
    let ours = number("--ours", 0) as f64 / 1e3;
    let net = PvNet::load(std::path::Path::new(&args[2])).expect("cannot read the network");
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let positions: Vec<&str> = list.lines().collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let marks = [1, 6, 12, ticks];
    // the hp dealt less those taken (and healed), and the search's opinion, for fighter `x` at each of `marks`
    let go_on = |s: &State, x: usize, first: [RawTurn; 2], rng: &mut Rng| -> ([f64; 4], [f64; 4]) {
        let (mut n, mut hp, mut seen, mut sum) = (*s, [0.0; 4], [0.0; 4], 0);
        let mut turns = first;
        for t in 1..=ticks {
            if n.result.is_none() {
                let was = n.fighters.map(|f| f.hp);
                l.e.step(&mut n, &turns);
                // (healed counts as well)
                let lost = [0, 1].map(|i| was[i] - n.fighters[i].hp);
                sum += lost[1 - x] - lost[x];
            }
            let mut worth = outcome(&n).unwrap_or(0.0);
            if n.result.is_none() {
                let mut search = Search::new(l.e, &net, PvConfig::default());
                search.iterate(&n, lines);
                worth = search.value();
                turns = search.root().map(|v| pick(&v.iter().map(|v| (v.0, v.1)).collect::<Vec<_>>(), 1.0, rng));
                if ours > 0.0 {
                    turns[x] = l.turn(&n, x, ours, 1).map_or(RawTurn::IDLE, |p| p.turn);
                }
            }
            for k in (0..4).filter(|k| marks[*k] == t) {
                (hp[k], seen[k]) = (sum as f64, if x == 0 { worth } else { -worth } as f64);
            }
        }
        (hp, seen)
    };
    let one = || while let Some(line) = positions.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let f: Vec<&str> = line.split('\t').collect();
        let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        let Some(p) = l.turn(&s, x, ms as f64 / 1e3, 1) else { continue };
        let mut search = Search::new(l.e, &net, PvConfig { lead_at: 256, ..Default::default() });
        search.iterate(&s, 1600);
        let theirs: Vec<(RawTurn, u32)> = search.root()[1 - x].iter().map(|v| (v.0, v.1)).collect();
        // the best way with each move, the four next best, then the turn of the network's search and the one of the game
        let mut ways: Vec<(RawTurn, Option<usize>, &str)> = Vec::new();
        let mut more = 4;
        for (i, w) in p.found.list.iter().enumerate() {
            let had = p.found.list[..i].iter().any(|v| v.go == w.go);
            if had && more == 0 {
                continue;
            }
            more -= had as usize;
            ways.push((played(&l.o, l.e, &s, x, w, &p.found.replies), Some(i), "way"));
        }
        let mut hits: Vec<Option<f32>> = vec![None; ways.len()];
        if args.iter().any(|a| a == "--aims") {
            let frost = weapons(l.e)[2];
            let Some(w) = p.found.list.iter().find(|w| w.attack == Some(frost)) else { continue };
            (ways, hits) = (vec![(turn_of(w.go), None, "without")], vec![None]);
            for (at, risk) in l.o.throws_at(l.e, &s, x, frost, &p.found.replies, &[s.fighters[x].pos]).swap_remove(0) {
                ways.push((RawTurn { attack: AttackIn::Named { attack: frost as u8, target: TargetIn::Tile(at) }, ..turn_of(w.go) }, None, if w.aim == Some(at) { "ours" } else { "aim" }));
                hits.push(Some(risk));
            }
        }
        ways.push((search.best(x), None, "today"));
        ways.extend(turns.next().map(|t| (t[x], None, "really")));
        let seed = tick as u64 * 7919 + x as u64 + r.seed as u64 * 104_729;
        let usual = l.o.usual(l.e, &s, x);
        // (a turn that is there twice is played once)
        let mut had: Vec<(RawTurn, [f64; 4], [f64; 4], f64)> = Vec::new();
        let ways: Vec<serde_json::Value> = ways.iter().enumerate().map(|(n, (t, i, kind))| {
            let before = had.iter().find(|h| h.0 == *t);
            let (mut hp, mut seen, mut square) = before.map_or(([0.0; 4], [0.0; 4], 0.0), |h| (h.1, h.2, h.3));
            for k in 0..if before.is_some() { 0 } else { tries } {
                let mut rng = Rng::new(seed.wrapping_mul(1_000_003).wrapping_add(k as u64));
                let other = pick(&theirs, 1.0, &mut rng);
                let (h, v) = go_on(&s, x, if x == 0 { [*t, other] } else { [other, *t] }, &mut rng);
                (0..4).for_each(|m| { hp[m] += h[m] / tries as f64; seen[m] += v[m] / tries as f64 });
                square += h[3] * h[3] / tries as f64;
            }
            had.push((*t, hp, seen, square));
            let round = |v: f64| (v * 1e3).round() / 1e3;
            let mut v = json!({ "kind": kind, "go": go_name(go_of(t)), "attack": attack_of(t).map(|a| &l.e.rules.attacks[a].name), "hp": hp.map(round), "seen": seen.map(round),
                "spread": round((square - hp[3] * hp[3]).max(0.0).sqrt()), "usual": round(usual[go_of(t)] as f64) });
            if let AttackIn::Named { target: TargetIn::Tile(at), .. } = t.attack {
                (v["target"], v["hits"]) = (json!(at), json!(hits.get(n).copied().flatten()));
            }
            if let Some(w) = i.map(|i| &p.found.list[i]) {
                (v["total"], v["ours"], v["theirs"], v["gives"], v["start"]) = (json!(w.total()), json!(w.ours), json!(w.theirs), json!(w.gives.map(|g| g.0)), json!(w.start.is_some()));
            }
            v
        }).collect();
        let side = |i: usize| { let f = &s.fighters[i]; json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "power": if f.power_until >= s.tick { f.power_until - s.tick + 1 } else { 0 } }) };
        let v = json!({ "group": f[0], "game": f[1], "tick": tick, "seat": x, "us": side(x), "them": side(1 - x), "ways": ways });
        let mut out = out.lock().unwrap();
        writeln!(out, "{v}").unwrap();
        out.flush().unwrap();
    };
    std::thread::scope(|sc| (0..number("--at-once", 4)).for_each(|_| { sc.spawn(one); }));
}

//! strikes DIR LIST OUT [--every]: what the other's gun and push can do in the very turn of LIST (name TAB replay TAB tick TAB seat), beside what it did.
//! --every: LIST has replays, every turn in sight of both seats is taken.
use serde_json::json;
use std::io::Write;
use std::sync::Mutex;
use victris_engine::replay::parse_replay;
use victris_engine::state::State;
use victris_engine::tactics::{attack_of, by_habit};
use victris_engine::{Engine, RawTurn};
use victris_exact::{go_of, layers::Layers};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let every = a.iter().any(|x| x == "--every");
    let l = Layers::open(&Engine::shipped("columns-21"), &a[0], "columns", 3).unwrap();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let one = |game: &str, names: &[String], s: &State, x: usize, did: &[RawTurn; 2]| {
        if s.fighters.iter().any(|f| !f.alive) {
            return;
        }
        let t = [1 - x, x].map(|i| by_habit(&l.o, l.e, s, i, &l.now));
        let pack = l.o.c.pack;
        // (a setup that is on for them: what it is worth, and its turns)
        let on = pack.on(s, 1 - x).map(|on| json!([pack.win(on).net, pack.turns(on).iter().map(|t| json!([t.0, go_of(&t.1), attack_of(&t.1)])).collect::<Vec<_>>()]));
        let k = l.o.strikes_now(l.e, s, x, &t[1]).map(|k| k.map(|k| json!({ "used": k.0, "with": k.1, "brings": k.2, "hits": k.3 })));
        if every && on.is_none() && k.iter().all(Option::is_none) {
            return;
        }
        let act = |t: &RawTurn| json!([go_of(t), attack_of(t)]);
        let f = [x, 1 - x].map(|i| { let f = &s.fighters[i]; json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "wait": f.cd_attack, "power": (f.power_until - s.tick + 1).max(0) }) });
        let v = json!({ "game": game, "tick": s.tick, "seat": x, "them": names[1 - x], "gun": k[0], "push": k[1], "did": act(&did[1 - x]), "we": act(&did[x]), "on": on, "odds": t[0], "habit": t[1], "us": f[0], "it": f[1] });
        writeln!(out.lock().unwrap(), "{v}").unwrap();
    };
    let run = || while let Some(line) = lines.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let f: Vec<&str> = line.split('\t').collect();
        let file = if every { f[0] } else { f[1] };
        let text = std::fs::read_to_string(file).unwrap();
        let names: Vec<String> = serde_json::from_str::<serde_json::Value>(text.lines().next().unwrap()).unwrap()["bots"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap_or("").into()).collect();
        let Ok(r) = parse_replay(&text) else { continue };
        let mut s = r.engine.new_match(r.seed);
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            if every && l.e.map.has_line_of_sight(s.fighters[0].pos, s.fighters[1].pos) {
                (0..2).for_each(|x| one(file, &names, &s, x, &t.turns));
            } else if !every && s.tick == f[2].parse::<i32>().unwrap() {
                one(file, &names, &s, f[3].parse().unwrap(), &t.turns);
                break;
            }
            l.e.step(&mut s, &t.turns);
        }
    };
    std::thread::scope(|sc| (0..4).for_each(|_| { sc.spawn(run); }));
}

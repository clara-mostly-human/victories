//! newturns FILES...: the turns that only `pvnet::REACH` and `pvnet::WHOLE` put on the search's list, by kind: how many ticks a side a game they are on offer, how many are played a side a game (replays, .jsonl: the turns really sent;
//! lesson games, .own: the search's shares added up, and how often it is the first choice).
use std::collections::BTreeMap;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::{class_of, turns_full, CLASSES, REACH, WHOLE};
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, State};
const KIND: [&str; 5] = ["frost-with-a-step-or-dash-into-range", "shot-with-a-dash-into-view", "frost-with-a-dash-into-view", "step-onto-its-tile-with-repulsor", "step-onto-its-tile-plain"];
/// the classes the new bits add at this position, each with its kind
fn added(e: &Engine, s: &State, x: usize, list: &mut Vec<victris_engine::RawTurn>) -> [Option<usize>; CLASSES] {
    let corner = if e.map.name == "arena-21" { 0 } else { 3 };
    let mut old = [false; CLASSES];
    turns_full(e, s, x, &[], corner, list);
    for t in list.iter() { old[class_of(t)] = true; }
    let mut out = [None; CLASSES];
    turns_full(e, s, x, &[], corner + REACH + WHOLE, list);
    let sees = can_see(&e.rules, &e.map, s.fighters[x].pos, s.fighters[1 - x].pos);
    for t in list.iter() {
        let c = class_of(t);
        if old[c] { continue; }
        let a = match t.attack { AttackIn::Named { attack, .. } => attack as i32, _ => -1 };
        out[c] = Some(match a { 0 if t.dash != DirIn::None && !sees => 2, 0 => 0, 1 => 1, 2 => 3, _ => 4 });
    }
    out
}
fn main() {
    let mut n: BTreeMap<String, (u32, [[f64; 3]; 5])> = BTreeMap::new();
    let mut list = Vec::new();
    for f in std::env::args().skip(1) {
        if f.ends_with(".jsonl") {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            let Ok(r) = parse_replay(&text) else { continue };
            let e = &r.engine;
            for x in 0..2 {
                let who = if r.bots[x].to_lowercase().contains("songbird") { "songbird" } else if ["spy", "shock", "field", "foot", "quarter"].iter().any(|k| r.bots[x].to_lowercase().starts_with(k)) { "ours" } else { "others" };
                let c = n.entry(format!("{} real {who}", e.map.name)).or_default();
                c.0 += 1;
                let mut s = e.new_match(r.seed);
                for t in &r.ticks {
                    if s.result.is_some() { break; }
                    let new = added(e, &s, x, &mut list);
                    for k in 0..5 { c.1[k][0] += new.contains(&Some(k)) as u32 as f64; }
                    if let Some(k) = new[class_of(&t.turns[x])] { c.1[k][1] += 1.0; c.1[k][2] += 1.0; }
                    e.step(&mut s, &t.turns);
                }
            }
        } else {
            for g in Game::read_all(&std::fs::read(&f).unwrap()) {
                let e = Engine::shipped(&g.map);
                let c = n.entry(format!("{} lessons", g.map)).or_default();
                c.0 += 2;
                for r in &g.recs {
                    let new = added(&e, &r.s, r.me as usize, &mut list);
                    let all = r.pol.iter().map(|p| *p as f64).sum::<f64>().max(1.0);
                    let top = (0..CLASSES).max_by_key(|c| r.pol[*c]).unwrap();
                    for k in 0..5 { c.1[k][0] += new.contains(&Some(k)) as u32 as f64; }
                    for i in 0..CLASSES { if let Some(k) = new[i] { c.1[k][1] += r.pol[i] as f64 / all; } }
                    if let Some(k) = new[top] { c.1[k][2] += 1.0; }
                }
            }
        }
    }
    for (m, (games, c)) in n {
        println!("{m}, {games} sides:");
        for k in 0..5 { println!("    {:38} on offer {:.2} ticks a game, played {:.3} (first choice {:.3})", KIND[k], c[k][0] / games as f64, c[k][1] / games as f64, c[k][2] / games as f64); }
    }
}

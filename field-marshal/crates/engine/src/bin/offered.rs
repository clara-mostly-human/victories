//! offered FILES.jsonl...: is every attack that goes with a turn judged as the game judges it? Real games. For each attack that a player really sent and the engine took, by map, attack, standing / step / dash and whether the other was in
//! sight before the turn: how many, how many of them have the same step and attack on the search's list (`turns_full`), without and with `pvnet::REACH`; and of all attack turns on the search's lists in those positions how many the engine
//! would not take (duds).
use std::collections::BTreeMap;
use victris_engine::observe::can_see;
use victris_engine::pvnet::{turns_full, REACH};
use victris_engine::replay::parse_replay;
use victris_engine::state::FState;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::RawTurn;
fn main() {
    let mut n: BTreeMap<(String, String, &str, bool), [u32; 7]> = BTreeMap::new();
    let mut list = Vec::new();
    for f in std::env::args().skip(1) {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let corner = if e.map.name == "arena-21" { 0 } else { 3 };
        let mut s = e.new_match(r.seed);
        let go = |t: &RawTurn| if t.dash != DirIn::None { "dash" } else if t.mv != DirIn::None { "step" } else { "stay" };
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let mut after = s;
            e.step(&mut after, &t.turns);
            for x in 0..2 {
                let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
                if f.state != FState::Idle { continue; }
                let sees = can_see(&e.rules, &e.map, f.pos, o.pos);
                let real = t.turns[x];
                let kind = |t: &RawTurn| match t.attack { AttackIn::Named { attack, .. } => Some(attack as usize), _ => None };
                for (j, c) in [corner, corner + REACH].into_iter().enumerate() {
                    turns_full(e, &s, x, &[], c, &mut list);
                    if let Some(k) = kind(&real).filter(|k| f.cd_attack[*k] == 0 && after.fighters[x].cd_attack[*k] > 0) {
                        let c = n.entry((e.map.name.clone(), e.rules.attacks[k].name.clone(), go(&real), sees)).or_default();
                        if j == 0 { c[0] += 1; }
                        c[1 + j] += list.iter().any(|l| l.mv == real.mv && l.dash == real.dash && kind(l) == Some(k)) as u32;
                    }
                    // (every fifth tick, the lists' own attack turns)
                    if s.tick % 5 == 0 {
                        for l in &list {
                            let Some(k) = kind(l) else { continue };
                            let (mut v, mut p) = (s, t.turns);
                            p[x] = *l;
                            e.step(&mut v, &p);
                            let c = n.entry((e.map.name.clone(), e.rules.attacks[k].name.clone(), go(l), sees)).or_default();
                            c[3 + 2 * j] += 1;
                            c[4 + 2 * j] += (v.fighters[x].cd_attack[k] == 0) as u32;
                        }
                    }
                }
            }
            s = after;
        }
    }
    println!("map attack turn in-sight-before | really sent, same on the list without, with | list without: turns, duds | with: turns, duds");
    for (k, c) in n { println!("{} {} {} {} | {} {} {} | {} {} | {} {}", k.0, k.1, k.2, if k.3 { "seen" } else { "hidden" }, c[0], c[1], c[2], c[3], c[4], c[5], c[6]); }
}

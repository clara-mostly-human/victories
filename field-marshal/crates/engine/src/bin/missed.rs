//! missed FILES.jsonl...: the attacks that players really sent, that the engine took, and that the search's list (`turns_full` with every switch on, the other's true tile known) does not have: by map, attack, standing / step / dash and
//! whether the other was in sight before the turn. How many a game, how many of them hit (within 6 ticks), and the same for the ones on the list.
use std::collections::BTreeMap;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::pvnet::{turns_full, REACH, WHOLE};
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn};
fn main() {
    let mut n: BTreeMap<(String, String, &str, &str, bool), [u32; 3]> = BTreeMap::new();
    let mut games: BTreeMap<String, u32> = BTreeMap::new();
    let mut list = Vec::new();
    for f in std::env::args().skip(1) {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        *games.entry(e.map.name.clone()).or_default() += 1;
        let corner = REACH + WHOLE + if e.map.name == "arena-21" { 0 } else { 3 };
        let mut s = e.new_match(r.seed);
        let mut open: Vec<(i32, usize, usize, (String, String, &str, &str, bool))> = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let before = s;
            let mut ev = Vec::new();
            e.step_events(&mut s, &t.turns, &mut ev);
            for x in 0..2 {
                let (f, o) = (&before.fighters[x], &before.fighters[1 - x]);
                let real = t.turns[x];
                let AttackIn::Named { attack, .. } = real.attack else { continue };
                let k = attack as usize;
                if f.cd_attack[k] != 0 || s.fighters[x].cd_attack[k] == 0 { continue; }
                turns_full(e, &before, x, &[], corner, &mut list);
                let on = list.iter().any(|l| l.mv == real.mv && l.dash == real.dash && matches!(l.attack, AttackIn::Named { attack, .. } if attack as usize == k));
                let go = if real.dash != DirIn::None { "dash" } else if real.mv != DirIn::None { "step" } else { "stay" };
                let end = s.fighters[x].pos;
                let see = if can_see(&e.rules, &e.map, f.pos, o.pos) { "seen" } else if can_see(&e.rules, &e.map, end, o.pos) { "comes-into-view" } else { "hidden" };
                let _ = chebyshev(end, o.pos);
                let key = (e.map.name.clone(), e.rules.attacks[k].name.clone(), go, see, on);
                n.entry(key.clone()).or_default()[0] += 1;
                open.push((before.tick, x, k, key));
            }
            for v in &ev {
                if let Event::Hit { attacker, attack, damage, .. } = v {
                    if let Some(i) = open.iter().position(|o| o.1 + 1 == *attacker as usize && o.2 == *attack as usize && before.tick - o.0 <= 7) {
                        let c = n.get_mut(&open[i].3).unwrap();
                        c[1] += 1;
                        c[2] += *damage as u32;
                        open.remove(i);
                    }
                }
            }
            open.retain(|o| before.tick - o.0 < 7);
        }
    }
    println!("{games:?}\nmap attack turn sight on-the-list | sent, hits, damage");
    for (k, c) in n { println!("{} {} {} {} {} | {} {} {}", k.0, k.1, k.2, k.3, if k.4 { "on" } else { "MISSING" }, c[0], c[1], c[2]); }
}

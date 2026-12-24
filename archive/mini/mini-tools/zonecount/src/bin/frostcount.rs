// For each replay (.jsonl): each fighter's frost throws, in sight and at an opponent out of sight when it decided, how many hit the opponent and for how much.
use serde_json::json;
use victris_engine::{events::Event, geom::chebyshev, replay::parse_replay};
fn main() {
    for f in std::env::args().skip(1) {
        let r = match parse_replay(&std::fs::read_to_string(&f).unwrap()) { Ok(r) => r, Err(e) => { println!("{}", json!({"file": f, "error": e})); continue } };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut last: Vec<(u64, usize, i64)> = vec![];
        let mut thrown: Vec<(u64, usize, bool, i64, i64)> = vec![]; // area, owner, blind, tick, damage to the other
        let (mut wrong, mut hidden) = (0, 0);
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            let blind = chebyshev(a, b) > e.rules.sight_radius || !e.map.has_line_of_sight(a, b);
            hidden += blind as i32;
            let mut ev = vec![];
            e.step_events(&mut s, &t.turns, &mut ev);
            if let Some(h) = &t.hash { if e.state_hash(&s) != *h { wrong += 1; } }
            for x in &ev { if let Event::AreaSpawn { area, owner, .. } = x { thrown.push((*area as u64, (*owner - 1) as usize, blind, t.tick as i64, 0)); } }
            // a blast's hits follow it
            let mut now: Option<u64> = None;
            for x in &ev { match x {
                Event::AreaExplode { area, .. } => now = Some(*area as u64),
                Event::Hit { attacker, target, attack, damage, .. } if attacker != target => {
                    if matches!(e.rules.attacks[*attack as usize].kind, victris_engine::rules::AttackKind::Area { .. }) { if let Some(w) = now.and_then(|n| thrown.iter_mut().find(|w| w.0 == n && w.1 == (*attacker - 1) as usize)) { w.4 += *damage as i64; if s.result.is_some() { last.push((w.0, w.1, *damage as i64)); } } }
                }
                _ => {}
            } }
        }
        let side = |i: usize| { let c = |blind: bool| { let v: Vec<_> = thrown.iter().filter(|w| w.1 == i && w.2 == blind).collect(); json!({"thrown": v.len(), "hit": v.iter().filter(|w| w.4 > 0).count(), "damage": v.iter().map(|w| w.4).sum::<i64>(), "last": last.iter().filter(|l| v.iter().any(|w| w.0 == l.0)).map(|l| l.2).sum::<i64>(), "at": v.iter().map(|w| w.3).collect::<Vec<_>>()}) }; json!({"seen": c(false), "blind": c(true)}) };
        println!("{}", json!({"file": f, "bots": r.bots, "winner": s.result.as_ref().and_then(|x| x.winner), "ticks": s.tick, "hidden": hidden, "wrong": wrong, "s": [side(0), side(1)]}));
    }
}

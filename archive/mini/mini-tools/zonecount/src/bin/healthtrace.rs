// For each replay (.jsonl): every tick, what each fighter had before it moved (hp, dash, steps to each health pad), which health pads were there, and who took which when.
use serde_json::json;
use victris_engine::{events::Event, goalmodel::dist_map, map::PadKind, observe::can_see, replay::parse_replay};
fn main() {
    for f in std::env::args().skip(1) {
        let r = match parse_replay(&std::fs::read_to_string(&f).unwrap()) { Ok(r) => r, Err(e) => { println!("{}", json!({"file": f, "error": e})); continue } };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let pads: Vec<usize> = e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == PadKind::Health).map(|(i, _)| i).collect();
        let far: Vec<Vec<u16>> = pads.iter().map(|&i| dist_map(e, e.map.pads[i].pos)).collect();
        let w = e.map.w as usize;
        let mut rows = vec![]; let mut took = vec![]; let mut hits = vec![]; let mut fired = vec![]; let mut dashes = vec![]; let mut wrong = 0;
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let g = &s.fighters;
            let d = |i: usize| -> Vec<u16> { far.iter().map(|m| m[g[i].pos[1] as usize * w + g[i].pos[0] as usize]).collect() };
            rows.push(json!([g[0].hp, g[1].hp, g[0].cd_dash, g[1].cd_dash, d(0), d(1), can_see(&e.rules, &e.map, g[0].pos, g[1].pos), pads.iter().map(|&i| if s.pads[i].available { -1 } else { s.pads[i].respawn_tick }).collect::<Vec<_>>()]));
            let mut ev = vec![];
            e.step_events(&mut s, &t.turns, &mut ev);
            if let Some(h) = &t.hash { if e.state_hash(&s) != *h { wrong += 1; } }
            for x in &ev { match x { Event::Hit { attacker, damage, .. } => hits.push(json!([rows.len() - 1, *attacker - 1, damage])), Event::ProjectileSpawn { owner, .. } => fired.push(json!([rows.len() - 1, *owner - 1])), Event::Dash { fighter, .. } => dashes.push(json!([rows.len() - 1, *fighter - 1])), _ => {} } }
            for x in &ev { if let Event::Pickup { fighter, pad, kind, .. } = x { if *kind == PadKind::Health { took.push(json!([rows.len() - 1, *fighter - 1, pads.iter().position(|&i| i == *pad as usize - 1)])); } } }
        }
        let end = [s.fighters[0].hp, s.fighters[1].hp];
        println!("{}", json!({"file": f, "map": e.map.name, "bots": r.bots, "winner": s.result.as_ref().and_then(|x| x.winner), "wrong": wrong, "end": end, "pads": pads.iter().map(|&i| e.map.pads[i].pos).collect::<Vec<_>>(), "rows": rows, "took": took, "hits": hits, "fired": fired, "dashes": dashes}));
    }
}

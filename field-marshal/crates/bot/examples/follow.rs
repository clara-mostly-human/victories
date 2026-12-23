// throwaway: follow PLAYBOOK NETDIR LINES LIST(replays) FROM TO : every position of real games, both seats, searched with the scouts' playbook; a line for each where a turn is on offer that only REACH and WHOLE list
use marshal::policy::{decide, pv_forget, sent_was, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::Value;
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::turn::AttackIn;
use victris_engine::RawTurn;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut v: Value = serde_json::from_str::<Value>(&std::fs::read_to_string(&a[0]).unwrap()).unwrap()["default"].clone();
    let o = v.as_object_mut().unwrap();
    o.retain(|k, _| !k.contains("gpu") && !k.contains("flow") && !k.contains("flight"));
    o.insert("tree_pv_dir".into(), a[1].clone().into());
    o.insert("tree_ms".into(), 1_000_000.into());
    o.insert("tree_iters".into(), a[2].parse::<u32>().unwrap().into());
    for m in o["maps"].as_object_mut().unwrap().values_mut() { m["tree_pv_dir"] = a[1].clone().into(); }
    let (from, to) = (a[4].parse::<i32>().unwrap(), a[5].parse::<i32>().unwrap());
    let (mut off, mut lines, mut all, mut first) = (0, 0u64, 0u64, [0u32; 4]);
    let mut sides = 0;
    for f in std::fs::read_to_string(&a[3]).unwrap().lines() {
        let r = parse_replay(&std::fs::read_to_string(f).unwrap()).unwrap();
        let e = r.engine.clone();
        let mut all_keys = v.as_object().unwrap().clone();
        let maps = all_keys.remove("maps").unwrap();
        if let Some(m) = maps.get(&e.map.name) { all_keys.extend(m.as_object().unwrap().clone()); }
        let pb = Playbook::from_json("scout", &Value::Object(all_keys));
        let corner = if e.map.name == "arena-21" { 0 } else { 3 };
        pv_forget();
        let mut s = e.new_match(r.seed);
        let mut t: Vec<Tracker> = (0..2).map(|x| Tracker::for_engine(e.clone(), x, r.seed)).collect();
        for t in &mut t { (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true); }
        let (mut prev, mut ev, mut l1, mut l2) = ([None; 2], Vec::new(), Vec::new(), Vec::new());
        sides += 2;
        for turn in &r.ticks {
            if s.result.is_some() || s.tick > to { break; }
            for x in 0..2 {
                let view = View::from_state(&e, &s, x);
                let told: Vec<Value> = visible_events(&e, &s, x, &ev).iter().map(|v| v.to_json(&e)).collect();
                t[x].observe(&view, &told, prev[x]);
                if s.tick < from { continue; }
                LAST_ROOT.with(|l| *l.borrow_mut() = None);
                decide(&mut t[x], &view, &pb);
                let of = |t: &RawTurn| (t.mv, t.dash, match t.attack { AttackIn::Named { attack, .. } => attack as i32, _ => -1 }, format!("{:?}", t.attack));
                if let Some(r) = LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| (r.acts[x].clone(), r.root))) {
                    turns_full(&e, &r.1, x, &[], corner, &mut l1);
                    turns_full(&e, &r.1, x, &[], corner + 12, &mut l2);
                    let new: Vec<_> = l2.iter().filter(|t| !l1.contains(t)).collect();
                    let n: u64 = r.0.iter().map(|a| a.1 as u64).sum();
                    all += n;
                    let mut on: Vec<_> = r.0.iter().filter(|a| new.contains(&&a.0)).collect();
                    on.sort_by_key(|a| std::cmp::Reverse(a.1));
                    let m: u64 = on.iter().map(|a| a.1 as u64).sum();
                    off += on.len(); lines += m; if on.first().map_or(0, |a| a.1) >= r.0.iter().map(|a| a.1).max().unwrap_or(1) {
                        let t = &on[0].0;
                        let k = match t.attack { AttackIn::Named { attack, .. } if attack as i32 == 2 => 2, AttackIn::Named { attack, .. } if attack as i32 == 1 => 1, AttackIn::Named { .. } => 0, _ => 3 };
                        first[k] += 1;
                        println!("FIRST kind {k} t{} x{x} {}", s.tick, f);
                    }
                    if !new.is_empty() && std::env::var("SAY").is_ok() { println!("t{} x{x} me {:?} other {:?} sees {} list {} new {} on list {} lines {m} of {n} | {:?}", s.tick, r.1.fighters[x].pos, r.1.fighters[1 - x].pos, can_see(&e.rules, &e.map, r.1.fighters[x].pos, r.1.fighters[1 - x].pos) as u8, r.0.len(), new.len(), on.len(), on.iter().take(2).map(|a| (of(&a.0), a.1, (a.2 * 1000.0) as i32)).collect::<Vec<_>>()); }
                }
            }
            for x in 0..2 { sent_was(r.seed, x, turn.turns[x]); prev[x] = Some(turn.turns[x]); }
            ev.clear();
            e.step_events(&mut s, &turn.turns, &mut ev);
        }
    }
    println!("TOTAL new turns at the root {off}, lines on them {lines} of {all}, first choice by kind (frost, dash and shot, repulsor onto its tile, plain onto its tile) {first:?} in {sides} sides of games");
}

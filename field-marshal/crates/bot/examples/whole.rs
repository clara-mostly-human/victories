// throwaway: whole PLAYBOOK.json NETDIR MAP GAMES LINES [off]: the scout's playbook on the processor against itself; how often the turns that only REACH and WHOLE list are sent, and a sum over all turns
use marshal::policy::{decide, pv_forget, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::Value;
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::turns_full;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, RawTurn};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut v: Value = serde_json::from_str::<Value>(&std::fs::read_to_string(&a[0]).unwrap()).unwrap()["default"].clone();
    let o = v.as_object_mut().unwrap();
    o.retain(|k, _| !k.contains("gpu") && !k.contains("flow") && !k.contains("flight"));
    o.insert("tree_pv_dir".into(), a[1].clone().into());
    o.insert("tree_ms".into(), 1_000_000.into());
    o.insert("tree_iters".into(), a[4].parse::<u32>().unwrap().into());
    for m in o["maps"].as_object_mut().unwrap().values_mut() {
        m["tree_pv_dir"] = a[1].clone().into();
        if a.len() > 5 { let m = m.as_object_mut().unwrap(); m.retain(|k, _| k != "tree_pv_frost_reach" && k != "tree_pv_whole_list" && k != "tree_pv_unseen_odds"); }
    }
    let mut all = v.as_object().unwrap().clone();
    let maps = all.remove("maps").unwrap();
    if let Some(m) = maps.get(&a[2]) { all.extend(m.as_object().unwrap().clone()); }
    let pb = Playbook::from_json("scout", &Value::Object(all));
    eprintln!("whole {} reach {} open {} lanes {} fog {}", pb.tree_pv_whole_list, pb.tree_pv_frost_reach, pb.tree_pv_open, pb.tree_pv_unseen_lanes, pb.tree_pv_fog_ticks);
    let seed: i64 = std::env::var("SEED").map_or(9_100, |v| v.parse().unwrap());
    let e = Engine::shipped(&a[2]);
    let corner = if a[2] == "arena-21" { 0 } else { 3 };
    let (mut offered, mut searched, mut all) = (0, 0u64, 0u64);
    let (mut n, mut sum, mut ticks, mut worst, mut spent, mut decided, mut list) = ([0u32; 5], 0xcbf2_9ce4_8422_2325u64, 0, 0f64, 0f64, 0, Vec::new());
    for g in 0..a[3].parse::<i64>().unwrap() {
        pv_forget();
        let mut s = e.new_match(seed + g);
        let mut t: Vec<Tracker> = (0..2).map(|x| Tracker::for_engine(e.clone(), x, seed + g)).collect();
        for t in &mut t { (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true); }
        let (mut prev, mut ev) = ([None; 2], Vec::new());
        while s.result.is_none() {
            let mut pair = [RawTurn::IDLE; 2];
            for x in 0..2 {
                let view = View::from_state(&e, &s, x);
                let told: Vec<Value> = visible_events(&e, &s, x, &ev).iter().map(|v| v.to_json(&e)).collect();
                t[x].observe(&view, &told, prev[x]);
                LAST_ROOT.with(|l| *l.borrow_mut() = None);
                let t0 = std::time::Instant::now();
                pair[x] = decide(&mut t[x], &view, &pb).turn;
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                (worst, spent, decided) = (ms.max(worst), spent + ms, decided + 1);
                prev[x] = Some(pair[x]);
                turns_full(&e, &s, x, &[], corner, &mut list);
                let of = |t: &RawTurn| (t.mv, t.dash, match t.attack { AttackIn::Named { attack, .. } => attack as i32, _ => -1 });
                let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
                if f.state == victris_engine::state::FState::Idle && !list.iter().any(|l| of(l) == of(&pair[x])) {
                    let k = match of(&pair[x]).2 { 0 if can_see(&e.rules, &e.map, f.pos, o.pos) => 0, 1 if pair[x].dash != DirIn::None => 1, 0 if pair[x].dash != DirIn::None => 2, 2 => 3, -1 => 4, _ => continue };
                    n[k] += 1;
                }
                if let Some(r) = LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| (r.acts[x].clone(), r.root))) {
                    turns_full(&e, &r.1, x, &[], corner, &mut list);
                    let mut more: Vec<_> = r.0.iter().filter(|a| !list.iter().any(|l| of(l) == of(&a.0))).collect();
                    more.sort_by_key(|a| std::cmp::Reverse(a.1));
                    if std::env::var("SAY").is_ok() && more.len() > 0 { eprintln!("t{} x{x} {:?}{:?} sees {} list {} | {} | {:?}", s.tick, r.1.fighters[x].pos, r.1.fighters[1 - x].pos, can_see(&e.rules, &e.map, r.1.fighters[x].pos, r.1.fighters[1 - x].pos) as u8, r.0.len(), more.len(), more.iter().take(3).map(|a| (of(&a.0), a.1, (a.2 * 1000.0) as i32)).collect::<Vec<_>>()); }
                    offered += more.len(); searched += more.iter().map(|a| a.1 as u64).sum::<u64>(); all += r.0.iter().map(|a| a.1 as u64).sum::<u64>();
                }
                for b in format!("{:?}", pair[x]).bytes() { sum = (sum ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3); }
            }
            ev.clear();
            e.step_events(&mut s, &pair, &mut ev);
            ticks += 1;
        }
    }
    println!("new turns on the lists {offered}, lines on them {searched} of {all}");
    println!("{} {} games, {ticks} ticks, sum {sum:016x}, {:.1} ms a turn, the slowest {worst:.0}; sent: frost into range {}, dash into view with a shot {}, with a frost {}, onto its tile with the repulsor {}, plain {}", a[2], a[3], spent / decided as f64, n[0], n[1], n[2], n[3], n[4]);
}

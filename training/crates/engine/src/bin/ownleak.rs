//! ownleak MAP FILES.own...: does anything hidden reach the lessons of the isolation self-play? Works on the lesson files alone, no replay.
//!
//! The truth about a fighter is in its OWN record of the same tick, so what the other side believed of it can be compared. A belief
//! about something hidden that is always right was copied from the truth. Exit code 1 and a line "LEAK?" for each limit passed.
//! `CONTROL=tile`, `pads`, `shots` or `cooldown` copies the truth into every belief first: the check must then find it.
//! Put it in crates/engine/src/bin/ and build it with the rest.
use std::collections::HashMap;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, Rec};
use victris_engine::pvnet::CLASSES;
use victris_engine::state::*;
use victris_engine::Engine;

type Share = [usize; 2];
fn add(s: &mut Share, ok: bool) { s[1] += 1; s[0] += ok as usize; }
fn pc(q: Share) -> f64 { if q[1] == 0 { 0.0 } else { 100.0 * q[0] as f64 / q[1] as f64 } }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let mut g: Vec<Game> = a[1..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    if let Ok(c) = std::env::var("CONTROL") {
        for q in g.iter_mut() {
            let truth: HashMap<(i32, u8), State> = q.recs.iter().map(|r| ((r.tick, r.me), r.s)).collect();
            for r in q.recs.iter_mut() {
                let (y, Some(o)) = (1 - r.me as usize, truth.get(&(r.tick, 1 - r.me))) else { continue };
                match c.as_str() {
                    "tile" => r.s.fighters[y].pos = o.fighters[y].pos,
                    "cooldown" => r.s.fighters[y].cd_dash = o.fighters[y].cd_dash,
                    "pads" => for k in 0..e.map.pads.len() { if can_see(&e.rules, &e.map, o.fighters[y].pos, e.map.pads[k].pos) { r.s.pads[k] = o.pads[k]; } },
                    "shots" => { r.s.projectiles = o.projectiles; r.s.n_projectiles = o.n_projectiles; }
                    _ => panic!("CONTROL"),
                }
            }
        }
    }
    let recs: usize = g.iter().map(|q| q.recs.len()).sum();
    let kinds: Vec<usize> = (0..4).map(|k| g.iter().flat_map(|q| &q.recs).filter(|r| r.kind == k).count()).collect();
    // tile, hp, dash cooldown right; by: in sight, hidden 1 to 2 ticks, 3 to 5, 6 to 15, 16 and more, never seen yet
    let mut t = [[[0usize; 2]; 3]; 6];
    // the dash cooldown again, where the true one is running
    let mut running = [[0usize; 2]; 6];
    let (mut pads, mut sight, mut off, mut same, mut pair) = ([[0usize; 2]; 2], [0usize; 2], [0usize; 2], [0usize; 2], [0usize; 2]);
    // the opponent's shots out of sight that a side knows: known before, or fired in sight (or by a shooter in sight); and how many it does not know
    let (mut shot, mut known) = ([0usize; 2], [0usize; 2]);
    for q in &g {
        assert!(q.map == a[0], "a game on {}", q.map);
        let by: HashMap<(i32, u8), &Rec> = q.recs.iter().map(|r| ((r.tick, r.me), r)).collect();
        add(&mut pair, by.len() == q.recs.len());
        for r in &q.recs {
            let (x, y) = (r.me as usize, 1 - r.me as usize);
            for c in 0..CLASSES { if r.pol[c] > 0 { add(&mut off, r.offer[c]); } }
            let Some(o) = by.get(&(r.tick, 1 - r.me)) else { add(&mut pair, false); continue };
            let (me, tr, b) = (&r.s.fighters[x], &o.s.fighters[y], &r.s.fighters[y]);
            let see = |from: [i32; 2], p: [i32; 2]| can_see(&e.rules, &e.map, from, p);
            let sees = see(me.pos, tr.pos);
            let age = r.last_seen.map(|(k, _)| r.tick - k);
            add(&mut sight, sees == (age == Some(0)));
            add(&mut same, r.s.zone_radius == o.s.zone_radius);
            let w = if sees { 0 } else { match age { None => 5, Some(k) if k <= 2 => 1, Some(k) if k <= 5 => 2, Some(k) if k <= 15 => 3, _ => 4 } };
            for (i, ok) in [b.pos == tr.pos, b.hp == tr.hp, b.cd_dash == tr.cd_dash].into_iter().enumerate() { add(&mut t[w][i], ok); }
            // (a dash that is ready is a fair guess: only the timers that run can give a leak away)
            if tr.cd_dash > 0 { add(&mut running[w], b.cd_dash == tr.cd_dash); }
            for p in o.s.projectiles().iter().filter(|p| p.owner as usize == y && !see(me.pos, p.pos)) { add(&mut known, r.s.projectiles().iter().any(|k| k.owner == p.owner && k.pos == p.pos)); }
            if let (Some(b4), Some(was)) = (by.get(&(r.tick - 1, r.me)), by.get(&(r.tick - 1, 1 - r.me))) {
                let from = b4.s.fighters[x].pos;
                for p in r.s.projectiles().iter().filter(|p| p.owner as usize == y && !see(me.pos, p.pos)) {
                    // (off a wall a shot starts anew from there)
                    let knew = b4.s.projectiles().iter().any(|k| k.owner == p.owner && ((k.origin == p.origin && k.target == p.target) || (k.bounces_left == p.bounces_left + 1 && (k.pos[0] - p.origin[0]).abs().max((k.pos[1] - p.origin[1]).abs()) <= 2)));
                    add(&mut shot, knew || see(me.pos, p.origin) || see(from, p.origin) || see(from, was.s.fighters[y].pos) || sees);
                }
            }
            for (k, d) in e.map.pads.iter().enumerate() {
                if see(tr.pos, d.pos) { let left = |p: &Pad| if p.available { 0 } else { p.respawn_tick }; add(&mut pads[see(me.pos, d.pos) as usize], left(&r.s.pads[k]) == left(&o.s.pads[k])); }
            }
        }
    }
    println!("{} games on {}, {recs} records: {} decided in sight, {} out of sight, {} played from the store, {} without a turn", g.len(), a[0], kinds[1], kinds[2], kinds[3], kinds[0]);
    for (w, n) in ["in sight", "hidden 1 to 2 ticks", "hidden 3 to 5", "hidden 6 to 15", "hidden 16 and more", "never seen yet"].iter().enumerate() {
        println!("  {n:20} {:8} records; right: tile {:5.1}%, hp {:5.1}%, dash cooldown {:5.1}% (while it runs {:5.1}% of {})", t[w][0][1], pc(t[w][0]), pc(t[w][1]), pc(t[w][2]), pc(running[w]), running[w][1]);
    }
    println!("  pads only the opponent sees: right {:.1}% of {}; its shots out of sight: known {:.1}% of {}, each seen or known before {:.1}% of {}", pc(pads[0]), pads[0][1], pc(known), known[1], pc(shot), shot[1]);
    let mut bad = 0;
    let mut limit = |what: &str, wrong: bool| if wrong { bad += 1; println!("LEAK? {what}"); };
    // (13% until version 24, 22 to 27% on columns since: a shot in view names the tile it was fired from. Version 24 with everything hidden made
    // up anew before each decision, `ownplay --scramble`, gives the same lessons byte for byte: checked again at generation 150)
    limit("the hidden opponent's tile is right too often (over 40% of the time after 16 ticks or more)", pc(t[4][0]) > 40.0);
    // (over all ticks this number grows as the bots learn to keep their dash, 29% to 51% on pillars by generation 25; a timer of 12 ticks guessed blindly is right 9% of the time)
    limit("the hidden opponent's dash cooldown is right too often while it runs (over 25% of the time after 16 ticks or more)", pc(running[4]) > 25.0);
    // (since version 6 the tracker keeps the hp it last saw less every hit it is told of: only pads and the zone make it wrong)
    // (67 to 73% until version 23, 88 to 92% since: a pad seen empty tells who took it)
    limit("the hidden opponent's hp is right too often (over 98% of the time after 16 ticks or more)", pc(t[4][1]) > 98.0);
    limit("pads out of sight are always right", pads[0][1] > 1000 && pads[0][0] == pads[0][1]);
    limit("a side knows of shots that it never saw", shot[0] < shot[1]);
    limit("all of the opponent's hidden shots are known", known[1] > 1000 && known[0] == known[1]);
    limit("in sight, a tile or hp is wrong (not a leak: the tracker is off)", t[0][0][0] < t[0][0][1] || t[0][1][0] < t[0][1][1]);
    limit("a side's 'last seen' does not fit what it could see", sight[0] < sight[1]);
    limit("the two sides' records do not pair up, or their zones differ", pair[0] < pair[1] || same[0] < same[1]);
    limit("shares on turns that were not on offer", off[0] < off[1]);
    if bad == 0 { println!("no sign of a leak") }
    std::process::exit((bad > 0) as i32);
}

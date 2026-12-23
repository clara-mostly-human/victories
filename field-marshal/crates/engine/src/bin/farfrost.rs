//! farfrost FILES...: frosts thrown while stepping (or dashing) nearer, at a tile out of reach from the tile the turn began on; replays (.jsonl) by player, and our lesson files (.own): turns a side a game at which such a
//! frost at the other in sight was possible but on no list. Replays, a line a side: map name | frosts, of them thrown so by a step, by a dash | turns at which it was possible by a step (frost and step ready, the other in sight)
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};
fn d(p: [i32; 2], q: [i32; 2]) -> i32 { (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) }
fn could(e: &Engine, s: &State, x: usize) -> bool {
    let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
    if f.state != FState::Idle || f.cd_attack[0] > 0 || f.cd_move > 0 || !can_see(&e.rules, &e.map, f.pos, o.pos) || d(f.pos, o.pos) != 8 { return false; }
    (0..8u8).any(|k| { let (mut v, mut p) = (*s, [RawTurn::IDLE; 2]); p[x] = RawTurn::step(k); e.step(&mut v, &p); let at = v.fighters[x].pos; at != f.pos && d(at, o.pos) <= 7 && can_see(&e.rules, &e.map, at, o.pos) })
}
fn main() {
    assert!(Engine::shipped("columns-21").rules.attacks[0].name == "frostburst");
    for f in std::env::args().skip(1) {
        if f.ends_with(".own") {
            let e = Engine::shipped(f.split('/').find(|p| p.ends_with("-21")).unwrap());
            for g in Game::read_all(&std::fs::read(&f).unwrap()) {
                let n = [0, 1].map(|x| g.recs.iter().filter(|r| r.me as usize == x && could(&e, &r.s, x)).count());
                println!("{} own | 0 0 0 | {}\n{} own | 0 0 0 | {}", e.map.name, n[0], e.map.name, n[1]);
            }
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let Some(h) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        let Ok(r) = victris_engine::replay::parse_replay(&text) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut n = [[0; 4]; 2];
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let was = s;
            (0..2).for_each(|x| n[x][3] += could(e, &s, x) as i32);
            e.step(&mut s, &t.turns);
            for a in s.areas().iter().filter(|a| a.launched_tick == was.tick) {
                let x = a.owner as usize;
                n[x][0] += 1;
                if d(was.fighters[x].pos, a.pos) > 7 { n[x][if t.turns[x].dash != victris_engine::turn::DirIn::None { 2 } else { 1 }] += 1; }
            }
        }
        for x in 0..2 { println!("{} {} | {} {} {} | {}", e.map.name, h["bots"][x]["name"].as_str().unwrap_or("?").replace(' ', "_"), n[x][0], n[x][1], n[x][2], n[x][3]); }
    }
}

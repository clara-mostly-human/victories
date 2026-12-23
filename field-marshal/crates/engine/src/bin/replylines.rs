//! replylines MAP NET.json LINES FILES.own...: after our own gun shot at an opponent out of sight, how many of the search's lines does the other's answer get? From the
//! turns out of sight of self-play games, the position as that side believed it, LINES lines. A line a turn and shot in the tree (the shots with 1 line in 100 or more of the turn's):
//! slower 1 / quick 2, lines of the shot, then at the position where the other first sees it and would be hit standing but can get out: lines there (all such positions together, and the
//! most in one), and the part of the lines from there that end hit by the shot within 6 ticks.
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, UNSEEN};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{gets_out, PvConfig, Search};
use victris_engine::turn::{AttackIn, RawTurn};
use victris_engine::{Engine, FState, State};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let net: &'static PvNet = Box::leak(Box::new(PvNet::load(std::path::Path::new(&a[1])).unwrap()));
    let lines: u32 = a[2].parse().unwrap();
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let hits = |ev: &[Event], id: u32| ev.iter().enumerate().any(|(n, y)| matches!(y, Event::Hit { .. }) && matches!(ev.get(n + 1), Some(Event::ProjectileEnd { projectile, .. }) if *projectile == id));
    for f in &a[3..] {
        for g in Game::read_all(&std::fs::read(f).unwrap()) {
            for r in g.recs.iter().filter(|r| r.kind == UNSEEN && r.tick % 7 == 3) {
                let (x, o, s) = (r.me as usize, 1 - r.me as usize, &r.s);
                if s.fighters[x].state != FState::Idle || s.fighters[x].cd_attack[gun] != 0 || can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) { continue; }
                let far = |a: [i32; 2], b: [i32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
                if far(s.fighters[x].pos, s.fighters[o].pos) > 6 { continue; }
                let mut se = Search::new(e, net, PvConfig { lead_at: 256, lanes: [true; 2], corner: [3; 2], odds: [1; 2], ..PvConfig::default() });
                let mut left = lines;
                while left > 0 { let n = left.min(400); se.iterate(s, n); left -= n; }
                let root = se.root()[x].clone();
                let all: u32 = root.iter().map(|a| a.1).sum();
                let old: Vec<u32> = s.projectiles().iter().map(|p| p.id).collect();
                let at = se.positions(s);
                se.end();
                for (t, n, _) in root.iter().filter(|a| matches!(a.0.attack, AttackIn::Named { attack, .. } if attack as usize == gun) && a.1 * 100 >= all) {
                    // the shot as it leaves
                    let (mut v, mut ev, mut pair) = (*s, Vec::new(), [RawTurn::IDLE; 2]);
                    pair[x] = *t;
                    e.step_events(&mut v, &pair, &mut ev);
                    let Some(b) = v.projectiles().iter().find(|b| b.owner as usize == x && b.attack as usize == gun && !old.contains(&b.id)).copied() else { continue };
                    let same = |p: &victris_engine::state::Projectile| p.owner == b.owner && p.attack == b.attack && p.origin == b.origin && p.target == b.target && !old.contains(&p.id);
                    // does it hurt the other where it stands, how soon
                    let mut soon = 99;
                    for k in 1..10 { if hits(&ev, b.id) { soon = k; break; } if v.result.is_some() { break; } ev.clear(); e.step_events(&mut v, &[RawTurn::IDLE; 2], &mut ev); }
                    // the positions where the other sees it for the first time: at the first tick after the shot at which it does
                    let mut best: Vec<(u32, u32, State)> = Vec::new();
                    for (d, n, w) in &at {
                        if *d == 0 || *d > 6 || !w.projectiles().iter().any(|p| same(p) && can_see(&e.rules, &e.map, w.fighters[o].pos, p.pos)) { continue; }
                        let Some(p) = w.projectiles().iter().find(|p| same(p)) else { continue };
                        if gets_out(e, w, o, p.id, 7, &mut Vec::new()) && { let mut l = *w; let mut hit = false; for _ in 0..8 { let mut ev = Vec::new(); e.step_events(&mut l, &[RawTurn::IDLE; 2], &mut ev); if hits(&ev, p.id) { hit = true; break; } if l.result.is_some() { break; } } hit } { best.push((*d, *n, *w)); }
                    }
                    let Some(d) = best.iter().map(|b| b.0).min() else { continue };
                    let here: Vec<&(u32, u32, State)> = best.iter().filter(|b| b.0 == d).collect();
                    println!("{} {n} {} {} {} {all}", if soon <= 2 { 2 } else { 1 }, here.iter().map(|b| b.1).sum::<u32>(), here.iter().map(|b| b.1).max().unwrap(), here.len());
                }
            }
        }
    }
}

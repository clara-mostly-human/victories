// (a last number: the odds when who sees the shot has its shares on the turns that get it out, `PvConfig::dodge`)
//! seenshot NET LIST ROLLS LINES: gun shots of real games fired at an opponent in sight: does each hit, and how often would it if the target moved by the network's own
//! shares from the tick of the shot on, or, once the shot is in the air, by a search of LINES lines? The shooter's later turns as they were. LIST: "FILE" a line.
//! A line a shot: game, shooter's seat, shooter, target, tick, tiles apart, target can step now, can dash now, strong shot, did it hit, the odds by shares, the odds by the search
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng, Search};
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, RawTurn, State};

/// Shot `mine` in what one tick told: 1 it hit, -1 it is over.
fn told(ev: &[Event], mine: u32, s: &State) -> i32 {
    for (n, v) in ev.iter().enumerate() {
        if let Event::Hit { .. } = v { if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if *projectile == mine { return 1; } } }
    }
    if s.projectiles().iter().any(|p| p.id == mine) { 0 } else { -1 }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net: &'static PvNet = Box::leak(Box::new(PvNet::load(std::path::Path::new(&a[0])).unwrap()));
    let (rolls, lines): (usize, u32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let list: Vec<&str> = list.lines().map(|l| l.split(' ').next().unwrap()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
        let Some(f) = list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
        let Ok(r) = parse_replay(&std::fs::read_to_string(f).unwrap()) else { continue };
        let e: &Engine = &r.engine;
        let id = f.rsplit('/').next().unwrap().split('_').next().unwrap().trim_start_matches('g').to_string();
        let (mut s, mut ev, mut k) = (e.new_match(r.seed), Vec::new(), [Since::new(0), Since::new(1)]);
        let (mut all, mut clocks) = (Vec::new(), Vec::new());
        for t in &r.ticks {
            if s.result.is_some() { break; }
            for x in 0..2 { k[x].look(&e.rules, &e.map, s.tick, s.fighters[x].pos, Some(s.fighters[1 - x].pos)); }
            all.push(s); clocks.push(k);
            ev.clear();
            e.step_events(&mut s, &t.turns, &mut ev);
        }
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let mut out = String::new();
        for t in 0..all.len() {
            let s0 = all[t];
            if !can_see(&e.rules, &e.map, s0.fighters[0].pos, s0.fighters[1].pos) { continue; }
            for x in 0..2 {
                if !matches!(turns[t][x].attack, AttackIn::Named { attack: 1, .. }) { continue; }
                let y = 1 - x;
                // play on from the shot: `how` 0 as it was, 1 the target by its shares, 2 by a search that sees the shot
                let fly = |how: usize, rng: &mut Rng| -> Option<bool> {
                    let (mut w, mut ev, mut mine, mut kw) = (s0, Vec::new(), None, clocks[t]);
                    for d in 0..12 {
                        if w.result.is_some() { return Some(false); }
                        let mut pair = turns.get(t + d).copied().unwrap_or([RawTurn::IDLE; 2]);
                        if how > 0 {
                            if d > 0 { for z in 0..2 { kw[z].look(&e.rules, &e.map, w.tick, w.fighters[z].pos, Some(w.fighters[1 - z].pos)); } }
                            let mut c = w;
                            c.since = kw[y];
                            let deep = how == 2 && d > 0;
                            let mut se = Search::new(e, net, PvConfig { dodge: how == 3 && d > 0, ..PvConfig::default() });
                            se.iterate(&c, if deep { lines } else { 1 });
                            let v: Vec<(RawTurn, f32)> = if deep { se.root()[y].iter().map(|a| (a.0, a.1 as f32)).collect() } else { se.root_shares()[y].clone() };
                            se.end();
                            let mut u = rng.unit() as f32 * v.iter().map(|a| a.1.max(0.0)).sum::<f32>();
                            pair[y] = v.iter().find(|a| { u -= a.1.max(0.0); u <= 0.0 }).or(v.last()).map_or(RawTurn::IDLE, |a| a.0);
                        }
                        ev.clear();
                        e.step_events(&mut w, &pair, &mut ev);
                        if d == 0 { mine = ev.iter().find_map(|v| match v { Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize - 1 == x => Some(*projectile), _ => None }); }
                        match told(&ev, mine?, &w) { 1 => return Some(true), -1 => return Some(false), _ => {} }
                    }
                    Some(false)
                };
                let mut rng = Rng::new((t as u64) << 8 | x as u64);
                let Some(real) = fly(0, &mut rng) else { continue };
                let odds = [1, 2, 3].map(|h| (0..if h != 2 { rolls } else { rolls / 3 }).filter(|_| fly(h, &mut rng) == Some(true)).count() as f32 / if h != 2 { rolls } else { rolls / 3 } as f32);
                let (m, o) = (&s0.fighters[x], &s0.fighters[y]);
                out += &format!("{id} {x} {} {} {} {} {} {} {} {} {:.3} {:.3} {} {:.3}\n", r.bots[x].replace(' ', "_"), r.bots[y].replace(' ', "_"), s0.tick, chebyshev(m.pos, o.pos), (o.cd_move == 0) as u8, (o.cd_dash == 0) as u8,
                    (m.power_until >= s0.tick) as u8, real as u8, odds[0], odds[1], if turns[t][x].dash != DirIn::None { "dash" } else if turns[t][x].mv != DirIn::None { "step" } else { "stay" }, odds[2]);
            }
        }
        print!("{out}");
    }); });
}

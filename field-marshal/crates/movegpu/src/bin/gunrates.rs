//! gunrates MAP AIMS GAMES [OUT]
//!
//! What the gun really brings in recorded games against songbird, by where the two stand: hp a tick (12 a hit, also when
//! powered) over all ticks spent there, for songbird and for the others. From half of the games; the other half is the check.
//! AIMS: how likely the best aim hits (searcher/onepass/MAP-shots.u16). OUT: the rates, for `onepass --rates`.

use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::{wait_of, MoveMap};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::Engine;

/// Where the best aim can hit, by how likely; where it can't, by how far apart they are.
const LIKELY: [f64; 6] = [0.05, 0.1, 0.25, 0.5, 0.8, 1.01];
const FAR: [i32; 6] = [2, 4, 6, 8, 12, 99];
const KINDS: usize = LIKELY.len() + FAR.len();

#[derive(Clone, Copy, Default)]
struct Seen {
    ticks: f64,
    ready: f64,
    likely: f64,
    shots: f64,
    hits: f64,
    /// the gun's and the frost's
    hp: f64,
    frost: f64,
}
impl Seen {
    fn add(&mut self, o: &Seen) {
        self.frost += o.frost;
        (self.ticks, self.ready, self.likely, self.shots, self.hits, self.hp) = (self.ticks + o.ticks, self.ready + o.ready, self.likely + o.likely, self.shots + o.shots, self.hits + o.hits, self.hp + o.hp);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let (n, w) = (m.tiles.len(), m.n_waits());
    let aims: Vec<f64> = std::fs::read(&args[1]).unwrap().chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]]) as f64 / 65535.0).collect();
    let open = *m.tiles.iter().find(|t| (0..17).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can: Vec<usize> = (0..w).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let kinds = weapons(&e);
    let mut files: Vec<_> = std::fs::read_dir(&args[2]).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    // by half, who, where, and what the other may do
    let mut all = [[[[Seen::default(); 4]; KINDS]; 2]; 2];
    let mut from: [HashMap<&str, f64>; 2] = Default::default();
    let mut lit = [[[[0f64; 2]; KINDS]; 2]; 4];
    // (--them NAME: another bot than songbird; --all: no half is kept back)
    let them = args.iter().position(|a| a == "--them").map_or("songbird".to_string(), |i| args[i + 1].clone());
    let whole = args.iter().any(|a| a == "--all");
    let (mut games, mut events) = (0, Vec::new());
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        let who = [0, 1].map(|i| !r.bots[i].starts_with(&them) as usize);
        let half = if whole { 0 } else { games % 2 };
        games += 1;
        let mut s = r.engine.new_match(r.seed);
        let mut thrown = [None; 2];
        let mut under = [0usize; 2];
        let mut shots: HashMap<u32, (usize, usize, usize, i32)> = HashMap::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let at = [0, 1].map(|i| m.tile_at(s.fighters[i].pos));
            let place: [Option<(usize, usize)>; 2] = [0, 1].map(|i| feet[1 - i].map(|x| {
                let p = aims[(m.place(at[i]) * n + m.place(at[1 - i])) * w + x];
                let far = chebyshev(m.tile(at[0]), m.tile(at[1]));
                (if p > 0.0 { LIKELY.iter().position(|y| p < *y).unwrap() } else { LIKELY.len() + FAR.iter().position(|y| far <= *y).unwrap() }, can[x])
            }));
            let powered = [0, 1].map(|i| waits(&s, i, &kinds).1 > 0);
            for i in 0..2 {
                under[i] = powered[i] as usize + 2 * powered[1 - i] as usize;
                if let (Some((k, c)), Some(x)) = (place[i], feet[1 - i]) {
                    lit[under[i]][who[i]][k][0] += 1.0;
                    let of = &mut all[half][who[i]][k][c];
                    of.ticks += 1.0;
                    of.ready += (waits(&s, i, &kinds).0[3] == 0) as u8 as f64;
                    of.likely += aims[(m.place(at[i]) * n + m.place(at[1 - i])) * w + x];
                }
            }
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            for x in &events {
                match x {
                    Event::ProjectileSpawn { owner, projectile, .. } => {
                        let i = *owner as usize - 1;
                        if let Some((k, c)) = place[i] {
                            all[half][who[i]][k][c].shots += 1.0;
                            shots.insert(*projectile, (i, k, c, if powered[i] { 18 } else { 12 }));
                        }
                    }
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                        if let Some((i, k, c, _)) = shots.remove(projectile) {
                            lit[under[i]][who[i]][k][1] += 12.0;
                            all[half][who[i]][k][c].hits += 1.0;
                            all[half][who[i]][k][c].hp += 12.0;
                        }
                    }
                    Event::AreaSpawn { owner, .. } => {
                        let i = *owner as usize - 1;
                        thrown[i] = place[i];
                    }
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[2] => {
                        // (a frost that hits brings 14 where it was thrown)
                        let i = *attacker as usize - 1;
                        if let Some((k, c)) = thrown[i] {
                            lit[under[i]][who[i]][k][1] += 14.0;
                            all[half][who[i]][k][c].hp += 14.0;
                            all[half][who[i]][k][c].frost += 14.0;
                        }
                        *from[who[i]].entry("frost").or_default() += 14.0;
                    }
                    Event::Hit { attacker, attack, damage, .. } => *from[who[*attacker as usize - 1]].entry(if *attack as usize == kinds[0] { "gun" } else if *attack as usize == kinds[1] { "push" } else { "frost" }).or_default() += *damage as f64,
                    Event::WallSlam { attacker, damage, .. } => *from[who[*attacker as usize - 1]].entry("wall").or_default() += *damage as f64,
                    Event::Collision { attacker, damage, .. } => *from[who[*attacker as usize - 1]].entry("bump").or_default() += *damage as f64,
                    Event::ZoneDamage { fighter, damage } => *from[who[2 - *fighter as usize]].entry("zone, on the other").or_default() += *damage as f64,
                    _ => {}
                }
            }
        }
    }
    let name = |k: usize| if k < LIKELY.len() { format!("under {}", LIKELY[k]) } else { format!("0, {} away or less", FAR[k - LIKELY.len()]) };
    let mut out = serde_json::Map::new();
    for (i, who) in ["songbird", "others"].iter().enumerate() {
        println!("{who}: hp a game by {:?}", from[i].iter().map(|(k, v)| (*k, (v / games as f64 * 10.0).round() / 10.0)).collect::<Vec<_>>());
        let sum = |half: usize, k: usize| { let mut x = Seen::default(); all[half][i][k].iter().for_each(|y| x.add(y)); x };
        let mut knots = Vec::new();
        let (mut said, mut was, mut plain) = (0.0, 0.0, 0.0);
        for k in 0..KINDS {
            let (x, y) = (sum(0, k), sum(1, k));
            let rate = x.hp / x.ticks.max(1.0);
            let by_can: Vec<String> = (0..4).map(|c| { let mut z = all[0][i][k][c]; z.add(&all[1][i][k][c]); if z.ticks < 100.0 { "  -  ".into() } else { format!("{:.2}", z.hp / z.ticks) } }).collect();
            println!("  best aim {:>20}: {:>6.0} ticks, {:.2} shots a ready tick, {:.2} of them hit; {:.3} hp a tick, {:.3} of it frost (the other half {:.3}; two times the aim: {:.3}); by what the other may do (nothing, step, dash, both) {}",
                name(k), x.ticks, x.shots / x.ready.max(1.0), x.hits / x.shots.max(1.0), rate, x.frost / x.ticks.max(1.0), y.hp / y.ticks.max(1.0), 2.0 * x.likely / x.ticks.max(1.0), by_can.join(" "));
            knots.push((x.likely / x.ticks.max(1.0), rate));
            (said, was, plain) = (said + rate * y.ticks, was + y.hp, plain + 2.0 * y.likely);
        }
        println!("  the other half in all: {was:.0} hp, by these rates {said:.0}, by two times the aim {plain:.0}");
        out.insert(who.to_string(), serde_json::json!({ "likely": knots[..LIKELY.len()], "far": FAR.iter().zip(&knots[LIKELY.len()..]).map(|(d, x)| (*d, x.1)).collect::<Vec<_>>() }));
    }
    // does it hang on the power-ups, beside the damage of each hit?
    for (u, name) in ["nobody", "the one who shoots", "the other", "both"].iter().enumerate() {
        for who in 0..2 {
            let v = &lit[u][who];
            let foretold: f64 = (0..KINDS).map(|k| { let x: [f64; 2] = (0..4).fold([0.0; 2], |s, u| [s[0] + lit[u][who][k][0], s[1] + lit[u][who][k][1]]); v[k][0] * x[1] / x[0].max(1.0) }).sum();
            println!("power-up: {name}; {} shoots: {:.0} ticks, {:.0} hp counted as without one, {foretold:.0} by where they stood", ["songbird", "the other side"][who], v.iter().map(|x| x[0]).sum::<f64>(), v.iter().map(|x| x[1]).sum::<f64>());
        }
    }
    // both together
    let knots: Vec<(f64, f64)> = (0..KINDS).map(|k| {
        let mut x = Seen::default();
        all[0].iter().for_each(|y| y[k].iter().for_each(|z| x.add(z)));
        (x.likely / x.ticks.max(1.0), x.hp / x.ticks.max(1.0))
    }).collect();
    println!("both: {knots:.3?}");
    out.insert("both".into(), serde_json::json!({ "likely": knots[..LIKELY.len()], "far": FAR.iter().zip(&knots[LIKELY.len()..]).map(|(d, x)| (*d, x.1)).collect::<Vec<_>>() }));
    if let Some(f) = args.get(3) {
        std::fs::write(f, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}

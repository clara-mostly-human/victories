//! padprobe: what a network's value makes of pads and the power-up, with no search.
//!
//!   padprobe --net NET.json --az GAMES.az --map columns-21 [--games 200] [--every 7]
//!
//! On positions out of saved games where the two fighters are out of each other's sight and
//! fighter X is not powered, the value for X (-1 to 1, each fighter reading what it knows, as
//! `eval_known`) is taken as the position stands and again after one change to X:
//!   +30 hp                         (for scale)
//!   powered for 50 ticks
//!   one step nearer a power pad that lies ready, and one step further from it
//!   the pad taken (X on its tile, powered, the pad gone)
//! and the mean change of each is printed, with how many positions it was tried on. A network
//! that has learned pads shows a rise for the step nearer and a larger one for the pad taken.
//! Then, on the hidden positions where X is powered and the other is not: one step nearer the
//! other fighter (still out of its sight) and one step further, which a network that has
//! learned to use the power-up tells apart.
//! Nothing here is used by a bot: it is a way to look.

use victris_engine::azdata::GameLog;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::pvnet::{Known, PvNet};
use victris_engine::state::NO_BUFF;
use victris_engine::{Engine, State};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn value(net: &PvNet, e: &Engine, s: &State, k: &Known, x: usize) -> f64 {
    let v = net.eval_known(e, s, k).v0 as f64;
    if x == 0 { v } else { -v }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&arg(&args, "--net").expect("--net NET.json"))).expect("cannot read --net");
    let map = arg(&args, "--map").unwrap_or_else(|| "columns-21".into());
    let e = Engine::shipped(&map);
    let games = GameLog::read_all(&std::fs::read(arg(&args, "--az").expect("--az GAMES.az")).expect("cannot read --az"));
    let max: usize = arg(&args, "--games").and_then(|v| v.parse().ok()).unwrap_or(200);
    let every: i32 = arg(&args, "--every").and_then(|v| v.parse().ok()).unwrap_or(7);
    let names = ["+30 hp", "powered for 50 ticks", "one step nearer a lying power pad", "one step further from it", "the pad taken"];
    let mut sum = [0.0f64; 5];
    let mut n = [0usize; 5];
    let (mut hunt, mut hunt_n) = ([0.0f64; 2], [0usize; 2]);
    let (mut base, mut base_n) = (0.0f64, 0usize);
    for g in games.iter().take(max) {
        let mut s = e.new_match(g.seed);
        let mut known = Known::start(&e, &s);
        for t in &g.ticks {
            if s.result.is_some() {
                break;
            }
            if known.age > 0 && s.tick % every == 0 {
                for x in 0..2 {
                    let f = s.fighters[x];
                    if f.power_until != NO_BUFF && f.power_until > s.tick {
                        let o = s.fighters[1 - x];
                        if o.power_until != NO_BUFF && o.power_until > s.tick {
                            continue;
                        }
                        let v = value(&net, &e, &s, &known, x);
                        let d = chebyshev(o.pos, f.pos);
                        for (k, want) in [(0usize, -1), (1usize, 1)] {
                            let mut to = None;
                            for dx in -1..=1 {
                                for dy in -1..=1 {
                                    let p = [f.pos[0] + dx, f.pos[1] + dy];
                                    if (dx, dy) == (0, 0) || !e.map.in_bounds(p) || e.map.is_wall(p) || p == o.pos {
                                        continue;
                                    }
                                    if victris_engine::observe::can_see(&e.rules, &e.map, p, o.pos) {
                                        continue;
                                    }
                                    if chebyshev(o.pos, p) - d == want {
                                        to = Some(p);
                                    }
                                }
                            }
                            if let Some(p) = to {
                                let mut c = s;
                                c.fighters[x].pos = p;
                                hunt[k] += value(&net, &e, &c, &known, x) - v;
                                hunt_n[k] += 1;
                            }
                        }
                        continue;
                    }
                    let v = value(&net, &e, &s, &known, x);
                    base += v;
                    base_n += 1;
                    let mut try_it = |k: usize, change: &dyn Fn(&mut State)| {
                        let mut c = s;
                        change(&mut c);
                        sum[k] += value(&net, &e, &c, &known, x) - v;
                        n[k] += 1;
                    };
                    try_it(0, &|c| c.fighters[x].hp += 30);
                    try_it(1, &|c| c.fighters[x].power_until = c.tick + 50);
                    // the nearest power pad that lies ready, two tiles off or more
                    let pad = (0..e.map.pads.len())
                        .filter(|i| e.map.pads[*i].kind == PadKind::Power && s.pads[*i].available && chebyshev(e.map.pads[*i].pos, f.pos) >= 2)
                        .min_by_key(|i| chebyshev(e.map.pads[*i].pos, f.pos));
                    let Some(i) = pad else { continue };
                    let pp = e.map.pads[i].pos;
                    let d = chebyshev(pp, f.pos);
                    let other = s.fighters[1 - x].pos;
                    let step = |want: i32| -> Option<[i32; 2]> {
                        let mut best = None;
                        for dx in -1..=1 {
                            for dy in -1..=1 {
                                let p = [f.pos[0] + dx, f.pos[1] + dy];
                                if (dx, dy) == (0, 0) || !e.map.in_bounds(p) || e.map.is_wall(p) || p == other {
                                    continue;
                                }
                                // still out of the other's sight, so only X's own tile changes
                                if victris_engine::observe::can_see(&e.rules, &e.map, p, other) {
                                    continue;
                                }
                                if chebyshev(pp, p) - d == want {
                                    best = Some(p);
                                }
                            }
                        }
                        best
                    };
                    if let Some(p) = step(-1) {
                        try_it(2, &|c| c.fighters[x].pos = p);
                    }
                    if let Some(p) = step(1) {
                        try_it(3, &|c| c.fighters[x].pos = p);
                    }
                    if !victris_engine::observe::can_see(&e.rules, &e.map, pp, other) {
                        try_it(4, &|c| {
                            c.fighters[x].pos = pp;
                            c.fighters[x].power_until = c.tick + 50;
                            c.pads[i].available = false;
                            c.pads[i].respawn_tick = c.tick + 100;
                        });
                    }
                }
            }
            e.step(&mut s, &t.turns);
            known = known.next(&e, &s);
        }
    }
    println!("padprobe {map}: {base_n} hidden unpowered positions, mean value {:+.3}", base / base_n.max(1) as f64);
    for k in 0..5 {
        println!("  {:<36} {:+.4}   ({} positions)", names[k], sum[k] / n[k].max(1) as f64, n[k]);
    }
    for (k, name) in ["powered: one step nearer the other", "powered: one step further from it"].iter().enumerate() {
        println!("  {:<36} {:+.4}   ({} positions)", name, hunt[k] / hunt_n[k].max(1) as f64, hunt_n[k]);
    }
}

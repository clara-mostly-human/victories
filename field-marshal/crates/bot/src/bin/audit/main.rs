//! audit: `grow3` checked against a solver that shares nothing with it but the engine
//! (`plain.rs`), on real positions. The solver's own file is built in as it stands
//! (`tools/audit/build.sh` copies it), so what is checked is what fills the store.
//!
//!   audit worth --list FILES.txt --r 2 [--n 200] [--seed 1] [--maxdist 6] [--threads 4]
//!       the worth of N positions both ways; every one that differs is printed with the best
//!       turn the solver does not have
//!   audit lists --list FILES.txt --r 3 [--n 200]
//!       turns the rules allow that end differently from every turn on the solver's list
//!   audit keys --list FILES.txt --r 2 [--n 200]
//!       positions one or two random ticks on from real ones: do two with one key differ in worth
//!   audit frost --list FILES.txt
//!       does frost thrown with 3 ticks left or fewer ever change hp
//!   audit real --list FILES.txt --r 2
//!       the turns really played put on both lists: does the worth move
//!   --ready P: this share of positions has some timers set to 0 at random (richer lists)
//!   --at STEM:TICK: only that position
//!   --pick pads|power|zone|frost|kill|touch|wall: only positions where that is close at hand
//!   --wild P: this share of positions is made up from the real one: both fighters on random
//!       tiles near each other, timers, hp, power and stocked pads at random, its shots and
//!       frost kept

mod plain;
#[allow(dead_code, unused_imports, clippy::all)]
#[path = "../../../../../target/audit/solver.rs"]
mod solver;

use plain::{cheb, lead, show, turned, Plain};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// What is close at hand in a position.
fn kinds(e: &Engine, s: &State) -> Vec<&'static str> {
    let f = &s.fighters;
    let near = |p: [i32; 2], d: i32| f.iter().any(|f| cheb(f.pos, p) <= d);
    let mut v = Vec::new();
    if e.map.pads.iter().zip(&s.pads).any(|(p, q)| near(p.pos, 4) && (q.available || q.respawn_tick - s.tick <= 3)) {
        v.push("pads");
    }
    if f.iter().any(|f| f.power_until > 0) {
        v.push("power");
    }
    if f.iter().any(|f| cheb(f.pos, e.map.center) + 3 > s.zone_radius) {
        v.push("zone");
    }
    if s.n_areas > 0 {
        v.push("frost");
    }
    if f.iter().any(|f| f.hp <= 18) {
        v.push("kill");
    }
    if cheb(f[0].pos, f[1].pos) <= 2 {
        v.push("touch");
    }
    if s.n_projectiles > 0 {
        v.push("shots in the air");
    }
    if f.iter().any(|f| f.state != FState::Idle) {
        v.push("busy");
    }
    if f.iter().any(|f| (0..8).any(|d| e.map.step_blocked(f.pos, d))) {
        v.push("wall");
    }
    v
}

/// `s` with both fighters somewhere else, and all that can differ about them at random.
fn wild(e: &Engine, s: &State, g: &mut Rng) -> State {
    let mut s = *s;
    let open = |p: [i32; 2]| p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && !e.map.is_wall(p);
    let a = loop {
        let c = s.fighters[g.below(2)].pos;
        let p = [c[0] + g.below(9) as i32 - 4, c[1] + g.below(9) as i32 - 4];
        if open(p) {
            break p;
        }
    };
    let b = loop {
        let p = [a[0] + g.below(9) as i32 - 4, a[1] + g.below(9) as i32 - 4];
        if open(p) && p != a {
            break p;
        }
    };
    let hps = [1, 4, 5, 6, 10, 12, 13, 14, 15, 18, 19, 24, 30, 60, 100, 118, 130];
    for (f, p) in s.fighters.iter_mut().zip([a, b]) {
        f.pos = p;
        f.hp = hps[g.below(hps.len())];
        f.state = FState::Idle;
        f.state_end = 0;
        for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack[..e.rules.attacks.len()]) {
            *c = [0, 0, 0, 1, 2, 5][g.below(6)];
        }
        f.cd_move = f.cd_move.min(3);
        f.power_until = if g.below(3) == 0 { s.tick + g.below(4) as i32 } else { victris_engine::state::NO_BUFF };
        f.ticks_outside = if cheb(p, e.map.center) > s.zone_radius { g.below(45) as i32 } else { 0 };
        if g.below(8) == 0 {
            f.state = if g.below(2) == 0 { FState::Stunned } else { FState::Recovering };
            f.state_end = s.tick + if f.state == FState::Stunned { g.below(3) as i32 } else { 0 };
        }
    }
    for q in &mut s.pads[..e.map.pads.len()] {
        q.available = g.below(2) == 0;
        if !q.available {
            q.respawn_tick = s.tick + 1 + g.below(4) as i32;
        }
    }
    s
}

struct Spot {
    at: String,
    s: State,
    real: [RawTurn; 2],
}

fn describe(e: &Engine, s: &State) -> String {
    let f = |i: usize| {
        let f = &s.fighters[i];
        format!("[at {:?} hp {} {:?}{} cd move {} dash {} attacks {:?}{}]", f.pos, f.hp, f.state, if f.state == FState::Idle { String::new() } else { format!(" to {}", f.state_end) }, f.cd_move, f.cd_dash, &f.cd_attack[..e.rules.attacks.len()], if f.power_until > 0 { format!(" power to {}", f.power_until) } else { String::new() })
    };
    let shots: Vec<_> = s.projectiles().iter().map(|p| (p.owner, p.origin, p.target, p.traveled, p.bounces_left)).collect();
    format!("tick {} zone {} {} {} shots {:?} frost {:?}", s.tick, s.zone_radius, f(0), f(1), shots, s.areas().iter().map(|a| (a.owner, a.pos, a.explodes_tick)).collect::<Vec<_>>())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_default();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let num = |n: &str, d: f64| opt(n).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
    let r = num("--r", 2.0) as u32;
    let n = num("--n", 200.0) as usize;
    let maxdist = num("--maxdist", 6.0) as i32;
    let threads = num("--threads", 4.0) as usize;
    let seed = num("--seed", 1.0) as u64;
    let wide = num("--wide", 30.0) as i32;
    let ready = num("--ready", 0.0);
    let cap = num("--cap", 1e18) as u64;
    // no new position is begun after this long
    let secs = num("--secs", 1e18);
    let wilds = num("--wild", 0.0);
    let pick = opt("--pick");
    let each = num("--each", 1.0) as usize;
    let quiet = num("--quiet", 0.0) > 0.0;
    solver::audit_best(num("--best", 1.0) > 0.0);
    let files: Vec<String> = std::fs::read_to_string(opt("--list").expect("--list FILES.txt")).unwrap().lines().map(str::to_string).filter(|l| !l.is_empty()).collect();
    let only: Option<(String, i32)> = opt("--at").and_then(|v| v.split_once(':').map(|(a, b)| (a.to_string(), b.parse().unwrap())));
    let shelves = solver::audit_shelves(20);
    let next = AtomicUsize::new(0);
    let tally: Mutex<std::collections::BTreeMap<String, u64>> = Default::default();
    let count = |k: &str, v: u64| *tally.lock().unwrap().entry(k.to_string()).or_default() += v;
    let keyed: Mutex<HashMap<(u128, u32), (f64, String)>> = Default::default();
    let t0 = std::time::Instant::now();
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                // one a map, with its tables of flights
                let mut kept: HashMap<usize, Plain<'static>> = HashMap::new();
                loop {
                let j = next.fetch_add(1, Relaxed);
                if j >= n || (only.is_some() && j > 0) || t0.elapsed().as_secs_f64() > secs {
                    break;
                }
                let mut g = Rng(seed.wrapping_mul(1_000_003).wrapping_add(j as u64));
                let path = match &only {
                    Some((stem, _)) => files.iter().find(|f| f.contains(stem.as_str())).expect("no such game").clone(),
                    None => files[g.below(files.len())].clone(),
                };
                let text = match std::fs::read(&path) {
                    Ok(b) if b.starts_with(&[0x1f, 0x8b]) => panic!("gunzip {path} first"),
                    Ok(b) => String::from_utf8(b).unwrap(),
                    Err(_) => continue,
                };
                let Ok(game) = parse_replay(&text) else { continue };
                let stem = std::path::Path::new(&path).file_stem().unwrap().to_string_lossy().to_string();
                let desk = solver::audit_desk(&game.engine);
                let e = desk.e;
                let mut s = e.new_match(game.seed);
                let mut spots = Vec::new();
                for t in &game.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let near = cheb(s.fighters[0].pos, s.fighters[1].pos) <= maxdist;
                    if only.as_ref().map_or(near && pick.as_ref().is_none_or(|p| kinds(e, &s).contains(&p.as_str())), |o| o.1 == s.tick) {
                        spots.push(Spot { at: format!("{stem}:{}", s.tick), s, real: t.turns });
                    }
                    e.step(&mut s, &t.turns);
                }
                if spots.is_empty() {
                    continue;
                }
                // a few positions of each game
                for _ in 0..each.min(spots.len()) {
                let k = g.below(spots.len());
                let mut q = spots.swap_remove(k);
                if (g.below(1000) as f64) < ready * 1000.0 {
                    for f in &mut q.s.fighters {
                        if f.state == FState::Idle {
                            for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack) {
                                if g.below(2) == 0 {
                                    *c = 0;
                                }
                            }
                        }
                    }
                    q.at += " (timers changed)";
                }
                if (g.below(1000) as f64) < wilds * 1000.0 {
                    q.s = wild(e, &q.s, &mut g);
                    q.at += &format!(" (made up, seed {seed} job {j})");
                }
                let p = kept.entry(e as *const Engine as usize).or_insert_with(|| Plain::new(e, wide));
                p.clear();
                p.cap = cap;
                match mode.as_str() {
                    "worth" | "real" => {
                        let more: [&[RawTurn]; 2] = if mode == "real" { [&q.real[..1], &q.real[1..]] } else { [&[], &[]] };
                        let t = std::time::Instant::now();
                        let a = p.solve(&q.s, r, more);
                        if p.over {
                            count("too big", 1);
                            continue;
                        }
                        let mine = t.elapsed().as_secs_f64();
                        let (v, xs, ys) = solver::audit_value(&desk, &shelves, &q.s, 0, r);
                        count("positions", 1);
                        count("unproved", p.unproved);
                        count("unproved by more than 1/1000 hp", (p.worst > 1e-3) as u64);
                        for k in kinds(e, &q.s) {
                            count(&format!("  with {k}"), 1);
                            if (v - a.v).abs() > 1e-3 {
                                count(&format!("  DIFFERENT with {k}"), 1);
                            }
                        }
                        count("plain ms", (mine * 1e3) as u64);
                        if (v - a.v).abs() <= 1e-3 {
                            count("same", 1);
                            continue;
                        }
                        count("DIFFERENT", 1);
                        count("gap in 1/1000 hp", ((v - a.v).abs() * 1000.0) as u64);
                        // is it the list, or something the solver remembered from elsewhere?
                        let fresh = solver::audit_value(&desk, &solver::audit_shelves(16), &q.s, 0, r).0;
                        if (fresh - v).abs() > 1e-3 {
                            count("DIFFERENT, and other again with nothing remembered", 1);
                        }
                        if quiet {
                            continue;
                        }
                        // what the solver's mixes really give up against the whole lists
                        let mut out = format!("DIFF r{r} {} {}: solver {v:.4} (nothing remembered {fresh:.4}) plain {:.4}\n  {}\n", q.at, e.map.name, a.v, describe(e, &q.s));
                        let here = lead(&q.s);
                        for (who, l, against) in [(0usize, &a.rows, &ys), (1, &a.cols, &xs)] {
                            let sum: f64 = against.iter().map(|k| k.1 as f64).sum();
                            let mut best: Option<(f64, RawTurn)> = None;
                            for t in l {
                                let mut w = 0.0;
                                for (o, pr) in against {
                                    let st = if who == 0 { p.step(&q.s, *t, *o) } else { p.step(&q.s, *o, *t) };
                                    w += *pr as f64 / sum * ((lead(&st) - here) as f64 + p.worth(&st, r - 1));
                                }
                                let better = best.is_none_or(|b| if who == 0 { w > b.0 } else { w < b.0 });
                                if better {
                                    best = Some((w, *t));
                                }
                            }
                            if let Some((w, t)) = best {
                                out += &format!("  fighter {} best v the solver's mix: {} gives {w:.4}; it can fire from {:?}\n", who + 1, show(e, &t), p.launches(&q.s, who, RawTurn { attack: AttackIn::None, ..t }));
                                if opt("--at").is_some() {
                                    // answer by answer, beside the solver's own turns of the same move
                                    let same: Vec<RawTurn> = solver::audit_turns(e, &q.s, who, r).into_iter().filter(|o| o.mv == t.mv && o.dash == t.dash).collect();
                                    for (o, pr) in against {
                                        let mut play = |t: RawTurn| {
                                            let st = if who == 0 { p.step(&q.s, t, *o) } else { p.step(&q.s, *o, t) };
                                            ((lead(&st) - here) as f64 + p.worth(&st, r - 1), st.fighters[who].pos)
                                        };
                                        let (g, at) = play(t);
                                        let l: Vec<f64> = same.iter().map(|o| play(*o).0).collect();
                                        out += &format!("      v {} ({:.3}): {g:.3}, ending on {at:?}; the solver's own turns with this move: {:.3} to {:.3}\n", show(e, o), pr, l.iter().copied().fold(f64::INFINITY, f64::min), l.iter().copied().fold(f64::NEG_INFINITY, f64::max));
                                    }
                                    let mean = |t: &RawTurn, p: &mut Plain<'static>| against.iter().map(|(o, pr)| { let st = if who == 0 { p.step(&q.s, *t, *o) } else { p.step(&q.s, *o, *t) }; *pr as f64 / sum * ((lead(&st) - here) as f64 + p.worth(&st, r - 1)) }).sum::<f64>();
                                    let l: Vec<(f64, RawTurn)> = same.iter().map(|t| (mean(t, p), *t)).collect();
                                    if let Some(b) = l.iter().copied().reduce(|a, b| if (b.0 > a.0) == (who == 0) { b } else { a }) {
                                        out += &format!("      the best of those {}: {} gives {:.4}\n", l.len(), show(e, &b.1), b.0);
                                    }
                                }
                            }
                        }
                        let mixes = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-6).map(|(t, p)| format!("{} {:.3}", show(e, t), p)).collect::<Vec<_>>().join("; ");
                        let theirs = |l: &[(RawTurn, f32)]| l.iter().map(|q| format!("{} {:.3}", show(e, &q.0), q.1)).collect::<Vec<_>>().join("; ");
                        out += &format!("  plain 1: {}\n  plain 2: {}\n  solver 1: {}\n  solver 2: {}", mixes(&a.rows, &a.x), mixes(&a.cols, &a.y), theirs(&xs), theirs(&ys));
                        println!("{out}");
                    }
                    "lists" => {
                        count("positions", 1);
                        let mut out = String::new();
                        for i in 0..2 {
                            let all = p.turns(&q.s, i, r);
                            let had = solver::audit_turns(e, &q.s, i, r);
                            for m in p.moves(&q.s, i) {
                                let sites = p.launches(&q.s, i, m);
                                let aim = |t: &RawTurn| match t.attack {
                                    AttackIn::Named { attack, target: TargetIn::Tile(q) } if attack as usize == p.arms.gun && t.mv == m.mv && t.dash == m.dash => Some(q),
                                    _ => None,
                                };
                                let a: Vec<_> = all.iter().filter_map(aim).collect();
                                let b: Vec<_> = had.iter().filter_map(aim).collect();
                                let mine: std::collections::HashSet<u64> = b.iter().map(|t| p.sign(&q.s, i, &sites, *t, r)).collect();
                                for t in a {
                                    let g = p.sign(&q.s, i, &sites, t, r);
                                    count("shots", 1);
                                    if mine.contains(&g) {
                                        continue;
                                    }
                                    let set = p.hits(&q.s, i, &sites, t, r);
                                    let under = b.iter().any(|o| {
                                        let w = p.hits(&q.s, i, &sites, *o, r);
                                        set.iter().all(|k| w.contains(k))
                                    });
                                    if under {
                                        count("shots another one covers", 1);
                                    } else {
                                        count(if sites.len() > 1 { "SHOTS MISSING, more than one tile to fire from" } else { "SHOTS MISSING, one tile to fire from" }, 1);
                                        if out.is_empty() {
                                            out = format!("MISSING r{r} {} fighter {}: {} from {:?}: {}", q.at, i + 1, show(e, &m.with_attack(p.arms.gun as u8, t)), sites, describe(e, &q.s));
                                        }
                                    }
                                }
                                let bare = |t: &&RawTurn| t.mv == m.mv && t.dash == m.dash && !matches!(t.attack, AttackIn::Named { target: TargetIn::Tile(_), .. });
                                for t in all.iter().filter(bare) {
                                    // a repulsor that can touch nobody is its move alone
                                    if !had.contains(t) && !p.idle_burst(&q.s, i, *t) {
                                        count("OTHER TURNS MISSING", 1);
                                        out += &format!("\nMISSING r{r} {} fighter {}: {}: {}", q.at, i + 1, show(e, t), describe(e, &q.s));
                                    }
                                }
                            }
                        }
                        if !out.is_empty() {
                            count("positions with a turn missing", 1);
                            if !quiet {
                                println!("{out}");
                            }
                        }
                    }
                    "keys" => {
                        // the position itself in its 8 pictures, and positions one or two random ticks on
                        let mut l: Vec<(String, State)> = (0..8).filter_map(|t| turned(e, &q.s, t).map(|s| (format!("{} picture {t}", q.at), s))).collect();
                        for w in 0..24 {
                            let mut s = q.s;
                            for _ in 0..1 + w % 2 {
                                if s.result.is_none() {
                                    let (a, b) = (p.turns(&s, 0, r + 1), p.turns(&s, 1, r + 1));
                                    let t = [a[g.below(a.len())], b[g.below(b.len())]];
                                    e.step(&mut s, &t);
                                }
                            }
                            if s.result.is_none() {
                                l.push((format!("{} walk {w} (seed {seed} job {j})", q.at), s));
                                if let Some(m) = turned(e, &s, 1 + g.below(7)) {
                                    l.push((format!("{} walk {w} turned (seed {seed} job {j})", q.at), m));
                                }
                            }
                        }
                        for (name, s) in l {
                            p.clear();
                            let v = p.worth(&s, r);
                            if p.over {
                                continue;
                            }
                            for x in 0..2 {
                                let v = if x == 0 { v } else { -v };
                                let k = solver::audit_key(&desk, &s, x, r);
                                let had = keyed.lock().unwrap().get(&(k, r)).cloned();
                                match had {
                                    None => {
                                        keyed.lock().unwrap().insert((k, r), (v, format!("{name} fighter {} on {}: {}", x + 1, e.map.name, describe(e, &s))));
                                        count("keys", 1);
                                    }
                                    Some((w, first)) => {
                                        if (v - w).abs() <= 1e-3 {
                                            count("met again, same worth", 1);
                                        } else {
                                            count("ONE KEY, TWO WORTHS", 1);
                                            if !quiet {
                                                println!("KEY r{r}: {w:.4} {first}\n     v {v:.4} {name} fighter {} on {}: {}", x + 1, e.map.name, describe(e, &s));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    "wide" => {
                        // how many different shots there are when targets farther out are tried
                        for w in [8, 12, 16, 20, 25, 30, 45, 60, 90] {
                            let mut p = Plain::new(e, w);
                            let l: usize = (0..2).map(|i| p.turns(&q.s, i, r).len()).sum();
                            count(&format!("turns with targets up to {w:>2} tiles out"), l as u64);
                        }
                    }
                    "frost" => {
                        // both play at random for 3 ticks; fighter 1 or 2 throws frost at a random tile in the first
                        for i in 0..2 {
                            let f = &q.s.fighters[i];
                            if f.state != FState::Idle || f.cd_attack[p.arms.frost] > 0 {
                                continue;
                            }
                            for _ in 0..200 {
                                let at = [f.pos[0] + g.below(15) as i32 - 7, f.pos[1] + g.below(15) as i32 - 7];
                                let m = p.moves(&q.s, i);
                                let m = m[g.below(m.len())];
                                let (mut a, mut b) = (q.s, q.s);
                                for k in 0..3 {
                                    let o = p.turns(&a, 1 - i, 3 - k);
                                    let o = o[g.below(o.len())];
                                    let (ta, tb) = if k == 0 { (m.with_attack(p.arms.frost as u8, at), m) } else {
                                        let l = p.turns(&a, i, 3 - k);
                                        let t = l[g.below(l.len())];
                                        (t, t)
                                    };
                                    let put = |t: RawTurn| if i == 0 { [t, o] } else { [o, t] };
                                    e.step(&mut a, &put(ta));
                                    e.step(&mut b, &put(tb));
                                    count("ticks played with and without frost", 1);
                                    if [a.fighters[0].hp, a.fighters[1].hp] != [b.fighters[0].hp, b.fighters[1].hp] || a.fighters[0].pos != b.fighters[0].pos || a.fighters[1].pos != b.fighters[1].pos {
                                        count("FROST CHANGED SOMETHING", 1);
                                    }
                                    if a.result.is_some() || b.result.is_some() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    _ => panic!("worth, lists, keys, frost, wide or real"),
                }
                }
                }
            });
        }
    });
    println!("== {mode} r{r} seed {seed} {:.1} s", t0.elapsed().as_secs_f64());
    for (k, v) in tally.lock().unwrap().iter() {
        println!("   {k}: {v}");
    }
}

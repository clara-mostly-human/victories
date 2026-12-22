//! gpucheck: the GPU tick against the Rust engine, pair by pair, on positions from real games
//! and from play that runs on from them.
//!
//!   gpucheck --list GAMES.txt [--positions 2000000] [--threads 4] [--batch 32768] [--seed 1]
//!            [--playout 12] [--per 400] [--mutate 0.5] [--wild 6]
//!
//! For each position: every pair of the solver's turns for both fighters (a random `--per` of
//! them when there are more), plus `--wild` odd turns a side (bad directions, unknown attacks,
//! missing or bad targets, moves into walls) against the other's. Each pair is played on the GPU
//! and on the CPU, and these must be equal: the whole state after the tick, the tick's summary
//! (hp lost, wall slams), the solver's fingerprint with a random horizon, the lead change and
//! the timers. The game then goes on from the position by one of the pairs (picked at random,
//! shots and frosts favoured) for `--playout` ticks. With `--mutate P`, a share P of the start
//! positions first has details changed at random (hp, timers, tick and zone, pads, buffs,
//! stuns, where the fighters stand) to reach the rarer rules.
//!
//! The real games give start positions only; no move of theirs is learned from.

use std::collections::HashMap;
use std::io::Write;
use std::time::Instant;
use victris_engine::events::Event;
use victris_engine::replay::parse_replay;
use victris_engine::state::{FState, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};
use victris_gpu::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below((hi - lo + 1) as u64) as i32
    }
}

fn wild_turn(e: &Engine, r: &mut Rng, s: &State, seat: usize) -> RawTurn {
    let dir = |r: &mut Rng| match r.below(10) {
        0..=2 => DirIn::None,
        3 => DirIn::Bad,
        _ => DirIn::Dir(r.below(8) as u8),
    };
    let mut t = RawTurn { mv: dir(r), dash: if r.chance(0.3) { dir(r) } else { DirIn::None }, ..RawTurn::IDLE };
    let n = e.rules.attacks.len() as u64;
    t.attack = match r.below(8) {
        0 | 1 => AttackIn::None,
        2 => AttackIn::Unknown,
        _ => {
            let attack = r.below(n) as u8;
            let o = s.fighters[1 - seat].pos;
            let me = s.fighters[seat].pos;
            let target = match r.below(10) {
                0 => TargetIn::Missing,
                1 => TargetIn::Bad,
                2..=4 => TargetIn::Tile(o),
                5 => TargetIn::Tile(me),
                6 => TargetIn::Tile([r.range(-3, e.map.w + 2), r.range(-3, e.map.h + 2)]),
                _ => TargetIn::Tile([me[0] + r.range(-8, 8), me[1] + r.range(-8, 8)]),
            };
            AttackIn::Named { attack, target }
        }
    };
    t
}

fn floor_near(e: &Engine, r: &mut Rng, around: [i32; 2], d: i32) -> [i32; 2] {
    for _ in 0..200 {
        let p = [around[0] + r.range(-d, d), around[1] + r.range(-d, d)];
        if e.map.in_bounds(p) && !e.map.is_wall(p) {
            return p;
        }
    }
    around
}

/// Changes details of a start position at random, within what the engine takes.
fn mutate(e: &Engine, r: &mut Rng, s: &mut State) {
    let max_hp = e.rules.max_hp;
    if r.chance(0.5) {
        let t = match r.below(4) {
            0 => r.range(1, 199),
            1 => r.range(200, 420),
            2 => r.range(420, 598),
            _ => e.rules.max_ticks - 1 - r.range(0, 3),
        };
        s.tick = t;
        s.zone_radius = zone_radius_at(&e.rules, &e.map, t - 1);
    }
    for i in 0..2 {
        let f = &mut s.fighters[i];
        if r.chance(0.5) {
            f.hp = match r.below(3) {
                0 => r.range(1, 15),
                1 => r.range(1, max_hp),
                _ => max_hp,
            };
        }
        if r.chance(0.4) {
            f.cd_move = r.range(0, 4);
            f.cd_dash = r.range(0, 13);
            for c in f.cd_attack.iter_mut().take(e.rules.attacks.len()) {
                *c = if r.chance(0.6) { 0 } else { r.range(0, 14) };
            }
        }
        if r.chance(0.25) {
            f.power_until = if r.chance(0.2) { NO_BUFF } else { s.tick + r.range(-1, 50) };
        }
        if r.chance(0.1) {
            f.state = if r.chance(0.5) { FState::Stunned } else { FState::Recovering };
            f.state_end = s.tick + r.range(-1, 3);
        }
        if r.chance(0.2) {
            f.ticks_outside = r.range(0, 45);
        }
        if r.chance(0.05) {
            f.damage_dealt = r.range(0, 300);
        }
    }
    if r.chance(0.3) {
        // the fighters close together, often against a wall or on a pad
        let a = s.fighters[0].pos;
        let mut b = floor_near(e, r, a, 3);
        if b == a {
            b = s.fighters[1].pos;
        }
        if b != a {
            s.fighters[1].pos = b;
        }
    }
    if r.chance(0.2) && !e.map.pads.is_empty() {
        let k = r.below(e.map.pads.len() as u64) as usize;
        let i = r.below(2) as usize;
        let pad = e.map.pads[k].pos;
        let near = floor_near(e, r, pad, 2);
        if near != s.fighters[1 - i].pos {
            s.fighters[i].pos = near;
        }
    }
    for k in 0..e.map.pads.len() {
        if r.chance(0.3) {
            s.pads[k].available = r.chance(0.5);
            s.pads[k].respawn_tick = if s.pads[k].available { s.tick - r.range(0, 50) } else { s.tick + r.range(-1, 3) };
        }
    }
}

#[derive(Default)]
struct Tally {
    positions: u64,
    pairs: u64,
    wrong: u64,
    fallback: u64,
    skipped: u64,
    ev: HashMap<&'static str, u64>,
}

fn count_events(ev: &[Event], t: &mut HashMap<&'static str, u64>) {
    let mut seen: Vec<&'static str> = Vec::new();
    for e in ev {
        let k = match e {
            Event::Rejected { .. } => "rejected part of a turn",
            Event::Dash { .. } => "dash",
            Event::Pickup { .. } => "pad taken",
            Event::Hit { ricochet: true, .. } => "hit off a wall",
            Event::Hit { .. } => "hit",
            Event::WallSlam { .. } => "wall slam",
            Event::Collision { .. } => "fighters collide",
            Event::Knockback { .. } => "push",
            Event::AreaSpawn { .. } => "frost thrown",
            Event::AreaExplode { .. } => "frost explodes",
            Event::ProjectileSpawn { .. } => "shot fired",
            Event::ProjectileBounce { .. } => "shot bounces",
            Event::ProjectileEnd { reason: "wall", .. } => "shot ends on a wall",
            Event::ZoneDamage { .. } => "zone damage",
            Event::ZoneShrink { .. } => "zone shrinks",
            Event::Death { .. } => "death",
            Event::BuffEnd { .. } => "power ends",
            Event::PickupSpawn { .. } => "pad restocks",
            _ => continue,
        };
        if !seen.contains(&k) {
            seen.push(k);
            *t.entry(k).or_default() += 1;
        }
    }
}

/// A replay's text; a `.gz` file is unpacked by `gzip -dc`.
fn replay_text(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").args(["-dc", path]).output().ok()?;
        return String::from_utf8(out.stdout).ok();
    }
    std::fs::read_to_string(path).ok()
}

/// One position and the pairs to check on it.
struct Job {
    s: State,
    e: usize,
    turns: Vec<([RawTurn; 2], u32, usize)>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let num = |name: &str, d: f64| opt(name).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    let list = opt("--list").expect("--list GAMES.txt");
    let want = num("--positions", 2_000_000.0) as u64;
    let threads = num("--threads", 4.0) as usize;
    let batch = num("--batch", 32768.0) as usize;
    let seed = num("--seed", 1.0) as u64;
    let playout = num("--playout", 12.0) as usize;
    let per = num("--per", 400.0) as usize;
    let mutate_p = num("--mutate", 0.5);
    let wild = num("--wild", 6.0) as usize;
    let tg = num("--tg", 64.0) as u32;

    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read --list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut gpu = Gpu::open(tg).unwrap_or_else(|e| panic!("GPU: {e}"));
    eprintln!("GPU {} (threadgroup {}, kernel allows {}, SIMD {})", gpu.name, gpu.info[0], gpu.info[1], gpu.info[2]);

    // engines by world, so that every job names its world
    let mut engines: Vec<Engine> = Vec::new();
    let mut worlds: Vec<u32> = Vec::new();
    let mut tally = Tally::default();
    let t0 = Instant::now();
    let mut rng = Rng(seed);
    let mut fi = 0usize;
    let mut last_report = Instant::now();
    'outer: while tally.positions < want {
        // ---- gather jobs (start positions from games, then play on from them)
        let mut jobs: Vec<Job> = Vec::new();
        let mut n_pairs = 0usize;
        while n_pairs < batch {
            let path = &files[fi % files.len()];
            fi += 1;
            if fi > files.len() * 1000 {
                break 'outer;
            }
            let Some(text) = replay_text(path) else { continue };
            let Ok(rep) = parse_replay(&text) else { continue };
            let wi = match engines.iter().position(|e| e.rules.hash == rep.engine.rules.hash && e.map.name == rep.engine.map.name) {
                Some(i) => i,
                None => {
                    worlds.push(gpu.world(&rep.engine).unwrap_or_else(|e| panic!("world: {e}")));
                    engines.push(rep.engine.clone());
                    engines.len() - 1
                }
            };
            let e = &engines[wi];
            // a few start positions from this game
            let mut s = e.new_match(rep.seed);
            let mut starts: Vec<State> = Vec::new();
            let every = 1 + rng.below(25) as usize;
            for (k, t) in rep.ticks.iter().enumerate() {
                if s.result.is_some() {
                    break;
                }
                if k % every == 0 && rng.chance(0.25) {
                    starts.push(s);
                }
                e.step(&mut s, &t.turns);
            }
            for mut st in starts.into_iter().take(1 + (batch / 2000).max(1)) {
                if rng.chance(mutate_p) {
                    mutate(e, &mut rng, &mut st);
                }
                for _ in 0..playout.max(1) {
                    if st.result.is_some() {
                        break;
                    }
                    if to_g(&st).is_none() {
                        tally.skipped += 1;
                        break;
                    }
                    let (mut l0, mut l1) = (Vec::new(), Vec::new());
                    solver_turns(e, &st, 0, &mut l0);
                    solver_turns(e, &st, 1, &mut l1);
                    let mut pairs: Vec<[RawTurn; 2]> = Vec::new();
                    for a in &l0 {
                        for b in &l1 {
                            pairs.push([*a, *b]);
                        }
                    }
                    if pairs.len() > per {
                        for i in 0..per {
                            let j = i + rng.below((pairs.len() - i) as u64) as usize;
                            pairs.swap(i, j);
                        }
                        pairs.truncate(per);
                    }
                    for _ in 0..wild {
                        let w0 = wild_turn(e, &mut rng, &st, 0);
                        let w1 = wild_turn(e, &mut rng, &st, 1);
                        pairs.push([w0, l1[rng.below(l1.len() as u64) as usize]]);
                        pairs.push([l0[rng.below(l0.len() as u64) as usize], w1]);
                        pairs.push([w0, w1]);
                    }
                    pairs.retain(|p| p[0].pack().is_some() && p[1].pack().is_some());
                    let turns: Vec<([RawTurn; 2], u32, usize)> = pairs
                        .iter()
                        .map(|p| {
                            let r = if rng.chance(0.2) { 255 } else { rng.below(9) as u32 };
                            (*p, r, rng.below(2) as usize)
                        })
                        .collect();
                    // on to the next position by one pair: shots and frosts favoured
                    let pick = {
                        let armed: Vec<usize> = (0..pairs.len()).filter(|i| pairs[*i].iter().any(|t| t.attack != AttackIn::None)).collect();
                        if !armed.is_empty() && rng.chance(0.6) {
                            pairs[armed[rng.below(armed.len() as u64) as usize]]
                        } else {
                            pairs[rng.below(pairs.len() as u64) as usize]
                        }
                    };
                    n_pairs += turns.len();
                    jobs.push(Job { s: st, e: wi, turns });
                    e.step(&mut st, &pick);
                }
            }
        }
        if jobs.is_empty() {
            break;
        }
        // ---- the GPU's answers
        let mut states: Vec<GState> = vec![GState::default(); jobs.len()];
        let mut flights: Vec<GFlight> = vec![GFlight::default(); jobs.len() * GP];
        let mut reqs: Vec<GReq> = Vec::with_capacity(n_pairs);
        for (ji, j) in jobs.iter().enumerate() {
            assert!(pack(&engines[j.e], &j.s, &mut states[ji], &mut flights[ji * GP..(ji + 1) * GP]));
            for (p, r, x) in &j.turns {
                reqs.push(GReq { pos: ji as u32, t0: p[0].pack().unwrap(), t1: p[1].pack().unwrap(), meta: meta(*r, *x, worlds[j.e]) });
            }
        }
        let (outs, ost, sums) = gpu.run(0, &states, &flights, &reqs, Mode::Full).unwrap_or_else(|e| panic!("{e}"));
        // ---- the CPU's, side by side, on several threads
        let mut starts_at = Vec::with_capacity(jobs.len());
        let mut acc = 0usize;
        for j in &jobs {
            starts_at.push(acc);
            acc += j.turns.len();
        }
        let chunk = jobs.len().div_ceil(threads.max(1));
        let results: Vec<Tally> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads.max(1))
                .map(|t| {
                    let (jobs, engines, outs, ost, sums, starts_at) = (&jobs, &engines, &outs, &ost, &sums, &starts_at);
                    sc.spawn(move || {
                        let mut tl = Tally::default();
                        let mut ev = Vec::new();
                        for ji in (t * chunk)..((t + 1) * chunk).min(jobs.len()) {
                            let j = &jobs[ji];
                            let e = &engines[j.e];
                            tl.positions += 1;
                            for (k, (p, r, x)) in j.turns.iter().enumerate() {
                                let q = starts_at[ji] + k;
                                if outs[q].flags != 0 {
                                    tl.fallback += 1;
                                    continue;
                                }
                                let mut st = j.s;
                                let sum = e.step_events(&mut st, p, &mut ev);
                                count_events(&ev, &mut tl.ev);
                                let want = out_of(&j.s, &st, *r, *x);
                                let got_s = from_g(&ost[q]);
                                let ok_state = same_state(&st, &got_s);
                                let ok_sum = sums[q].hp_lost == sum.hp_lost && sums[q].slam == [sum.slammed[0] as i32, sum.slammed[1] as i32];
                                let ok_out = outs[q] == want;
                                tl.pairs += 1;
                                if !(ok_state && ok_sum && ok_out) {
                                    tl.wrong += 1;
                                    if tl.wrong <= 3 {
                                        eprintln!("WRONG state {ok_state} summary {ok_sum} out {ok_out}\n  start {:?}\n  turns {:?}\n  cpu {:?}\n  gpu {:?}\n  cpu sum {:?} gpu {:?}\n  cpu out {:?}\n  gpu out {:?}", j.s, p, st, got_s, sum, sums[q], want, outs[q]);
                                    }
                                }
                            }
                        }
                        tl
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for r in results {
            tally.positions += r.positions;
            tally.pairs += r.pairs;
            tally.wrong += r.wrong;
            tally.fallback += r.fallback;
            for (k, v) in r.ev {
                *tally.ev.entry(k).or_default() += v;
            }
        }
        if last_report.elapsed().as_secs_f64() > 20.0 {
            last_report = Instant::now();
            eprintln!("{:.0}s: positions {} pairs {} wrong {} played on the CPU {} skipped {}", t0.elapsed().as_secs_f64(), tally.positions, tally.pairs, tally.wrong, tally.fallback, tally.skipped);
            let _ = std::io::stderr().flush();
        }
    }
    let mut ev: Vec<_> = tally.ev.iter().collect();
    ev.sort_by_key(|k| std::cmp::Reverse(*k.1));
    println!(
        "{}",
        serde_json::json!({
            "gpu": gpu.name, "secs": t0.elapsed().as_secs_f64(), "positions": tally.positions, "pairs": tally.pairs,
            "wrong": tally.wrong, "played_on_cpu": tally.fallback, "skipped_too_many_in_air": tally.skipped,
            "pairs_with": ev.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect::<serde_json::Map<_, _>>(),
        })
    );
    if tally.wrong > 0 {
        std::process::exit(1);
    }
}

//! netbench: the pvnet's costs on the CPU, one position at a time as the bot and the trainer do
//! it, and the same positions written out for the GPU and Neural Engine tests.
//!   netbench init  MAP DATA.az OUT.json [H1 H2]   blank net started as aztrain starts one
//!   netbench time  MAP NET.json DATA.az THREADS    cost of each part, a position
//!   netbench eval  MAP DATA.az NET.json...         held-out loss of nets
//!   netbench exact MAP PRICED.jsonl GAMESDIR OUTDIR NET LINES MIN KEEP   lessons from priced exact answers
//!   netbench dump  MAP DATA.az OUT.bin             inputs, legal turns, targets (little-endian)
mod own;
#[allow(dead_code)]
mod ownlog;
use std::hint::black_box;
use std::io::Write;
use std::time::Instant;
use victris_engine::azdata::GameLog;
use victris_engine::pvnet::*;
use victris_engine::{Engine, RawTurn};

const PAD: usize = 128;

fn load(e: &Engine, f: &str) -> Vec<Sample> {
    let mut v = Vec::new();
    for g in GameLog::read_all(&std::fs::read(f).unwrap()) {
        assert!(g.samples(e, &mut v), "a game did not replay");
    }
    v
}
fn net(f: &str) -> PvNet {
    PvNet::load(std::path::Path::new(f)).expect("net")
}

/// A state as the solver's files hold it (the official replay's names).
fn state_of(e: &Engine, v: &serde_json::Value) -> victris_engine::state::State {
    use victris_engine::state::*;
    let n = |v: &serde_json::Value| v.as_i64().unwrap() as i32;
    let p = |v: &serde_json::Value| [n(&v[0]), n(&v[1])];
    let at = |v: &serde_json::Value| e.rules.attacks.iter().position(|q| Some(q.name.as_str()) == v.as_str()).expect("an attack the rules do not have");
    let mut s = e.new_match(v["seed"].as_i64().unwrap());
    s.rng = v["rng"]["s"].as_str().unwrap().parse().unwrap();
    s.tick = n(&v["tick"]);
    s.next_projectile_id = n(&v["next_projectile_id"]) as u32;
    s.zone_radius = n(&v["zone"]["radius"]);
    assert!(v["result"].is_null());
    for (i, f) in v["fighters"].as_array().unwrap().iter().enumerate() {
        let o = &mut s.fighters[i];
        assert_eq!(n(&f["id"]), i as i32 + 1);
        o.pos = p(&f["pos"]);
        o.hp = n(&f["hp"]);
        o.state = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead].into_iter().find(|q| Some(q.name()) == f["state"].as_str()).unwrap();
        o.state_end = n(&f["state_end"]);
        let c = &f["cooldowns"];
        (o.cd_move, o.cd_dash, o.cd_shout) = (n(&c["move"]), n(&c["dash"]), n(&c["shout"]));
        for (k, q) in e.rules.attacks.iter().enumerate() { if !c[q.name.as_str()].is_null() { o.cd_attack[k] = n(&c[q.name.as_str()]) } }
        o.ticks_outside = n(&f["ticks_outside"]);
        o.invulnerable = f["invulnerable"].as_bool().unwrap();
        o.alive = f["alive"].as_bool().unwrap();
        o.damage_dealt = n(&f["damage_dealt"]);
        o.power_until = f["buffs"]["power"].as_i64().map_or(NO_BUFF, |q| q as i32);
    }
    s.projectiles = [EMPTY_PROJECTILE; MAX_PROJECTILES];
    s.n_projectiles = v["projectiles"].as_array().unwrap().len() as u8;
    for (i, q) in v["projectiles"].as_array().unwrap().iter().enumerate() {
        s.projectiles[i] = Projectile { id: n(&q["id"]) as u32, owner: n(&q["owner"]) as u8 - 1, attack: at(&q["attack"]) as u8, origin: p(&q["origin"]), target: p(&q["target"]), traveled: n(&q["traveled"]), max_travel: n(&q["max_travel"]), pos: p(&q["pos"]), exact_pos: p(&q["exact_pos"]), speed: n(&q["speed"]), damage: n(&q["damage"]), bounces_left: n(&q["bounces_left"]) };
    }
    s.areas = [EMPTY_AREA; MAX_AREAS];
    s.n_areas = v["areas"].as_array().unwrap().len() as u8;
    for (i, q) in v["areas"].as_array().unwrap().iter().enumerate() {
        s.areas[i] = Area { id: n(&q["id"]) as u32, owner: n(&q["owner"]) as u8 - 1, attack: at(&q["attack"]) as u8, pos: p(&q["pos"]), origin: p(&q["origin"]), launched_tick: n(&q["launched_tick"]), explodes_tick: n(&q["explodes_tick"]), radius: n(&q["radius"]), damage: n(&q["damage"]), slow: n(&q["slow"]) };
    }
    for q in v["pickups"].as_array().unwrap() {
        let i = e.map.pads.iter().position(|d| d.pos == p(&q["pos"])).expect("a pad the map does not have");
        s.pads[i] = Pad { available: q["available"].as_bool().unwrap(), respawn_tick: n(&q["respawn_tick"]) };
    }
    s
}

/// f32 to the bits of a half float (values here are small and never denormal but for zero)
fn half(v: f32) -> u16 {
    if v == 0.0 { return 0; }
    let b = v.to_bits();
    let (sign, exp, man) = ((b >> 16) & 0x8000, ((b >> 23) & 0xff) as i32 - 127 + 15, b & 0x7f_ffff);
    if exp <= 0 { return sign as u16; }
    if exp >= 31 { return (sign | 0x7c00) as u16; }
    let r = (sign | (exp as u32) << 10 | man >> 13) + ((man >> 12) & 1);
    r as u16
}

/// `Search::root_earned` worked out afterwards, from the plain visits a lesson holds and its teacher's own shares. A settled
/// search holds every tried turn's upper bound level, w/n + c p' sqrt(N) / (1 + n), so the turns' scores follow from their
/// visits up to one constant, which drops out of the comparison root_earned makes; c and sqrt(N) drop out as well.
fn earned_again(e: &Engine, net: &PvNet, r: &mut Sample, ts: &mut Vec<RawTurn>) {
    static TUNE: std::sync::OnceLock<(f64, f64)> = std::sync::OnceLock::new();
    let tune = TUNE.get_or_init(|| { let q = |n: &str, d: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d); (q("VISITS", 3400.0), q("ONE", 4.0)) });
    let v = net.eval(e, &r.s);
    for f in 0..2 {
        turns(e, &r.s, f, ts);
        if ts.len() < 2 { continue }
        let flat = 1.0 / ts.len() as f64;
        let lo: Vec<f64> = ts.iter().map(|t| v.logits[f][class_of(t)] as f64).collect();
        let hi = lo.iter().cloned().fold(f64::MIN, f64::max);
        let sum: f64 = lo.iter().map(|l| (l - hi).exp()).sum();
        let total: f64 = r.pol[f].iter().map(|n| *n as f64).sum();
        if total == 0.0 { continue }
        // (a share of 1 in 255 stands for anything from one visit up, so it is read as fewer than its size: ONE)
        let n = |i: usize| match r.pol[f][class_of(&ts[i])] { 1 => tune.1, k => k as f64 / total * tune.0 };
        let raw = |i: usize| (lo[i] - hi).exp() / sum;
        let (share, wide) = (|i: usize| 0.95 * raw(i) + 0.05 * flat, |i: usize| 0.75 * raw(i) + 0.25 * flat);
        let top = (0..ts.len()).max_by(|a, b| n(*a).total_cmp(&n(*b))).unwrap();
        let mut by = [0.0f64; CLASSES];
        for i in 0..ts.len() {
            if i == top || n(i) == 0.0 { by[class_of(&ts[i])] += n(i); continue }
            let gap = (share(top) - wide(top)) / (1.0 + n(top)) + wide(i) / (1.0 + n(i));
            by[class_of(&ts[i])] += if gap > 0.0 { (share(i) / gap - 1.0).clamp(0.0, n(i)) } else { n(i) };
        }
        let all: f64 = by.iter().filter(|q| **q >= 0.5).sum();
        for c in 0..CLASSES { r.pol[f][c] = if by[c] >= 0.5 { (by[c] / all * 255.0).round().max(1.0) as u8 } else { 0 }; }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    match a[0].as_str() {
        "init" => {
            let data = load(&e, &a[2]);
            let (h1, h2) = (a.get(4).map_or(128, |v| v.parse().unwrap()), a.get(5).map_or(64, |v| v.parse().unwrap()));
            let mut n = PvNet::blank(&a[1], h1, h2, 1);
            let mut share = vec![1e-4f64; CLASSES];
            for r in data.iter().step_by(7) {
                for f in 0..2 {
                    let sum: u32 = r.pol[f].iter().map(|v| *v as u32).sum();
                    if sum > 0 {
                        for c in 0..CLASSES {
                            share[c] += r.pol[f][c] as f64 / sum as f64;
                        }
                    }
                }
            }
            let all: f64 = share.iter().sum();
            let pb = n.layout().pb;
            for c in 0..CLASSES {
                n.w[pb + c] = (share[c] / all).ln() as f32;
            }
            n.save(std::path::Path::new(&a[3]), &serde_json::json!({"init": true})).unwrap();
        }
        "time" => {
            let (n, data, th) = (net(&a[2]), load(&e, &a[3]), a[4].parse::<usize>().unwrap());
            let data = &data[..data.len().min(60_000)];
            println!("net {}x{} in {}, {} positions, {} threads", n.h1, n.h2, n.n_in, data.len(), th);
            let views: Vec<[Inputs; 2]> = data.iter().take(20_000).map(|r| { let mut v = [Inputs::default(), Inputs::default()]; encode(&e, &r.s, 0, &mut v[0]); encode(&e, &r.s, 1, &mut v[1]); v }).collect();
            println!("inputs that are not zero, a view: {:.1}", views.iter().map(|v| (v[0].n + v[1].n) as f64 / 2.0).sum::<f64>() / views.len() as f64);
            // every part, run by all threads at once; ns a position is per thread
            let run = |name: &str, reps: usize, items: usize, f: &(dyn Fn(usize, &mut Pass, &mut Inputs, &mut Scratch, &mut Vec<f32>) + Sync)| {
                let mut best = f64::MAX;
                for _ in 0..3 {
                    let t = Instant::now();
                    std::thread::scope(|sc| {
                        for _ in 0..th {
                            sc.spawn(|| {
                                let (mut p, mut x, mut s, mut g) = (Pass::default(), Inputs::default(), Scratch::default(), vec![0.0f32; n.layout().len]);
                                for _ in 0..reps { for i in 0..items { f(i, &mut p, &mut x, &mut s, &mut g); } }
                            });
                        }
                    });
                    best = best.min(t.elapsed().as_secs_f64());
                }
                println!("{name:34} {:8.0} ns a position a thread, {:8.3} M positions/s in all", best * 1e9 / (reps * items) as f64, (th * reps * items) as f64 / best / 1e6);
            };
            let v = &views;
            run("encode, both views", 10, v.len(), &|i, _, x, _, _| { encode(&e, &data[i].s, 0, x); black_box(&x); encode(&e, &data[i].s, 1, x); black_box(&x); });
            run("hidden layers, both views", 10, v.len(), &|i, p, _, _, _| { n.hidden(&v[i][0], p); black_box(&p); n.hidden(&v[i][1], p); black_box(&p); });
            run("whole network, both views", 10, v.len(), &|i, p, _, _, _| { n.forward(&v[i][0], p); black_box(&p); n.forward(&v[i][1], p); black_box(&p); });
            run("engine tick", 10, v.len(), &|i, _, _, _, _| { let mut s = data[i].s; e.step(&mut s, &[RawTurn::IDLE; 2]); black_box(&s); });
            run("training, loss and slopes", 2, v.len(), &|i, _, _, sc, g| { black_box(loss_grad(&n, &e, &data[i], 0.5, 1.0, sc, Some(g))); });
        }
        "eval" => {
            let data = load(&e, &a[2]);
            for f in &a[3..] {
                let n = net(f);
                let (mut s, mut val, mut pol, mut pn, mut hit, mut dec, mut top) = (Scratch::default(), 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
                for r in &data {
                    let l = loss_grad(&n, &e, r, 0.5, 1.0, &mut s, None);
                    val += l.value as f64; pol += l.policy as f64; pn += l.policy_n as f64; top += l.top_hit as f64;
                    dec += l.decided as u8 as f64; hit += (l.decided && l.value_hit) as u8 as f64;
                }
                println!("{f}: value loss {:.4}, picks the winner {:.2}%, moves loss {:.4}, same first choice {:.2}%  ({} positions)", val / data.len() as f64, 100.0 * hit / dec, pol / pn, 100.0 * top / pn, data.len());
            }
        }
        "blind-check" => {
            // blind-check MAP FILES...: lessons of the isolation self-play (ownlog.rs: one side of one tick, the position as it believed it). The truth about a
            // fighter is in its OWN record of the same tick, so what the other side believed of it can be compared: a belief about hidden things that is
            // always right was copied from the truth. By ticks since last seen; also shots, pads, sight and the list of turns.
            use victris_engine::observe::can_see;
            use victris_engine::state::*;
            let g: Vec<ownlog::Game> = a[2..].iter().flat_map(|f| ownlog::Game::read_all(&std::fs::read(f).unwrap())).collect();
            let recs: usize = g.iter().map(|q| q.recs.len()).sum();
            let kinds: Vec<usize> = (0..4).map(|k| g.iter().flat_map(|q| &q.recs).filter(|r| r.kind == k).count()).collect();
            println!("{} games on {:?}, {recs} records: {} decided in sight, {} out of sight, {} from the store, {} without a turn; fighter 0 won {}, drew {}, lost {}; {:.0} ticks a game", g.len(), g.first().map(|q| q.map.clone()), kinds[1], kinds[2], kinds[3], kinds[0],
                g.iter().filter(|q| q.z > 0).count(), g.iter().filter(|q| q.z == 0).count(), g.iter().filter(|q| q.z < 0).count(), g.iter().map(|q| q.recs.last().map_or(0, |r| r.tick + 1) as f64).sum::<f64>() / g.len().max(1) as f64);
            assert!(g.iter().all(|q| q.map == a[1]), "another map's games");
            // [right, of] for tile, hp, step, dash, first attack's cooldown, state; by bin: in sight, hidden 1 to 2, 3 to 5, 6 to 15, 16 and more, never seen
            let mut t = [[[0usize; 2]; 7]; 6];
            let (mut pads, mut shots, mut blasts, mut own, mut off, mut sight, mut single, mut ghost, mut fresh, mut how) = ([[0usize; 2]; 2], [[0usize; 2]; 2], [[0usize; 2]; 2], [0usize; 2], [0usize; 2], [0usize; 2], 0usize, 0usize, [0usize; 2], [0usize; 8]);
            let mut ts = Vec::new();
            for q in &g {
                let mut by: std::collections::HashMap<(i32, u8), &ownlog::Rec> = Default::default();
                for r in &q.recs { if by.insert((r.tick, r.me), r).is_some() { println!("two records of one side at tick {}", r.tick); } }
                for r in &q.recs {
                    let (x, y) = (r.me as usize, 1 - r.me as usize);
                    // every share must be on offer
                    for c in 0..CLASSES { if r.pol[c] > 0 { off[1] += 1; off[0] += r.offer[c] as usize; } }
                    turns_full(&e, &r.s, x, &[None; 3], 2, &mut ts);
                    let Some(o) = by.get(&(r.tick, 1 - r.me)) else { single += 1; continue };
                    let (me, tr) = (&r.s.fighters[x], &o.s.fighters[y]);
                    let b = &r.s.fighters[y];
                    let sees = can_see(&e.rules, &e.map, me.pos, tr.pos);
                    let age = r.last_seen.map(|(k, _)| r.tick - k);
                    sight[1] += 1; sight[0] += (sees == (age == Some(0))) as usize;
                    let w = if sees { 0 } else { match age { None => 5, Some(k) if k <= 2 => 1, Some(k) if k <= 5 => 2, Some(k) if k <= 15 => 3, _ => 4 } };
                    let last = r.last_seen.map_or(false, |(_, p)| p == tr.pos);
                    for (i, ok) in [b.pos == tr.pos, last, b.hp == tr.hp, b.cd_move == tr.cd_move, b.cd_dash == tr.cd_dash, b.cd_attack == tr.cd_attack, b.state == tr.state].into_iter().enumerate() { t[w][i][1] += 1; t[w][i][0] += ok as usize; }
                    // the other's shots and blasts, from its own record: known here when in sight, and when not
                    for p in o.s.projectiles().iter().filter(|p| p.owner as usize == y) { let v = can_see(&e.rules, &e.map, me.pos, p.pos) as usize; shots[v][1] += 1; shots[v][0] += r.s.projectiles().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.exact_pos == p.exact_pos) as usize; }
                    for p in o.s.areas().iter().filter(|p| p.owner as usize == y) { let v = can_see(&e.rules, &e.map, me.pos, p.pos) as usize; blasts[v][1] += 1; blasts[v][0] += r.s.areas().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.explodes_tick == p.explodes_tick) as usize; }
                    // a shot out of sight that is known must have been known the tick before or have been in sight then: else it was copied from the truth
                    if r.tick > 0 { if let Some(b4) = by.get(&(r.tick - 1, r.me)) { for p in r.s.projectiles().iter().filter(|p| p.owner as usize == y && !can_see(&e.rules, &e.map, me.pos, p.pos)) {
                        // (off a wall it starts anew from there)
                        let knew = b4.s.projectiles().iter().any(|k| k.owner == p.owner && ((k.origin == p.origin && k.target == p.target) || (k.bounces_left == p.bounces_left + 1 && (k.pos[0] - p.origin[0]).abs().max((k.pos[1] - p.origin[1]).abs()) <= 2)));
                        fresh[1] += 1; fresh[0] += knew as usize;
                        if !knew {
                            let was = by.get(&(r.tick - 1, 1 - r.me)).unwrap();
                            let (from, foe) = (b4.s.fighters[x].pos, was.s.fighters[y].pos);
                            if std::env::var("SHOW").is_ok() && !(can_see(&e.rules, &e.map, me.pos, p.origin) || can_see(&e.rules, &e.map, from, p.origin)) && !sees && !can_see(&e.rules, &e.map, from, foe) {
                                let f = |v: &State, w: usize| v.projectiles().iter().filter(|k| k.owner as usize == w).map(|k| format!("[from {:?} to {:?} at {:?} exact {:?} gone {} of {} bounces {}]", k.origin, k.target, k.pos, k.exact_pos, k.traveled, k.max_travel, k.bounces_left)).collect::<Vec<_>>().join(" ");
                                println!("game {} tick {} side {x}: me {from:?} -> {:?}, shooter {foe:?} -> {:?}, last seen {:?}\n   believed before {}\n   believed now    {}\n   true before     {}\n   true now        {}\n   shot in sight now {} before {}", q.id, r.tick, me.pos, tr.pos, r.last_seen, f(&b4.s, y), f(&r.s, y), f(&was.s, y), f(&o.s, y), can_see(&e.rules, &e.map, me.pos, p.pos), was.s.projectiles().iter().any(|k| k.owner == p.owner && k.id == p.id && can_see(&e.rules, &e.map, from, k.pos)));
                            }
                            how[(can_see(&e.rules, &e.map, me.pos, p.origin) || can_see(&e.rules, &e.map, from, p.origin)) as usize | ((can_see(&e.rules, &e.map, from, foe) || sees) as usize) << 1 | (o.s.projectiles().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.target == p.target) as usize) << 2] += 1;
                        }
                    } } }
                    // a shot of the other's believed that the other has not fired
                    ghost += r.s.projectiles().iter().filter(|k| k.owner as usize == y && !o.s.projectiles().iter().any(|p| p.owner == k.owner && p.pos == k.pos)).count();
                    // the other must not know better than I do what I have on my own side
                    own[1] += 1; own[0] += (r.s.tick == o.s.tick && r.s.zone_radius == o.s.zone_radius) as usize;
                    // pads: one that I do not see and the other does tells the truth
                    for (k, d) in e.map.pads.iter().enumerate() {
                        let (a1, a2) = (can_see(&e.rules, &e.map, me.pos, d.pos), can_see(&e.rules, &e.map, tr.pos, d.pos));
                        if a2 { let v = a1 as usize; let left = |p: &Pad| if p.available { 0 } else { p.respawn_tick }; pads[v][1] += 1; pads[v][0] += (left(&r.s.pads[k]) == left(&o.s.pads[k])) as usize; }
                    }
                }
            }
            let pc = |q: [usize; 2]| if q[1] == 0 { "     -".into() } else { format!("{:5.1}%", 100.0 * q[0] as f64 / q[1] as f64) };
            println!("what a side believed of the opponent and is right:   records   tile  last-seen tile   hp   step cd  dash cd  attack cds  state");
            for (w, n) in ["in sight", "hidden 1 to 2 ticks", "hidden 3 to 5", "hidden 6 to 15", "hidden 16 and more", "never seen yet"].iter().enumerate() { println!("  {n:22} {:9}  {}  {}  {}  {}  {}  {}  {}", t[w][0][1], pc(t[w][0]), pc(t[w][1]), pc(t[w][2]), pc(t[w][3]), pc(t[w][4]), pc(t[w][5]), pc(t[w][6])); }
            println!("the opponent's shots known: in sight {} of {}, out of sight {} of {}; blasts: {} of {}, {} of {}; shots believed that were never fired: {ghost}", pc(shots[1]), shots[1][1], pc(shots[0]), shots[0][1], pc(blasts[1]), blasts[1][1], pc(blasts[0]), blasts[0][1]);
            println!("shots believed out of sight that the side already knew a tick earlier: {} of {}; the rest by 1 = fired from a tile in sight + 2 = the shooter in sight at the time or now + 4 = the shot is really there: {how:?}", pc(fresh), fresh[1]);
            println!("pads as the opponent sees them: when I see them too {} of {}, when I do not {} of {}", pc(pads[1]), pads[1][1], pc(pads[0]), pads[0][1]);
            println!("tick and zone the same on both sides {}; sight as the true tiles say {}; shares on kinds that were on offer {}; records without the other side's: {single}", pc(own), pc(sight), pc(off));
        }
        "blind-spread" => {
            // blind-spread MAP OUTDIR CHUNKS EPOCHS FILES...: as spread, for the isolation self-play's lessons (ownlog.rs). A record teaches the shares of its one side;
            // the other side has none. HOLD=N: one game in N is held out (64). ALL=FILE, MIX as in spread.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let mix = std::env::var("MIX").ok().map_or(0.5, |v| v.parse::<f32>().unwrap());
            let hold: u64 = std::env::var("HOLD").ok().map_or(64, |v| v.parse().unwrap());
            let all = std::env::var("ALL").ok();
            use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
            let [next, kept, held, games, taught, hidden, long] = [(); 7].map(|_| AtomicUsize::new(0));
            let (files, list) = (&a[5..], std::sync::Mutex::new(String::new()));
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let mut x = Inputs::default();
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let (mut buf, mut tbuf) = (vec![vec![Vec::new(); chunks]; epochs], Vec::new());
                let mut lay = |r: &Sample, me: usize, offer: &[bool; CLASSES], o: &mut Vec<u8>| {
                    for f in 0..2 {
                        encode(&e, &r.s, f, &mut x);
                        if x.n > PAD { long.fetch_add(1, Relaxed); x.n = PAD; }
                        for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                        for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                    }
                    for f in 0..2 { for c in 0..CLASSES { o.push((f == me && (offer[c] || r.pol[f][c] > 0)) as u8); } }
                    for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                    o.extend_from_slice(&value_target(r, mix).to_le_bytes());
                };
                for g in ownlog::Game::read_all(&std::fs::read(f).unwrap()) {
                    assert!(g.map == a[1], "a game on {}", g.map);
                    games.fetch_add(1, Relaxed);
                    for r in &g.recs { if r.pol.iter().any(|v| *v > 0) { taught.fetch_add(1, Relaxed); hidden.fetch_add((r.kind == ownlog::UNSEEN) as usize, Relaxed); } }
                    if all.is_some() { list.lock().unwrap().push_str(&format!("{} {}\n", g.recs.len(), g.z)); }
                    if g.id % hold == 0 || all.is_some() { for r in &g.recs { lay(&r.sample(g.z), r.me as usize, &r.offer, &mut tbuf); } held.fetch_add(g.recs.len(), Relaxed); continue }
                    kept.fetch_add(g.recs.len(), Relaxed);
                    for r in &g.recs {
                        let (l, base) = (r.sample(g.z), rng.below(imgs.len()));
                        for ep in 0..epochs {
                            let (k, c) = (imgs[(base + ep) % imgs.len()], rng.below(chunks));
                            if k == 0 { lay(&l, r.me as usize, &r.offer, &mut buf[ep][c]); continue }
                            let mut offer = [false; CLASSES];
                            for c in 0..CLASSES { offer[sym.class(k, c)] = r.offer[c]; }
                            lay(&sym.image(k, &l), r.me as usize, &offer, &mut buf[ep][c]);
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            if let Some(f) = &all { std::fs::write(f, list.lock().unwrap().as_str()).unwrap(); }
            println!("{} games, {} records taught, {} held out, {} files, {} views cut; shares in {}, {} of them decided out of sight", games.load(Relaxed), kept.load(Relaxed), held.load(Relaxed), files.len(), long.load(Relaxed), taught.load(Relaxed), hidden.load(Relaxed));
        }
        "own-old" => {
            // own-old MAP OLD.az OUT.az GAMES: for tests, AZG2 games with each side's belief worked out from what it saw (own::from_old)
            let (mut o, mut ts) = (Vec::new(), Vec::new());
            for g in GameLog::read_all(&std::fs::read(&a[2]).unwrap()).iter().take(a[4].parse().unwrap()) { own::from_old(&e, g, &mut ts).write(&mut o); }
            std::fs::write(&a[3], o).unwrap();
        }
        "own-check" => {
            // own-check MAP FILES...: does anything hidden reach the inputs (own::check)
            let g: Vec<own::Game> = a[2..].iter().flat_map(|f| own::Game::read_all(&std::fs::read(f).unwrap())).collect();
            own::check(&e, &g);
        }
        "own-spread" => {
            // own-spread MAP OUTDIR CHUNKS EPOCHS FILES...: as spread, for lessons in which each side is taught on what it believed (AZG3).
            // One game in 64 is held out (test.bin); ALL=FILE: every game, with a line a game in FILE (positions, result). MIX as in spread.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let mix = std::env::var("MIX").ok().map_or(0.5, |v| v.parse::<f32>().unwrap());
            let all = std::env::var("ALL").ok();
            use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
            let [next, kept, held, games, lost, taught, hidden] = [(); 7].map(|_| AtomicUsize::new(0));
            let (files, list) = (&a[5..], std::sync::Mutex::new(String::new()));
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let mut x = Inputs::default();
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let (mut buf, mut tbuf) = (vec![vec![Vec::new(); chunks]; epochs], Vec::new());
                for (gi, g) in own::Game::read_all(&std::fs::read(f).unwrap()).iter().enumerate() {
                    let Some(ls) = own::lessons(&e, g, mix) else { lost.fetch_add(1, Relaxed); continue };
                    games.fetch_add(1, Relaxed);
                    for (_, i, l) in &ls { for x in 0..2 { if l.pol[x].iter().any(|v| *v > 0) { taught.fetch_add(1, Relaxed); hidden.fetch_add((g.ticks[*i].side[x].unwrap().age > 0) as usize, Relaxed); } } }
                    if all.is_some() { list.lock().unwrap().push_str(&format!("{} {}\n", ls.len(), g.z)); }
                    if gi % 64 == 0 || all.is_some() { for (_, _, l) in &ls { l.lay(&e, PAD, &mut x, &mut tbuf); } held.fetch_add(ls.len(), Relaxed); continue }
                    kept.fetch_add(ls.len(), Relaxed);
                    for (_, _, l) in &ls {
                        let base = rng.below(imgs.len());
                        for ep in 0..epochs {
                            let (k, c) = (imgs[(base + ep) % imgs.len()], rng.below(chunks));
                            if k == 0 { l.lay(&e, PAD, &mut x, &mut buf[ep][c]) } else { l.image(&sym, k).lay(&e, PAD, &mut x, &mut buf[ep][c]) }
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            if let Some(f) = &all { std::fs::write(f, list.lock().unwrap().as_str()).unwrap(); }
            println!("{} games ({} did not replay), {} positions, {} held out, {} files; shares taught for {} sides, {} of them with the opponent out of sight", games.load(Relaxed), lost.load(Relaxed), kept.load(Relaxed), held.load(Relaxed), files.len(), taught.load(Relaxed), hidden.load(Relaxed));
        }
        "spread" => {
            // spread MAP OUTDIR CHUNKS EPOCHS FILES...: many files' positions spread at random over CHUNKS
            // files an epoch, each position in another image each epoch; one game in 64 is held out
            // (OUTDIR/test.bin). A record: 2 x (PAD u16 idx, PAD f16 val), 2 x 68 legal, 2 x 68 shares, target f32.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let (next, most, kept, held) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
            use std::sync::atomic::Ordering::Relaxed;
            let files = &a[5..];
            // REPAIR=TEACHER.json: the lessons hold plain visits of a search whose first move looked wider (even_root 0.25):
            // take out the visits a turn only got for that (see earned_again)
            let repair = std::env::var("REPAIR").ok().map(|p| PvNet::load(std::path::Path::new(&p)).expect("REPAIR"));
            // the score's target: MIX parts of the search's value and the rest the game's end (0.5). TD=L: instead, counting back from the
            // game's end, at each position 1-L parts of its search's value and L parts of what the next position got.
            // ALL=FILE: every game is held out (nothing to teach), with a line a game in FILE: positions, result (one file of lessons at a time)
            let env = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<f32>().ok());
            let (mix, td, all) = (env("MIX").unwrap_or(0.5), env("TD"), std::env::var("ALL").ok());
            let mix = if td.is_some() { 1.0 } else { mix };
            // HP=N: the record's last 4 bytes hold two f16 instead: the score's target, and 0.5 + the change of the hp difference over the
            // next N ticks / 60 (0 to 1)
            let ahead = env("HP").map(|n| n as usize);
            // CORNER=2: lessons played with the live shots (LIVE=1): shots past a corner and off one wall were on offer to their search, so they are listed
            // here too; one that got no visits stands at zero (without this the net is never taught to leave it)
            let corner = env("CORNER").map_or(0, |v| v as u8);
            let games = std::sync::Mutex::new(String::new());
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let (mut x, mut ts, mut ts2) = (Inputs::default(), Vec::new(), Vec::new());
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let mut buf: Vec<Vec<Vec<u8>>> = vec![vec![Vec::new(); chunks]; epochs];
                let mut tbuf = Vec::new();
                let mut lay = |r: &Sample, hp: f32, o: &mut Vec<u8>| {
                    for f in 0..2 {
                        encode(&e, &r.s, f, &mut x);
                        most.fetch_max(x.n, Relaxed);
                        assert!(x.n <= PAD, "{} inputs", x.n);
                        for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                        for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                    }
                    for f in 0..2 {
                        let mut legal = [0u8; CLASSES];
                        turns_full(&e, &r.s, f, &[None; 3], corner, &mut ts);
                        for t in &ts { legal[class_of(t)] = 1; }
                        for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                        o.extend_from_slice(&legal);
                    }
                    for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                    if ahead.is_some() { o.extend_from_slice(&half(value_target(r, mix)).to_le_bytes()); o.extend_from_slice(&half(hp).to_le_bytes()) } else { o.extend_from_slice(&value_target(r, mix).to_le_bytes()) }
                };
                for (gi, g) in GameLog::read_all(&std::fs::read(f).unwrap()).iter().enumerate() {
                    let mut v = Vec::new();
                    assert!(g.samples(&e, &mut v), "a game did not replay");
                    if let Some(net) = &repair { for r in v.iter_mut() { earned_again(&e, net, r, &mut ts2); } }
                    if let Some(l) = td { let mut to = v.last().map_or(0.0, |r| r.z as f32); for r in v.iter_mut().rev() { to = (1.0 - l) * (if r.has_q { r.q } else { to }) + l * to; (r.q, r.has_q) = (to, true); } }
                    // (the last move's own hits are not in the list of positions: whoever lost has no hp left)
                    let diff = |s: &victris_engine::state::State| (s.fighters[0].hp - s.fighters[1].hp) as f32;
                    let end = v.last().map_or(0.0, |r| match r.z { 0 => diff(&r.s), z if z > 0 => r.s.fighters[0].hp as f32, _ => -(r.s.fighters[1].hp as f32) });
                    let hp: Vec<f32> = (0..v.len()).map(|k| ahead.map_or(0.5, |n| (0.5 + (v.get(k + n).map_or(end, |r| diff(&r.s)) - diff(&v[k].s)) / 60.0).clamp(0.0, 1.0))).collect();
                    if all.is_some() { games.lock().unwrap().push_str(&format!("{} {}\n", v.len(), v.last().map_or(0, |r| r.z))); }
                    // KIND=FILE (with ALL): 4 i32 a position: tick, in sight, tiles apart, hp difference
                    if let (Some(_), Ok(f)) = (&all, std::env::var("KIND")) {
                        use std::io::Write;
                        let mut o = std::fs::OpenOptions::new().create(true).append(true).open(f).unwrap();
                        let mut b = Vec::new();
                        for r in &v {
                            let (p, q) = (r.s.fighters[0].pos, r.s.fighters[1].pos);
                            for m in [r.s.tick as i32, victris_engine::observe::can_see(&e.rules, &e.map, p, q) as i32, (p[0] as i32 - q[0] as i32).abs().max((p[1] as i32 - q[1] as i32).abs()), r.s.fighters[0].hp - r.s.fighters[1].hp] { b.extend_from_slice(&m.to_le_bytes()); }
                        }
                        o.write_all(&b).unwrap();
                    }
                    if gi % 64 == 0 || all.is_some() { for (r, h) in v.iter().zip(&hp) { lay(r, *h, &mut tbuf); } held.fetch_add(v.len(), Relaxed); continue; }
                    kept.fetch_add(v.len(), Relaxed);
                    for (r, h) in v.iter().zip(&hp) {
                        let base = rng.below(imgs.len());
                        for ep in 0..epochs {
                            let k = imgs[(base + ep) % imgs.len()];
                            let c = rng.below(chunks);
                            if k == 0 { lay(r, *h, &mut buf[ep][c]) } else { lay(&sym.image(k, r), *h, &mut buf[ep][c]) }
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            if let Some(f) = &all { std::fs::write(f, games.lock().unwrap().as_str()).unwrap(); }
            println!("{} positions, {} held out, {} images, at most {} inputs a view, {} files", kept.load(Relaxed), held.load(Relaxed), imgs.len(), most.load(Relaxed), files.len());
        }
        "after" => {
            // after MAP ANSWERS.jsonl OUT MOST: for grading a network's score. Solved positions with the 1 and 2 hp lists: every turn
            // of a side (up to MOST good and MOST bad ones) played against the other side's exact mix, and what stands a tick later.
            // Good: on a 2 hp list; bad: surely gives up more than 2 hp. OUT.bin: a record a position after (2 x (PAD u16, PAD f16));
            // OUT.meta: 8 i32 a record: solved position, side, turn, good, the other turn's part x 1e6, hp difference (side's view)
            // before and after, result (side's view, 9: goes on); OUT.txt: game, tick, side, worth, sight a solved position
            use std::io::Write;
            use victris_engine::turn::{AttackIn, DirIn, TargetIn};
            let most: usize = a[4].parse().unwrap();
            let turn = |v: &serde_json::Value| {
                let d = |v: &serde_json::Value| v.as_str().and_then(|n| victris_engine::geom::DIR_NAMES.iter().position(|q| *q == n)).map_or(DirIn::None, |i| DirIn::Dir(i as u8));
                let attack = v[2].as_str().map_or(AttackIn::None, |n| AttackIn::Named {
                    attack: e.rules.attacks.iter().position(|q| q.name == n).expect("an attack the rules do not have") as u8,
                    target: v[3].as_array().map_or(TargetIn::Missing, |p| TargetIn::Tile([p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32])) });
                RawTurn { mv: d(&v[0]), dash: d(&v[1]), attack, ..RawTurn::IDLE }
            };
            let mut bin = std::io::BufWriter::new(std::fs::File::create(format!("{}.bin", a[3])).unwrap());
            let mut meta = std::io::BufWriter::new(std::fs::File::create(format!("{}.meta", a[3])).unwrap());
            let mut txt = std::io::BufWriter::new(std::fs::File::create(format!("{}.txt", a[3])).unwrap());
            let mut rng = victris_engine::pvsearch::Rng::new(77);
            // IMAGES=1: each side once in every mirror image (for teaching), each a solved position of its own in the files
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| *k == 0 || sym.ok[*k] && std::env::var("IMAGES").is_ok()).collect();
            let (mut x, mut id, mut rows) = (Inputs::default(), 0i32, 0usize);
            for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let w = &v["answers"]["5"];
                if !w["worth"].is_number() { continue }
                let me = v["us"].as_u64().unwrap() as usize;
                let s = state_of(&e, &v["state"]);
                for (f, own, other) in [(me, "us", "them"), (1 - me, "them", "us")] {
                    let (t, o) = (v[format!("turns_{own}")].as_array().unwrap(), v[format!("turns_{other}")].as_array().unwrap());
                    let mut fine = vec![false; t.len()];
                    let mut known = false;
                    let mut every = false;
                    for k in ["within", "gives"] {
                        let q = &w[format!("{k}_{own}")]["2"];
                        if q == "all" { every = true }
                        if let Some(q) = q.as_array() { known = true; for i in q { fine[i.as_u64().unwrap() as usize] = true } }
                    }
                    let n = fine.iter().filter(|q| **q).count();
                    if every || !known || n == 0 || n == t.len() { continue }
                    let mix: Vec<(RawTurn, f64)> = w[other].as_array().unwrap().iter().map(|q| (if let Some(i) = q[0].as_u64() { turn(&o[i as usize]) } else { turn(&q[0]) }, q[1].as_f64().unwrap())).filter(|q| q.1 > 0.02).collect();
                    let sum: f64 = mix.iter().map(|q| q.1).sum();
                    let diff = |s: &victris_engine::state::State| if f == 0 { s.fighters[0].hp - s.fighters[1].hp } else { s.fighters[1].hp - s.fighters[0].hp };
                    let few = [true, false].map(|good| {
                        let mut some: Vec<usize> = (0..t.len()).filter(|i| fine[*i] == good).collect();
                        while some.len() > most { let k = rng.below(some.len()); some.swap_remove(k); }
                        some
                    });
                    for &img in &imgs { for good in [true, false] {
                        for &i in &few[!good as usize] {
                            let mine = turn(&t[i]);
                            for (theirs, p) in &mix {
                                let mut q = s;
                                e.step(&mut q, &if f == 0 { [mine, *theirs] } else { [*theirs, mine] });
                                let end = victris_engine::pvsearch::outcome(&q).map_or(9, |r| if f == 0 { r as i32 } else { -r as i32 });
                                if img > 0 { q = sym.image(img, &Sample { s: q, pol: [[0; CLASSES]; 2], q: 0.0, has_q: false, z: 0, known: None }).s }
                                for g in 0..2 {
                                    encode(&e, &q, g, &mut x);
                                    for k in 0..PAD { bin.write_all(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()).unwrap(); }
                                    for k in 0..PAD { bin.write_all(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()).unwrap(); }
                                }
                                for m in [id, f as i32, i as i32, good as i32, (p / sum * 1e6) as i32, diff(&s), diff(&q), end] { meta.write_all(&m.to_le_bytes()).unwrap(); }
                                rows += 1;
                            }
                        }
                    }
                    let worth = w["worth"].as_f64().unwrap() * if own == "us" { 1.0 } else { -1.0 };
                    writeln!(txt, "{} {} {f} {worth} {}", v["game"].as_str().unwrap(), v["tick"], v["sight"]).unwrap();
                    id += 1;
                    }
                }
            }
            println!("{id} sides with good and bad turns, {rows} positions after");
        }
        "chance" => {
            // chance MAP TEACHER.json POSITIONS THREADS LINES[,LINES] OUT NETS FILES...: positions of the held-out games searched from
            // nothing in two mirror images, as the lessons search (even_root 0.25, earned visits), and each network's own shares:
            // a json line a side (src/chance.py reads it). The search has no chance in it; a mirrored position is the same
            // question put another way, so what differs between two images is what the lessons cannot teach.
            use victris_engine::pvsearch::{PvConfig, Search};
            let net = PvNet::load(std::path::Path::new(&a[2])).expect("teacher");
            let (want, threads): (usize, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap());
            let lines: Vec<u32> = a[5].split(',').map(|v| v.parse().unwrap()).collect();
            let nets: Vec<PvNet> = a[7].split(',').map(|p| PvNet::load(std::path::Path::new(p)).expect("network")).collect();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let mut all: Vec<Sample> = Vec::new();
            for f in &a[8..] { for (gi, g) in GameLog::read_all(&std::fs::read(f).unwrap()).iter().enumerate() { if gi % 64 == 0 {
                let mut v = Vec::new(); assert!(g.samples(&e, &mut v), "a game did not replay"); all.extend(v);
            } } }
            let mut rng = victris_engine::pvsearch::Rng::new(4711);
            let mut ts = Vec::new();
            let mut pick: Vec<Sample> = Vec::new();
            while pick.len() < want { let r = all.swap_remove(rng.below(all.len())); if (0..2).any(|f| { turns(&e, &r.s, f, &mut ts); ts.len() > 1 }) { pick.push(r) } }
            let out = std::sync::Mutex::new(std::fs::File::create(&a[6]).unwrap());
            let next = std::sync::atomic::AtomicUsize::new(0);
            let t0 = Instant::now();
            std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| { let mut ts = Vec::new(); loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(r) = pick.get(i) else { break };
                let (one, two) = (imgs[i % imgs.len()], imgs[(i + 1) % imgs.len()]);
                // [image][lines][side] = shares by kind, turned back; and the search's value
                let mut got = Vec::new();
                for k in [one, two] {
                    let m = if k == 0 { None } else { Some(sym.image(k, r)) };
                    let s = m.as_ref().map_or(&r.s, |m| &m.s);
                    let mut q = Search::new(&e, &net, PvConfig { even_root: 0.25, max_nodes: *lines.last().unwrap() as usize * 5 / 2, ..PvConfig::default() });
                    let (mut done, mut at) = (0, Vec::new());
                    for l in &lines {
                        q.iterate(s, l - done);
                        done = *l;
                        let w = q.root_earned();
                        let by = [0, 1].map(|f| { let mut v = vec![0f64; CLASSES]; for (t, n) in &w[f] { v[sym.class(k, class_of(t))] += *n as f64 } let sum: f64 = v.iter().sum(); v.iter().map(|q| (q / sum.max(1e-9) * 1e5).round() / 1e5).collect::<Vec<_>>() });
                        at.push((by, q.value()));
                    }
                    got.push(at);
                }
                for f in 0..2 {
                    turns(&e, &r.s, f, &mut ts);
                    if ts.len() < 2 { continue }
                    let own: Vec<Vec<f64>> = nets.iter().map(|n| { let v = n.eval(&e, &r.s); let hi = ts.iter().map(|t| v.logits[f][class_of(t)]).fold(f32::MIN, f32::max); let mut o = vec![0f64; CLASSES]; for t in &ts { o[class_of(t)] = ((v.logits[f][class_of(t)] - hi) as f64).exp() } let z: f64 = o.iter().sum(); o.iter().map(|q| (q / z * 1e5).round() / 1e5).collect() }).collect();
                    let tot: f64 = r.pol[f].iter().map(|q| *q as f64).sum();
                    let row = serde_json::json!({"i": i, "f": f, "lesson": r.pol[f].iter().map(|q| *q as f64 / tot.max(1.0)).collect::<Vec<_>>(), "own": own, "a": got[0].iter().map(|q| &q.0[f]).collect::<Vec<_>>(), "b": got[1].iter().map(|q| &q.0[f]).collect::<Vec<_>>(), "va": got[0].iter().map(|q| q.1).collect::<Vec<_>>(), "vb": got[1].iter().map(|q| q.1).collect::<Vec<_>>()});
                    writeln!(out.lock().unwrap(), "{row}").unwrap();
                }
            } }); });
            println!("{} positions in {:.0} s", pick.len(), t0.elapsed().as_secs_f64());
        }
        "known" => {
            // known MAP SOLVED.jsonl GAMESDIR THREADS LINES[,LINES] NET...: how often a search with the live settings plays a turn the
            // solver calls as good as the best, on the sides of the held-out games where some turns are and some are not
            use victris_engine::pvsearch::{PvConfig, Search};
            let e = Engine::shipped(&a[1]);
            let games = &a[3];
            let threads: usize = a[4].parse().unwrap();
            let lines: Vec<u32> = a[5].split(',').map(|v| v.parse().unwrap()).collect();
            let nets: Vec<PvNet> = a[6..].iter().map(|p| PvNet::load(std::path::Path::new(p)).expect("network")).collect();
            let key = |v: &serde_json::Value| -> String {
                let d = |k: &str| v[k].as_str().and_then(|n| victris_engine::geom::DIR_NAMES.iter().position(|q| *q == n)).map_or(victris_engine::turn::DirIn::None, |i| victris_engine::turn::DirIn::Dir(i as u8));
                let attack = v["attack"]["name"].as_str().map_or(victris_engine::turn::AttackIn::None, |n| victris_engine::turn::AttackIn::Named {
                    attack: e.rules.attacks.iter().position(|q| q.name == n).expect("an attack the rules do not have") as u8,
                    target: v["attack"]["target"].as_array().map_or(victris_engine::turn::TargetIn::Missing, |p| victris_engine::turn::TargetIn::Tile([p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32])) });
                format!("{:?}", RawTurn { mv: d("move"), dash: d("dash"), attack, ..RawTurn::IDLE })
            };
            let of = |t: &RawTurn| format!("{t:?}");
            struct Case { s: victris_engine::State, seat: usize, good: std::collections::HashSet<String>, list: std::collections::HashSet<String>, sight: bool, game: String }
            let mut cases = Vec::new();
            let mut twice = std::collections::HashSet::new();
            for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                if out % 5 != 0 && std::env::var("ALL").is_err() || !twice.insert((g.to_string(), t)) { continue }
                let best = v["rows"].as_array().unwrap().last().unwrap();
                for (seat, tk, lk) in [(me, "our_ties", "our_list"), (1 - me, "their_ties", "their_list")] {
                    let Some(good) = best[tk].as_array().filter(|q| !q.is_empty()) else { continue };
                    let list: std::collections::HashSet<String> = best[lk].as_array().unwrap().iter().map(|q| key(q)).collect();
                    let good: std::collections::HashSet<String> = good.iter().map(|q| key(q)).collect();
                    if good.len() >= list.len() { continue }
                    let s = if v["state"].is_object() { state_of(&e, &v["state"]) } else {
                        let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                        let mut s = r.engine.new_match(r.seed);
                        for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                        s
                    };
                    cases.push(Case { s, seat, good, list, sight: v["sight"] == true, game: g.to_string() });
                }
            }
            println!("{} sides", cases.len());
            // OUT=FILE: a line for every side, network and number of lines as soon as it is searched (src/knownsum.py reads it)
            let rows = std::env::var("OUT").ok().map(|p| std::sync::Mutex::new(std::fs::File::create(p).unwrap()));
            let next = std::sync::atomic::AtomicUsize::new(0);
            // [case][net][lines] = (share of visits on good turns, on turns not on the solver's list, first choice: 1 good, 0 not, -1 not on the list)
            let got = std::sync::Mutex::new(vec![vec![vec![(0f64, 0f64, 0i8); lines.len()]; nets.len()]; cases.len()]);
            std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(c) = cases.get(k) else { break };
                for (n, net) in nets.iter().enumerate() { 
                    let wall = a[1] != "arena-21";
                    let mut q = Search::new(&e, net, PvConfig { corner: [wall as u8 * 2; 2], lead_at: wall as u32 * 256, ..PvConfig::default() });
                    let mut done = 0;
                    for (j, l) in lines.iter().enumerate() {
                        q.iterate(&c.s, l - done);
                        done = *l;
                        let r = &q.root()[c.seat];
                        let all: f64 = r.iter().map(|q| q.1 as f64).sum();
                        let (mut good, mut off) = (0.0, 0.0);
                        for q in r { let t = of(&q.0); if c.good.contains(&t) { good += q.1 as f64 } else if !c.list.contains(&t) { off += q.1 as f64 } }
                        let top = of(&r.iter().max_by_key(|q| q.1).unwrap().0);
                        let first = if c.good.contains(&top) { 1 } else if c.list.contains(&top) { 0 } else { -1 };
                        if let Some(f) = &rows { use std::io::Write; writeln!(f.lock().unwrap(), "{{\"side\":\"{} {} {}\",\"sight\":{},\"net\":\"{}\",\"lines\":{l},\"good\":{:.4},\"off\":{:.4},\"first\":{first}}}", c.game, c.s.tick, c.seat, c.sight, a[6 + n].rsplit('/').next().unwrap(), good / all, off / all).unwrap(); }
                        got.lock().unwrap()[k][n][j] = (good / all, off / all, if c.good.contains(&top) { 1 } else if c.list.contains(&top) { 0 } else { -1 });
                    }
                }
            }); });
            let got = got.into_inner().unwrap();
            for sight in [true, false] {
                let ks: Vec<usize> = (0..cases.len()).filter(|k| cases[*k].sight == sight).collect();
                println!("{}: {} sides of {} games", if sight { "in sight" } else { "out of sight" }, ks.len(), ks.iter().map(|k| &cases[*k].game).collect::<std::collections::HashSet<_>>().len());
                for (j, l) in lines.iter().enumerate() { for n in 0..nets.len() {
                    let m = ks.len().max(1) as f64;
                    let good = ks.iter().map(|k| got[*k][n][j].0).sum::<f64>() / m;
                    let off = ks.iter().map(|k| got[*k][n][j].1).sum::<f64>() / m;
                    let c = |w: i8| ks.iter().filter(|k| got[**k][n][j].2 == w).count();
                    // against the first network, paired by side
                    let d: Vec<f64> = ks.iter().map(|k| got[*k][n][j].0 - got[*k][0][j].0).collect();
                    let dm = d.iter().sum::<f64>() / m;
                    let sd = (d.iter().map(|q| (q - dm) * (q - dm)).sum::<f64>() / (m - 1.0).max(1.0) / m).sqrt();
                    println!("  {l:>7} lines, {}: {:.1}% of its lines on good turns, {:.1}% on turns not on the solver's list; first choice good {}, not {}, not on the list {}; good share less the first network's {:+.1} +- {:.1} points", a[6 + n], 100.0 * good, 100.0 * off, c(1), c(0), c(-1), 100.0 * dm, 196.0 * sd);
                } }
            }
        }
        "exact" => {
            // exact MAP PRICED.jsonl GAMESDIR OUTDIR NET LINES MIN KEEP: lessons from positions solved exactly and priced
            // (exact3). Our side's moves only: KEEP parts of the search's own shares (network NET at LINES lines) and
            // the rest the exact answer's; the score is not taught (target NaN), and neither is the other fighter.
            // Only positions where the search's first choice gives up MIN hp or more, and where the exact answer
            // is not mostly the same turn kinds already. One game in five, by its name, goes to held.bin instead.
            use victris_engine::turn::{AttackIn, DirIn};
            let (games, dir, name) = (&a[3], &a[4], &a[5]);
            let (lines, min, keep): (u64, f64, f64) = (a[6].parse().unwrap(), a[7].parse().unwrap(), a[8].parse().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let turn = |v: &serde_json::Value| {
                let d = |k: &str| v[k].as_str().and_then(|n| victris_engine::geom::DIR_NAMES.iter().position(|q| *q == n)).map_or(DirIn::None, |i| DirIn::Dir(i as u8));
                let attack = v["attack"]["name"].as_str().map_or(AttackIn::None, |n| AttackIn::Named {
                    attack: e.rules.attacks.iter().position(|q| q.name == n).expect("an attack the rules do not have") as u8,
                    target: v["attack"]["target"].as_array().map_or(victris_engine::turn::TargetIn::Missing, |p| victris_engine::turn::TargetIn::Tile([p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32])) });
                RawTurn { mv: d("move"), dash: d("dash"), attack, ..RawTurn::IDLE }
            };
            let class = |v: &serde_json::Value| class_of(&turn(v));
            let shares = |v: &serde_json::Value| {
                let mut o = [0f64; CLASSES];
                for q in v.as_array().unwrap() { o[class(&q[0])] += q[1].as_f64().unwrap(); }
                let all: f64 = o.iter().sum();
                o.map(|q| q / all)
            };
            let (mut x, mut ts) = (Inputs::default(), Vec::new());
            let mut lay = |r: &Sample, me: usize, o: &mut Vec<u8>| {
                for f in 0..2 {
                    encode(&e, &r.s, f, &mut x);
                    assert!(x.n <= PAD, "{} inputs", x.n);
                    for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                    for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                }
                for f in 0..2 {
                    let mut legal = [0u8; CLASSES];
                    turns(&e, &r.s, f, &mut ts);
                    for t in &ts { legal[class_of(t)] = 1; }
                    for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                    o.extend_from_slice(&legal);
                }
                assert!(name == "-" || r.pol[1 - me].iter().all(|q| *q == 0));
                for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                o.extend_from_slice(&f32::NAN.to_le_bytes());
            };
            let (mut teach, mut held, mut list) = (Vec::new(), Vec::new(), String::new());
            let mut n = [0usize; 6]; // priced, not costly, same kinds, taught, held out, answers our search does not have on its list
            let (mut frosty, nofrost) = (0usize, std::env::var("NOFROST").is_ok_and(|v| v != "0"));
            // NOFROST=N above 1: neither side able to throw one within N - 1 ticks (2: not now)
            let wait = std::env::var("NOFROST").ok().and_then(|v| v.parse::<i32>().ok()).map_or(0, |v| (v - 1).max(0));
            let mut frosts = Vec::new();
            let mut twice = std::collections::HashSet::new();
            let prior = std::env::var("PRIOR").ok().map(|p| PvNet::load(std::path::Path::new(&p)).expect("PRIOR"));
            let loose = std::env::var("LOOSE").is_ok_and(|v| v == "1");
            let least = std::env::var("OFF").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let mut shares_to = std::env::var("SHARES").ok().map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
            let (mut tied, mut own_good) = ([0usize; 4], Vec::<f64>::new());
            let mut seen = [[0usize; 3]; 2]; // of the costly ones, hidden and in sight: better choosing helps, (unused), the list is at fault
            for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let rows = v["rows"].as_array().unwrap();
                if name == "-" {
                    // NET "-": a solver's own answers (grow3's rows, not priced): both sides' exact mixes, wherever 95% of
                    // the side's mix is on the list the live search has (round corners and off one wall too)
                    let Some(best) = rows.iter().rfind(|r| r["ours"].is_array() && r["d"].as_i64() >= Some(5)) else { continue };
                    let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                    if !twice.insert((g.to_string(), t)) { continue }
                    n[0] += 1;
                    // (a full state in the row needs no game; CHECK=1 compares it with the one the game gives)
                    let given = v["state"].is_object().then(|| state_of(&e, &v["state"]));
                    let s = if given.is_none() || std::env::var("CHECK").is_ok() {
                        let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                        let mut s = r.engine.new_match(r.seed);
                        for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                        if let Some(q) = &given { assert_eq!(format!("{q:?}"), format!("{s:?}"), "{g} tick {t}") }
                        s
                    } else { given.unwrap() };
                    assert_eq!([s.tick as i64, s.fighters[me].hp as i64, s.fighters[1 - me].hp as i64], [t as i64, v["hp"][0].as_i64().unwrap(), v["hp"][1].as_i64().unwrap()]);
                    let mut pol = [[0u8; CLASSES]; 2];
                    for (f, k, tk) in [(me, "ours", "our_ties"), (1 - me, "theirs", "their_ties")] {
                        let mut have = Vec::new();
                        turns_full(&e, &s, f, &[None; 3], 2, &mut have);
                        // PRIOR=NET: where turns are as good as each other, this network's own shares over the kinds that hold
                        // one of them; nothing where every turn is as good
                        if let Some(own) = &prior {
                            let t = &best[tk];
                            // (ties not worked out: a real mix is taught as it is, a single turn may only be the first of many)
                            if t.is_null() && best[k].as_array().unwrap().len() < 2 { tied[0] += 1; continue }
                            if t == "all" { tied[1] += 1; continue }
                            let none = Vec::new();
                            let t = t.as_array().unwrap_or(&none);
                            if !t.is_empty() {
                                let (mut fine, mut legal) = ([false; CLASSES], [false; CLASSES]);
                                for q in &have { legal[class_of(q)] = true }
                                let held: std::collections::HashSet<_> = have.iter().map(|q| format!("{q:?}")).collect();
                                for q in t { let q = turn(q); if if loose { legal[class_of(&q)] } else { held.contains(&format!("{q:?}")) } { fine[class_of(&q)] = true } }
                                if !fine.iter().any(|q| *q) { n[5] += 1; continue }
                                let mut x = Inputs::default();
                                let mut p = Pass::default();
                                encode(&e, &s, f, &mut x);
                                own.forward(&x, &mut p);
                                let top = (0..CLASSES).filter(|c| legal[*c]).map(|c| p.logits[c]).fold(f32::MIN, f32::max);
                                let w: Vec<f64> = (0..CLASSES).map(|c| if legal[c] { ((p.logits[c] - top) as f64).exp() } else { 0.0 }).collect();
                                let good: f64 = (0..CLASSES).filter(|c| fine[*c]).map(|c| w[c]).sum();
                                own_good.push(good / w.iter().sum::<f64>());
                                // OFF=W: only where the network puts at least W of its weight outside the good kinds (SHARES=FILE: that weight, a line a side)
                                let off = 1.0 - good / w.iter().sum::<f64>();
                                if let Some(o) = &mut shares_to { use std::io::Write; writeln!(o, "{g} {} {} {off:.3}", v["t"], if f == me { "us" } else { "them" }).unwrap(); }
                                if off < least { n[2] += 1; continue }
                                for c in 0..CLASSES { if fine[c] { pol[f][c] = (255.0 * w[c] / good.max(1e-12)).round() as u8 } }
                                tied[2] += 1;
                                n[1] += 1;
                                continue;
                            }
                            tied[3] += 1;
                        }
                        let mix = best[k].as_array().unwrap();
                        // LOOSE=1: enough that our list has a turn of the same kind (the solver keeps one of many shots that do the
                        // same, often not the one on our list, and the network only tells kinds apart)
                        let on: f64 = mix.iter().filter(|q| if loose { let c = class_of(&turn(&q[0])); have.iter().any(|h| class_of(h) == c) } else { have.contains(&turn(&q[0])) }).map(|q| q[1].as_f64().unwrap()).sum();
                        if on < 0.95 { n[5] += 1; continue }
                        pol[f] = shares(&best[k]).map(|q| (255.0 * q).round() as u8);
                        n[1] += 1;
                    }
                    if pol.iter().flatten().all(|q| *q == 0) { continue }
                    let one = Sample { s, pol, q: 0.0, has_q: false, z: 0, known: None };
                    let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                    let hold = out % 5 == 0;
                    n[if hold { 4 } else { 3 }] += 1;
                    for &k in &imgs {
                        let w = if hold { &mut held } else { &mut teach };
                        if k == 0 { lay(&one, me, w) } else { lay(&sym.image(k, &one), me, w) }
                    }
                    continue;
                }
                let Some(p) = rows.iter().find(|r| !r["nets"].is_null()) else { continue };
                let Some(best) = rows.iter().rfind(|r| r["ours"].is_array()) else { continue };
                let Some(q) = p["nets"].as_array().unwrap().iter().find(|q| q["net"] == name.as_str() && q["lines"] == lines) else { continue };
                n[0] += 1;
                if q["top_loss"].as_f64().is_none_or(|l| l < min) { n[1] += 1; continue }
                let _ = &best;
                // the best mix of the turns our own search has on its list (`within`), and nothing where the list itself costs MIN or more
                let Some(l) = q["list_loss"].as_f64() else { n[5] += 1; continue };
                let (want, had) = (shares(&q["list_mix"]), shares(&q["mix"]));
                let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                let mut s = r.engine.new_match(r.seed);
                for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                assert_eq!(s.tick, t);
                let left = q["top_loss"].as_f64().unwrap() - l; // what choosing better from the list would save
                seen[(p["sight"] == true) as usize][if left >= min { 0 } else { 2 }] += 1;
                if left < min { n[5] += 1; continue }
                // NOFROST=1: only where the solved ticks can hold the whole truth of a frost burst (6 ticks from throw to
                // blast): none in the air that goes off after them, and neither side able to throw one within them
                let ticks = best["d"].as_i64().unwrap() as i32;
                let frost = e.rules.attacks.iter().position(|q| matches!(q.kind, victris_engine::rules::AttackKind::Area { .. })).unwrap();
                let icy = s.areas[..s.n_areas as usize].iter().any(|q| q.explodes_tick > s.tick + ticks) || s.fighters.iter().any(|f| f.cd_attack[frost] < if wait == 0 { ticks } else { wait });
                frosts.push((s.n_areas > 0, s.fighters[me].cd_attack[frost], s.fighters[1 - me].cd_attack[frost]));
                frosty += icy as usize;
                if icy && nofrost { continue }
                if (0..CLASSES).map(|c| want[c].min(had[c])).sum::<f64>() > 0.8 { n[2] += 1; continue }
                assert_eq!([s.fighters[me].hp as i64, s.fighters[1 - me].hp as i64], [v["hp"][0].as_i64().unwrap(), v["hp"][1].as_i64().unwrap()], "{g} {t}: not the position that was solved");
                let mut pol = [[0u8; CLASSES]; 2];
                for c in 0..CLASSES { pol[me][c] = (255.0 * ((1.0 - keep) * want[c] + keep * had[c])).round() as u8; }
                let one = Sample { s, pol, q: 0.0, has_q: false, z: 0, known: None };
                let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                let hold = out % 5 == 0;
                n[if hold { 4 } else { 3 }] += 1;
                list += &format!("{} {g} {t} {:.2} {}\n", if hold { "held" } else { "teach" }, q["top_loss"].as_f64().unwrap(), if p["sight"] == true { "in" } else { "out" });
                for &k in &imgs {
                    let w = if hold { &mut held } else { &mut teach };
                    if k == 0 { lay(&one, me, w) } else { lay(&sym.image(k, &one), me, w) }
                }
            }
            std::fs::write(format!("{dir}/teach.bin"), &teach).unwrap();
            std::fs::write(format!("{dir}/held.bin"), &held).unwrap();
            std::fs::write(format!("{dir}/list.txt"), &list).unwrap();
            if name == "-" {
                if prior.is_some() {
                    println!("sides: a single turn with no ties worked out, left out {}, every turn as good {}, some as good {}, only a mix {}; the network's own share on the good kinds {:.3} on average, under 0.5 on {}", tied[0], tied[1], tied[2], tied[3], own_good.iter().sum::<f64>() / own_good.len().max(1) as f64, own_good.iter().filter(|q| **q < 0.5).count());
                }
                println!("{} positions solved: {} sides' mixes on our list, {} not; {} positions to teach, {} held out, {} images each", n[0], n[1], n[5], n[3], n[4], imgs.len());
                return;
            }
            println!("{} priced: {} give up under {min} hp, {} the same turn kinds already; {} cost what they do because of the list of turns; {} to teach, {} held out, {} images each", n[0], n[1], n[2], n[5], n[3], n[4], imgs.len());
            println!("  of {}: blast in the air {}, we could throw now {}, they could {}, neither {}, neither and no blast {}", frosts.len(), frosts.iter().filter(|q| q.0).count(), frosts.iter().filter(|q| q.1 == 0).count(), frosts.iter().filter(|q| q.2 == 0).count(),
                frosts.iter().filter(|q| q.1 > 0 && q.2 > 0).count(), frosts.iter().filter(|q| !q.0 && q.1 > 0 && q.2 > 0).count());
            println!("  a frost burst could matter in {frosty} of those that better choosing helps{}", if nofrost { ", all left out" } else { "" });
            for (k, w) in ["out of sight", "in sight"].iter().enumerate() { println!("  costly, {w}: {} could be avoided by choosing better, {} are due to the list of turns", seen[k][0], seen[k][2]); }
        }
        "dump" => {
            let mut data = load(&e, &a[2]);
            if a.get(4).is_some_and(|v| v == "mirror") {
                // every position in each image the map allows, image by image
                let sym = Sym::of(&e);
                let n = data.len();
                for k in 1..4 { if sym.ok[k] { for i in 0..n { let r = sym.image(k, &data[i]); data.push(r); } } }
                println!("{} images", data.len() / n);
            }
            let mut o = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
            let (mut x, mut ts, mut most) = (Inputs::default(), Vec::new(), 0);
            o.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
            // a record: 2 x (PAD u16 idx, PAD f32 val), 2 x 68 legal, 2 x 68 shares, target f32
            for r in &data {
                for f in 0..2 {
                    encode(&e, &r.s, f, &mut x);
                    most = most.max(x.n);
                    assert!(x.n <= PAD, "{} inputs", x.n);
                    for k in 0..PAD { o.write_all(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()).unwrap(); }
                    for k in 0..PAD { o.write_all(&(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()).unwrap(); }
                }
                for f in 0..2 {
                    let mut legal = [0u8; CLASSES];
                    turns(&e, &r.s, f, &mut ts);
                    for t in &ts { legal[class_of(t)] = 1; }
                    for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                    o.write_all(&legal).unwrap();
                }
                for f in 0..2 { o.write_all(&r.pol[f]).unwrap(); }
                o.write_all(&value_target(r, 0.5).to_le_bytes()).unwrap();
            }
            println!("{} positions written, most inputs in a view {most}", data.len());
        }
        _ => panic!("what?"),
    }
}

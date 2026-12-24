//! ownplay: self-play lessons in which each bot is played in isolation.
//!
//! One network plays itself. Each fighter decides with the live search from its own tracker, which
//! is fed only what the ladder would tell that fighter: its own state, the tiles it can see, and
//! the events it is told of. No hand-written rule decides anything: on a tick with the opponent
//! out of sight the search looks over its guesses, before the first sight and however long it has
//! been. The lesson is that fighter's believed position, shares and value (`ownlog`).
//!
//!   ownplay MAP ROOT WORKER THREADS                 play until ROOT/STOP is there
//!   ownplay MAP ROOT WORKER THREADS --games N --first ID [--net FILE] [--out FILE] [--scramble]
//!
//! ROOT/nets/nNNNN.json: the networks; every game takes the newest. ROOT/lines.txt: lines a move.
//! Lessons go to ROOT/lessons/nNNNN/wWORKER-ID.own, with a line about each game beside them (.txt).
//! --scramble is the leak check: everything a fighter is not told is made up anew before each of
//! its decisions; the lessons must come out byte for byte the same. With --control on both runs the
//! search is told the hidden position, and they must not.

use marshal::policy::{decide, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Instant, SystemTime};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::{can_see, move_options, View};
use victris_engine::ownlog::{plain, Game, Rec, NO_TURN, SEEN, UNSEEN};
use victris_engine::pvnet::{class_of, CLASSES};
use victris_engine::{azdata, turn::RawTurn, Engine, State};

/// The live bot's search, with the learned search on every tick and all of its shots.
fn book(dir: &Path, lines: u32, seat: usize) -> Playbook {
    let v = json!({
        "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
        "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
        "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
        "tree_pv_open": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
        "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
        "tree_iters": lines, "tree_pv_wide": 0.25, "tree_pv_wander": 0.25, "tree_pv_wander_seed": seat + 1,
    });
    let mut b = Playbook::from_json("own", &v);
    b.name = "own".into();
    b
}

/// The true position with everything fighter `i` is not told made up anew.
fn scrambled(e: &Engine, s: &State, i: usize, salt: u64) -> State {
    let mut x = (s.tick as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ salt;
    let mut draw = |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 20) % n
    };
    let mut o = *s;
    let me = s.fighters[i].pos;
    let sees = |p: [i32; 2]| can_see(&e.rules, &e.map, me, p);
    let mut options = Vec::new();
    // the other's own clocks are never told, seen or not (its dash is, in sight)
    let f = &mut o.fighters[1 - i];
    f.cd_move = draw(9) as i32;
    f.cd_shout = draw(9) as i32;
    f.cd_attack.iter_mut().for_each(|c| *c = draw(20) as i32);
    f.damage_dealt = draw(200) as i32;
    if s.fighters[1 - i].alive && !sees(s.fighters[1 - i].pos) {
        f.hp = 1 + draw(200) as i32;
        f.cd_dash = draw(30) as i32;
        f.power_until = s.tick + draw(60) as i32;
        // another tile out of sight that blocks the same steps of ours (a step barred by an unseen
        // fighter round a corner is something the ladder does tell)
        let told = move_options(&e.rules, &e.map, s, i);
        for t in e.map.floor_tiles().filter(|t| !sees(*t)) {
            let mut c = *s;
            c.fighters[1 - i].pos = t;
            if move_options(&e.rules, &e.map, &c, i) == told {
                options.push(t);
            }
        }
        if !options.is_empty() {
            f.pos = options[draw(options.len() as u64) as usize];
        }
    }
    for (k, d) in e.map.pads.iter().enumerate() {
        if !sees(d.pos) {
            o.pads[k].available = draw(2) == 0;
            o.pads[k].respawn_tick = s.tick + 1 + draw(100) as i32;
        }
    }
    // shots and frost of the other's that fighter i can't see: gone
    let kept: Vec<_> = s.projectiles().iter().copied().filter(|p| p.owner as usize == i || sees(p.pos)).collect();
    o.n_projectiles = kept.len() as u8;
    o.projectiles[..kept.len()].copy_from_slice(&kept);
    let kept: Vec<_> = s.areas().iter().copied().filter(|p| p.owner as usize == i || sees(p.pos)).collect();
    o.n_areas = kept.len() as u8;
    o.areas[..kept.len()].copy_from_slice(&kept);
    o.next_projectile_id = s.next_projectile_id + draw(50) as u32;
    o
}

struct Played {
    game: Game,
    line: String,
}

fn play(engine: &Engine, id: u64, seed: i64, books: [&Playbook; 2], scramble: bool, control: bool) -> Played {
    let begun = Instant::now();
    PV_ORACLE.with(|o| *o.borrow_mut() = None);
    PV_TRUTH.with(|o| *o.borrow_mut() = None);
    let mut s = engine.new_match(seed);
    let mut trackers = [0, 1].map(|i| Tracker::for_engine(engine.clone(), i, seed));
    let mut prev: [Option<RawTurn>; 2] = [None; 2];
    let mut events: Vec<Event> = Vec::new();
    let mut recs = Vec::new();
    let (mut kinds, mut off, mut lost) = ([0u32; 8], [0u32; 2], 0u32);
    // shots, of them unseen; frosts; bursts; dashes; pads (health, power); damage dealt
    let mut did = [[0u32; 8]; 2];
    while s.result.is_none() {
        let mut turns = [RawTurn::IDLE; 2];
        for i in 0..2 {
            // all this fighter is told: made here, and nothing else of `s` goes any further
            let shown = if scramble { scrambled(engine, &s, i, id ^ (i as u64) << 40) } else { s };
            let view = View::from_state(engine, &shown, i);
            let told: Vec<Value> = visible_events(engine, &shown, i, &events).iter().map(|e| e.to_json(engine)).collect();
            let t = &mut trackers[i];
            if t.observe(&view, &told, prev[i]) == marshal::tracker::Sync::Mismatch {
                lost += 1;
            }
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            if control {
                // the leak check checked: a search that IS told the hidden position must give the leak away
                PV_ORACLE.with(|o| *o.borrow_mut() = Some(shown));
            }
            let d = decide(t, &view, books[i]);
            turns[i] = d.turn;
            prev[i] = Some(d.turn);
            let Some(belief) = t.belief else { continue };
            let mut rec = Rec { tick: s.tick, me: i as u8, kind: NO_TURN, last_seen: t.enemy_last_seen, q: None, pol: [0; CLASSES], offer: [false; CLASSES], s: plain(&belief) };
            rec.kind = match d.note {
                "pv" => SEEN,
                "pv-guess" => UNSEEN,
                "cannot act" => NO_TURN,
                other => panic!("game {id} tick {} fighter {i}: '{other}' decided, not the search", s.tick),
            };
            if rec.kind != NO_TURN {
                LAST_ROOT.with(|l| {
                    let l = l.borrow();
                    let r = l.as_ref().expect("a search without a root");
                    rec.s = plain(&r.root);
                    rec.pol = azdata::shares_earned(&r.earned[i]);
                    rec.q = Some(r.value as f32);
                    r.acts[i].iter().for_each(|a| rec.offer[class_of(&a.0)] = true);
                });
                if rec.kind == UNSEEN {
                    // (for the game's line only: how far the likeliest guess was off)
                    off[0] += 1;
                    let (a, b) = (rec.s.fighters[1 - i].pos, s.fighters[1 - i].pos);
                    off[1] += (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) as u32;
                }
            }
            kinds[rec.kind as usize] += 1;
            recs.push(rec);
        }
        let seen = can_see(&engine.rules, &engine.map, s.fighters[0].pos, s.fighters[1].pos);
        engine.step_events(&mut s, &turns, &mut events);
        for ev in &events {
            match ev {
                Event::ProjectileSpawn { owner, .. } => {
                    did[*owner as usize - 1][0] += 1;
                    did[*owner as usize - 1][1] += !seen as u32;
                }
                Event::AreaSpawn { owner, .. } => did[*owner as usize - 1][2] += 1,
                Event::Repulse { owner, .. } => did[*owner as usize - 1][3] += 1,
                Event::Dash { fighter, .. } => did[*fighter as usize - 1][4] += 1,
                Event::Pickup { fighter, kind, .. } => did[*fighter as usize - 1][5 + (*kind == victris_engine::map::PadKind::Power) as usize] += 1,
                _ => {}
            }
        }
    }
    for i in 0..2 {
        did[i][7] = s.fighters[i].damage_dealt as u32;
    }
    let z = victris_engine::pvsearch::outcome(&s).unwrap() as i8;
    let sum = |k: usize| did[0][k] + did[1][k];
    let line = format!(
        "{id} result {z} ticks {} seen {} unseen {} no-turn {} off {:.2} mismatch {lost} shots {} unseen-shots {} frost {} burst {} dash {} health {} power {} dealt {} {} secs {:.1} end {}",
        s.tick, kinds[1], kinds[2], kinds[0], off[1] as f64 / off[0].max(1) as f64, sum(0), sum(1), sum(2), sum(3), sum(4), sum(5), sum(6), did[0][7], did[1][7],
        begun.elapsed().as_secs_f64(), s.result.unwrap().reason.name()
    );
    Played { game: Game { map: engine.map.name.clone(), id, seed, z, recs }, line }
}

/// The newest network of ROOT/nets as (its number, a folder on this machine's own disk holding it as MAP.json).
struct Nets {
    root: PathBuf,
    map: String,
    here: PathBuf,
    at: Mutex<(Option<Instant>, Option<(u32, PathBuf)>)>,
}

impl Nets {
    fn newest(&self) -> Option<(u32, PathBuf)> {
        let mut at = self.at.lock().unwrap();
        if at.0.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            at.0 = Some(Instant::now());
            let best = std::fs::read_dir(self.root.join("nets")).ok()?.flatten()
                .filter_map(|f| f.file_name().to_str()?.strip_prefix('n')?.strip_suffix(".json")?.parse::<u32>().ok()).max();
            if let Some(g) = best.filter(|g| at.1.as_ref().is_none_or(|n| n.0 < *g)) {
                let dir = self.here.join(format!("n{g:04}"));
                let to = dir.join(format!("{}.json", self.map));
                let ok = std::fs::create_dir_all(&dir).is_ok()
                    && std::fs::copy(self.root.join(format!("nets/n{g:04}.json")), &to).is_ok()
                    && victris_engine::pvnet::PvNet::load(&to).is_some_and(|n| n.map == self.map);
                if ok {
                    at.1 = Some((g, dir));
                } else {
                    eprintln!("network n{g:04} does not read yet");
                }
            }
        }
        at.1.clone()
    }
}

/// Written beside its place and then moved, so nobody reads half a file.
fn put(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(to.parent().unwrap())?;
    let part = to.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, to)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    if a.len() < 4 {
        eprintln!("ownplay MAP ROOT WORKER THREADS [--games N --first ID --net FILE --out FILE --scramble --lines N]");
        std::process::exit(2);
    }
    let (map, root, worker, threads) = (a[0].clone(), PathBuf::from(&a[1]), a[2].parse::<u64>().expect("WORKER: a number"), a[3].parse::<usize>().expect("THREADS"));
    let mut engine = Engine::shipped(&map);
    // the clock is not what ends a think here: the lines are
    engine.rules.limits.tick_ms *= 1000;
    engine.rules.limits.match_budget_ms *= 1000;
    let scramble = a.iter().any(|x| x == "--scramble");
    let control = a.iter().any(|x| x == "--control");
    let games: Option<u64> = opt("--games").map(|v| v.parse().unwrap());
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    // worker 7 started at second T: 7 TTTTTTTT 0000 (more than 10,000 games would meet the next second's)
    let first: u64 = opt("--first").map(|v| v.parse().unwrap()).unwrap_or(worker * 1_000_000_000_000 + (now % 100_000_000) * 10_000);
    let here = std::env::temp_dir().join(format!("ownplay-{}", std::process::id()));
    let nets = Nets { root: root.clone(), map: map.clone(), here: here.clone(), at: Mutex::new((None, None)) };
    if let Some(f) = opt("--net") {
        let dir = here.join("given");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&f, dir.join(format!("{map}.json"))).expect("--net does not read");
        *nets.at.lock().unwrap() = (Some(Instant::now() + std::time::Duration::from_secs(1 << 40)), Some((0, dir)));
    }
    let fixed: Option<u32> = opt("--lines").map(|v| v.parse().unwrap());
    let lines = || fixed.or_else(|| std::fs::read_to_string(root.join("lines.txt")).ok()?.trim().parse().ok()).unwrap_or(800);
    // a file of this machine's own that ends the run after the games under way
    let stop = std::env::var_os("OWNPLAY_STOP").map(PathBuf::from);
    let next = AtomicU64::new(0);
    // games not yet written, by network
    let waiting: Mutex<BTreeMap<u32, (Instant, Vec<Played>)>> = Mutex::new(BTreeMap::new());
    let flush = |all: bool| {
        let mut out = Vec::new();
        {
            let mut w = waiting.lock().unwrap();
            let due: Vec<u32> = w.iter().filter(|(_, v)| all || v.1.len() >= 25 || v.0.elapsed().as_secs() >= 60).map(|(g, _)| *g).collect();
            for g in due {
                out.push((g, w.remove(&g).unwrap().1));
            }
        }
        for (g, mut v) in out {
            v.sort_by_key(|p| p.game.id);
            let mut b = Vec::new();
            v.iter().for_each(|p| p.game.write(&mut b));
            let text: String = v.iter().map(|p| format!("{}\n", p.line)).collect();
            let to = match opt("--out") {
                Some(f) => PathBuf::from(f),
                None => root.join(format!("lessons/n{g:04}/w{worker}-{}.own", v[0].game.id)),
            };
            for _ in 0..5 {
                if put(&to.with_extension("txt"), text.as_bytes()).and_then(|_| put(&to, &b)).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
        }
    };
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                if games.is_none() && (root.join("STOP").exists() || stop.as_ref().is_some_and(|s| s.exists())) {
                    break;
                }
                let Some((g, dir)) = nets.newest() else {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                };
                let k = next.fetch_add(1, Relaxed);
                if games.is_some_and(|n| k >= n) {
                    break;
                }
                let id = first + k;
                let n = lines();
                let books = [book(&dir, n, 0), book(&dir, n, 1)];
                let mut p = play(&engine, id, id as i64, [&books[0], &books[1]], scramble, control);
                p.line = format!("{} net {g} lines {n}", p.line);
                if games.is_some() {
                    println!("{}", p.line);
                }
                waiting.lock().unwrap().entry(g).or_insert_with(|| (Instant::now(), Vec::new())).1.push(p);
                if opt("--out").is_none() {
                    flush(false);
                }
            });
        }
    });
    flush(true);
    let _ = std::fs::remove_dir_all(&here);
}

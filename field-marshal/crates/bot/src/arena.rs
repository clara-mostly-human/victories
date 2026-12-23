//! A Rust-only arena: two playbooks play each other on the exact engine, each side seeing
//! only what the ladder would send it (its observation and its visible events) and going
//! through the same tracker and policy code as the live bot. No sockets, no JSON frames.
//!
//! This is the test bench for the search: candidate against current best, on every map,
//! both seats, many seeds.

use crate::policy::{decide, Playbook};
use crate::tracker::{Sync, Tracker};
use serde_json::Value;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

#[derive(Clone, Copy, Debug, Default)]
pub struct GameResult {
    /// winning seat (0 or 1), `None` for a draw
    pub winner: Option<usize>,
    pub ticks: i32,
    /// prediction mismatches of the two trackers (should stay zero)
    pub mismatches: u32,
    pub sims: u64,
    /// per seat: damage dealt by ranged, area, burst, wall slam; zone damage taken;
    /// bursts thrown (areas); dashes; shots fired; power pads taken; health pads taken
    pub stats: [[u32; 10]; 2],
}

/// ARENA_THINK=1: how long every decision took and how many lines it ran, by playbook and note,
/// and the parts of turns the engine refused; `think_report` prints them.
static THINK: std::sync::Mutex<std::collections::BTreeMap<(String, String), Vec<(f64, u32)>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn note_think(book: &str, note: &str, ms: f64, lines: u32) {
    THINK.lock().unwrap_or_else(|e| e.into_inner()).entry((book.to_string(), note.to_string())).or_default().push((ms, lines));
}

/// ARENA_THINK=1: what the solver beside the search did, by playbook and by whether the opponent was in sight: turns by the ticks it got to
/// (the last: 7 or more), turns where it refused some of ours, and turns where it ruled out the one with the most lines.
static SOLVED: std::sync::Mutex<std::collections::BTreeMap<(String, bool), ([u32; 8], u32, u32)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn note_solved(book: &str, seen: bool, said: &crate::policy::SolverSaid) {
    let mut all = SOLVED.lock().unwrap_or_else(|e| e.into_inner());
    let n = all.entry((book.to_string(), seen)).or_default();
    n.0[said.last.map_or(0, |l| l.0.min(7)) as usize] += 1;
    n.1 += said.last.is_some_and(|l| l.3[2] < l.3[0]) as u32;
    n.2 += said.changed as u32;
}

/// What ARENA_THINK gathered, a line for each playbook and note.
pub fn think_report() -> String {
    let mut out = String::new();
    for ((book, note), v) in THINK.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        let mut ms: Vec<f64> = v.iter().map(|x| x.0).collect();
        ms.sort_by(f64::total_cmp);
        let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
        let lines: u64 = v.iter().map(|x| x.1 as u64).sum::<u64>() / v.len() as u64;
        out.push_str(&format!("{book} {note}: {} times, median {:.1} ms, 99% {:.1} ms, longest {:.1} ms, {lines} lines\n", ms.len(), at(0.5), at(0.99), at(1.0)));
    }
    for ((book, seen), (ticks, some, changed)) in SOLVED.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        let what = if *seen { "in sight" } else { "out of sight" };
        out.push_str(&format!("SOLVER {book} {what}: {} turns, by ticks {ticks:?}, refused some in {some}, changed {changed}\n", ticks.iter().sum::<u32>()));
    }
    out
}

/// Plays one game. `books[i]` is the playbook of fighter index `i`.
pub fn play(engine: &Engine, seed: i64, books: [&Playbook; 2]) -> GameResult {
    play_with(engine, seed, [Some(books[0]), Some(books[1])])
}

/// Plays one game; a seat with no playbook is taken by the clone of the ladder's strong
/// bots (`victris_engine::clone`), which sees the true state and samples its turns.
pub fn play_with(engine: &Engine, seed: i64, books: [Option<&Playbook>; 2]) -> GameResult {
    play_from(engine, seed, books, None)
}

/// Starting positions for training games (`traps`): ARENA_SETUP=file in azgen's format, the
/// text {map} in it replaced by the game's map (traps-{map}.az), read once per map. A share of
/// the games, ARENA_SETUP_SHARE (0.5 unless given), drawn by seed, start from one of its
/// positions, also drawn by seed; the others start as ever. No file for a map: every game
/// there starts as ever.
fn starts(engine: &Engine) -> Option<std::sync::Arc<Vec<victris_engine::azdata::GameLog>>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    static CACHE: Mutex<Option<HashMap<String, Arc<Vec<victris_engine::azdata::GameLog>>>>> = Mutex::new(None);
    let path = std::env::var("ARENA_SETUP").ok()?.replace("{map}", &engine.map.name);
    let mut c = CACHE.lock().ok()?;
    let map = c.get_or_insert_with(HashMap::new);
    let key = format!("{path}|{}", engine.map.name);
    if let Some(v) = map.get(&key) {
        return Some(v.clone());
    }
    let v = Arc::new(victris_engine::azdata::GameLog::read_all(&std::fs::read(&path).ok()?));
    map.insert(key, v.clone());
    Some(v)
}

/// As `play_with`, from a position: with `from` (a saved game's seed and turns, or with
/// ARENA_SETUP set, a position drawn by `seed` out of that file) the game is the saved one up to its last
/// turn, both fighters' trackers watching it as they would on the ladder, and the playbooks
/// play on from there. The saved ticks teach nothing (ARENA_AZ saves them without lessons,
/// as azgen does with --from); the game, its lessons and its replay carry the saved seed.
pub fn play_from(engine: &Engine, seed: i64, books: [Option<&Playbook>; 2], from: Option<&victris_engine::azdata::GameLog>) -> GameResult {
    let books = books.map(|b| b.map(|b| b.on_map(&engine.map.name)));
    let books = [books[0].as_ref(), books[1].as_ref()];
    let pool = if from.is_none() { starts(engine) } else { None };
    let share: f64 = std::env::var("ARENA_SETUP_SHARE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
    // which games start in a trap and which trap: drawn from the seed, so a run is the same every time
    let h = (seed as u64).wrapping_mul(0x9e3779b97f4a7c15).rotate_left(29).wrapping_mul(0xbf58476d1ce4e5b9);
    let from = from.or_else(|| {
        pool.as_ref().filter(|p| !p.is_empty() && ((h >> 11) as f64 / (1u64 << 53) as f64) < share).map(|p| &p[((h >> 3) % p.len() as u64) as usize])
    });
    let prefix: Vec<[RawTurn; 2]> = from.map(|g| g.ticks.iter().map(|t| t.turns).collect()).unwrap_or_default();
    let seed = from.map(|g| g.seed).unwrap_or(seed);
    // ARENA_SETUP_DEEP=TICKS,LINES: in a game started from a saved position, every playbook's search
    // thinks LINES lines a decision for the first TICKS ticks after the start and its own size after.
    // The start was cut for what happens in those ticks (a pad about to come back, a slam about to
    // land), so their lessons should come from a search big enough to find it; the rest of the game
    // only has to be played out. Unset: every tick at the playbook's own size.
    let deep: Option<(usize, u32)> = if from.is_some() {
        std::env::var("ARENA_SETUP_DEEP").ok().and_then(|v| {
            let (t, l) = v.split_once(',')?;
            Some((prefix.len() + t.trim().parse::<usize>().ok()?, l.trim().parse::<u32>().ok()?))
        })
    } else {
        None
    };
    let deep_books: [Option<Playbook>; 2] = [0, 1].map(|i| {
        deep.and_then(|(_, lines)| books[i].map(|b| Playbook { tree_iters: lines, ..b.clone() }))
    });
    let mut s = engine.new_match(seed);
    let mut trackers = [Tracker::for_engine(engine.clone(), 0, seed), Tracker::for_engine(engine.clone(), 1, seed)];
    for i in 0..2 {
        if books[i].map(|b| b.engine_023).unwrap_or(false) {
            trackers[i].engine.rules.legacy_pickups = true;
        }
        if books[i].map(|b| b.track_shot_origin).unwrap_or(false) {
            trackers[i].shot_origin = true;
        }
        trackers[i].unseen_deeds = books[i].map(|b| b.track_unseen).unwrap_or(false);
        trackers[i].healing = books[i].map(|b| b.track_healing).unwrap_or(false);
    }
    let mut prev: [Option<RawTurn>; 2] = [None, None];
    let mut events = Vec::new();
    let mut out = GameResult::default();
    let mut rng = (seed as u64).wrapping_mul(0x9e3779b97f4a7c15) | 1;
    // ARENA_DUMP=file: for fitting the judgment of positions, every third tick is written
    // as the value features (fighter 0 minus fighter 1) and the discounted hp fighter 0
    // went on to gain or lose from there (discount 0.98 a tick, 40 for a kill).
    let dumping = std::env::var_os("ARENA_DUMP").is_some();
    // ARENA_REPLAYS=dir: every game is written there as a replay in the ladder's format
    // (header, a line per tick with both turns, result), so the replay tools can read the
    // search's own games. Plain .jsonl; gzip them afterwards for tools that expect .gz.
    let mut replay: Option<String> = std::env::var_os("ARENA_REPLAYS").map(|_| {
        let which = victris_engine::shipped::MAP_NAMES.iter().position(|n| *n == engine.map.name).unwrap_or(0);
        let rules: Value = serde_json::from_str(victris_engine::shipped::RULES_JSON).unwrap_or(Value::Null);
        let map: Value = serde_json::from_str(victris_engine::shipped::MAPS_JSON[which]).unwrap_or(Value::Null);
        let name = |i: usize| books[i].map(|b| b.name.clone()).unwrap_or_else(|| "clone".to_string());
        let header = serde_json::json!({
            "type": "header", "replay_format": 1, "engine": victris_engine::ENGINE_VERSION, "rules": rules, "map_data": map,
            "rules_hash": engine.rules.hash, "seed": seed, "bots": [{ "name": name(0) }, { "name": name(1) }],
        });
        format!("{header}\n")
    });
    let mut trace: Vec<([f32; victris_engine::valuefeat::NV], f64)> = Vec::new();
    // ARENA_AZ=file: the game as lessons for `aztrain`, in azgen's format: for every tick each
    // fighter's learned search decided (opponent in sight or over its guesses at a hidden
    // one), where that fighter's own search put its lines among its turns, and the mean of the
    // fighters' own values of the position. Each fighter decides from what it can know, so
    // these are games under the game's real fog, which azgen's are not.
    //
    // ARENA_AZ_TEACH=name (A or B, as ARENA_ORACLE names them): only that playbook's fighter
    // teaches: the other's shares are saved empty and its value is left out, as `azgen --opp`
    // saves a fixed side. That trains an exploiter under fog: a network that learns to beat one
    // frozen bot (B, say the live one) rather than itself.
    let az = std::env::var_os("ARENA_AZ");
    let teach = std::env::var("ARENA_AZ_TEACH").ok();
    let raw = std::env::var_os("ARENA_AZ_RAW").is_some();
    // ARENA_AZ_NOTES=pv,pv-guess: only decisions with one of these notes teach (pv: opponent in
    // sight; pv-guess: over guesses at a hidden one; pv-fog, pv-plan). Every "pv" note if unset.
    let notes: Option<Vec<String>> = std::env::var("ARENA_AZ_NOTES").ok().map(|v| v.split(',').map(|x| x.trim().to_string()).collect());
    let mut lessons: Vec<victris_engine::azdata::TickLog> = Vec::new();
    let timing = std::env::var_os("ARENA_THINK").is_some();
    let changed = std::env::var_os("ARENA_CHANGED").is_some();
    // ARENA_SLOW=MS (with ARENA_THINK=1): the decisions that took longer than this are printed, with their ticks
    let slow: Option<f64> = std::env::var("ARENA_SLOW").ok().and_then(|v| v.parse().ok());
    // ARENA_STOP=N: a game ends after N ticks with no winner, and nothing of it is saved. For
    // timing decisions, not for scores.
    let stop: i32 = std::env::var("ARENA_STOP").ok().and_then(|v| v.parse().ok()).unwrap_or(i32::MAX);
    while s.result.is_none() && s.tick < stop {
        let mut pol = [[0u8; victris_engine::pvnet::CLASSES]; 2];
        // where each teaching fighter's search put the other when it could not see it
        let mut guess: [Option<[i32; 2]>; 2] = [None; 2];
        let mut values: Vec<f32> = Vec::new();
        let before = (s.fighters[0].hp, s.fighters[1].hp);
        let feats = if dumping { Some(victris_engine::valuefeat::diff(engine, &s, 0)) } else { None };
        let mut turns = [RawTurn::IDLE; 2];
        for i in 0..2 {
            let Some(book) = books[i] else {
                turns[i] = match prefix.get(s.tick as usize) {
                    Some(forced) => forced[i],
                    None => victris_engine::clone::clone_turn(engine, &s, i, &mut rng),
                };
                continue;
            };
            let view = View::from_state(engine, &s, i);
            let told: Vec<Value> = visible_events(engine, &s, i, &events).iter().map(|e| e.to_json(engine)).collect();
            let sync = trackers[i].observe(&view, &told, prev[i]);
            if sync == Sync::Mismatch {
                out.mismatches += 1;
                if std::env::var_os("ARENA_DEBUG").is_some() {
                    eprintln!("mismatch: map {} seed {seed} tick {} fighter {}: {}\n  events {}", engine.map.name, view.tick, i + 1,
                        trackers[i].last_mismatch.clone().unwrap_or_default(), Value::Array(told.clone()));
                }
            }
            // ARENA_ORACLE=name: that playbook's learned search is told the true state while
            // the opponent is out of sight (an experiment: the worth of a perfect guess). The
            // name is the playbook's own, which the arena binary sets to A or B, not the
            // file's: ARENA_ORACLE=A.
            if let Some(forced) = prefix.get(s.tick as usize) {
                // the saved game's turn: the tracker has seen the tick, the playbook does not decide
                crate::policy::watch(&trackers[i], &view, book);
                turns[i] = forced[i];
                prev[i] = Some(forced[i]);
                continue;
            }
            let book = match (&deep, &deep_books[i]) {
                (Some((until, _)), Some(d)) if (s.tick as usize) < *until => d,
                _ => book,
            };
            let oracle = std::env::var("ARENA_ORACLE").map(|n| n == book.name).unwrap_or(false);
            crate::policy::PV_ORACLE.with(|o| *o.borrow_mut() = if oracle { Some(s) } else { None });
            crate::policy::PV_TRUTH.with(|o| *o.borrow_mut() = Some(s));
            crate::policy::LAST_ROOT.with(|l| *l.borrow_mut() = None);
            let thinking = std::time::Instant::now();
            let d = decide(&trackers[i], &view, book);
            // ARENA_CHANGED=1: a line for each turn the solver changed, with the true position, to be graded (`guided --grade`)
            if let Some(said) = crate::policy::SOLVER_SAID.with(|l| l.take()) {
                if timing {
                    note_solved(&book.name, view.enemy.is_some(), &said);
                }
                if let (true, true, Some(was)) = (changed, said.changed, said.was) {
                    let named = |t: &RawTurn| crate::session::turn_json(s.tick, t, engine);
                    println!("CHANGED {}", serde_json::json!({ "map": engine.map.name, "game": seed, "x": i, "sight": view.enemy.is_some(), "ticks": said.last.map_or(0, |l| l.0), "was": named(&was), "now": named(&d.turn), "state": crate::situation::to_json(engine, &s) }));
                }
            }
            if timing {
                note_think(&book.name, d.note, thinking.elapsed().as_secs_f64() * 1e3, d.sims);
                if let Some(over) = slow.filter(|o| thinking.elapsed().as_secs_f64() * 1e3 > *o) {
                    eprintln!("over {over} ms: {} tick {} {} {:.0} ms, {} lines", book.name, s.tick, d.note, thinking.elapsed().as_secs_f64() * 1e3, d.sims);
                }
            }
            if az.is_some() && d.note.starts_with("pv") && teach.as_deref().map(|n| n == book.name).unwrap_or(true)
                && notes.as_ref().map(|n| n.iter().any(|x| x == d.note)).unwrap_or(true)
            {
                crate::policy::LAST_ROOT.with(|l| {
                    if let Some(r) = l.borrow().as_ref() {
                        let visits: Vec<(RawTurn, u32)> = r.acts[i].iter().map(|a| (a.0, a.1)).collect();
                        if visits.iter().any(|v| v.1 > 0) {
                            // The lesson is the visits each turn earned, as azgen's are
                            // (`Search::root_earned`); ARENA_AZ_RAW=1: every visit, as these
                            // lessons were until Dec 13 2026.
                            pol[i] = if !raw && r.earned[i].iter().any(|v| v.1 >= 0.5) {
                                victris_engine::azdata::shares_earned(&r.earned[i])
                            } else {
                                victris_engine::azdata::shares(&visits)
                            };
                            values.push(r.value as f32);
                            if view.enemy.is_none() {
                                guess[i] = Some(r.root.fighters[1 - i].pos);
                            }
                        }
                    }
                });
            }
            crate::policy::PV_ORACLE.with(|o| *o.borrow_mut() = None);
            crate::policy::PV_TRUTH.with(|o| *o.borrow_mut() = None);
            if book.tree_pv_ponder > 0 && (d.note == "pv" || d.note.starts_with("pv-gpu")) {
                let thinking = std::time::Instant::now();
                let n = crate::policy::pv_ponder(&trackers[i], book, book.tree_pv_ponder, None);
                if timing {
                    note_think(&book.name, if n > 0 { "(pondered)" } else { "(pondered nothing)" }, thinking.elapsed().as_secs_f64() * 1e3, n);
                }
            }
            // ARENA_DASHLOG=1: one line for every dash, to see what the dashes are for.
            if matches!(d.turn.dash, victris_engine::turn::DirIn::Dir(_)) && std::env::var_os("ARENA_DASHLOG").is_some() {
                let (me, en) = (&s.fighters[i], &s.fighters[1 - i]);
                let frosted = s.areas().iter().any(|b| b.owner as usize != i && engine.map.in_blast(b.pos, b.radius, me.pos));
                let with = match d.turn.attack {
                    victris_engine::turn::AttackIn::Named { attack, .. } => engine.rules.attacks[attack as usize].name.as_str(),
                    _ => "-",
                };
                eprintln!(
                    "dash {} tick {} note '{}' with {} | enemy seen {} dist {} their dash cd {} | in their frost {} | hp {} vs {}",
                    book.name, view.tick, d.note, with, view.enemy.is_some(), victris_engine::geom::chebyshev(me.pos, en.pos), en.cd_dash, frosted, me.hp, en.hp
                );
            }
            out.sims += d.sims as u64;
            // ARENA_PRIORS=file: every turn the tree search chose, as a line per open
            // decision (which of the five, what it chose, the 52 move features), for
            // fitting the search's move ordering on its own choices (`movefit --dump`).
            if d.note == "tree" {
                if let Some(path) = std::env::var_os("ARENA_PRIORS") {
                    let labels = victris_engine::movefeat::labels(engine, &s, i, &d.turn);
                    if labels.iter().any(|l| l.is_some()) {
                        let feat = victris_engine::movefeat::features(engine, &s, i);
                        let tail: String = feat.iter().map(|v| format!(" {v:.3}")).collect();
                        let mut lines = String::new();
                        for (k, l) in labels.iter().enumerate() {
                            if let Some(l) = l {
                                lines.push_str(&format!("{} {}{}\n", victris_engine::movefeat::TARGETS[k], l, tail));
                            }
                        }
                        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                            let _ = std::io::Write::write_all(&mut file, lines.as_bytes());
                        }
                    }
                }
            }
            turns[i] = d.turn;
            prev[i] = Some(d.turn);
        }
        if let Some(text) = replay.as_mut() {
            let line = serde_json::json!({ "type": "tick", "tick": s.tick, "turns": {
                "1": crate::session::turn_json(s.tick, &turns[0], engine), "2": crate::session::turn_json(s.tick, &turns[1], engine) } });
            text.push_str(&format!("{line}\n"));
        }
        if az.is_some() {
            let q = if values.is_empty() { None } else { Some(values.iter().sum::<f32>() / values.len() as f32) };
            lessons.push(victris_engine::azdata::TickLog { turns, q, pol: if values.is_empty() { None } else { Some(pol) }, guess });
        }
        engine.step_events(&mut s, &turns, &mut events);
        if let Some(f) = feats {
            let mut r = ((s.fighters[0].hp.max(0) - before.0) - (s.fighters[1].hp.max(0) - before.1)) as f64;
            if !s.fighters[1].alive {
                r += 40.0;
            }
            if !s.fighters[0].alive {
                r -= 40.0;
            }
            trace.push((f, r));
        }
        for ev in &events {
            use victris_engine::events::Event;
            use victris_engine::rules::AttackKind;
            match ev {
                Event::Rejected { fighter, part, .. } if timing => {
                    if let Some(b) = books[*fighter as usize - 1] {
                        note_think(&b.name, &format!("REJECTED {part}"), 0.0, 0);
                    }
                }
                Event::Hit { attacker, attack, damage, .. } => {
                    let k = match engine.rules.attacks[*attack as usize].kind {
                        AttackKind::Projectile { .. } => 0,
                        AttackKind::Area { .. } => 1,
                        AttackKind::Burst { .. } => 2,
                    };
                    out.stats[*attacker as usize - 1][k] += *damage as u32;
                }
                Event::WallSlam { attacker, damage, .. } => out.stats[*attacker as usize - 1][3] += *damage as u32,
                Event::ZoneDamage { fighter, damage } => out.stats[*fighter as usize - 1][4] += *damage as u32,
                Event::AreaSpawn { owner, .. } => out.stats[*owner as usize - 1][5] += 1,
                Event::Dash { fighter, .. } => out.stats[*fighter as usize - 1][6] += 1,
                Event::ProjectileSpawn { owner, .. } => out.stats[*owner as usize - 1][7] += 1,
                Event::Pickup { fighter, kind: victris_engine::map::PadKind::Power, .. } => out.stats[*fighter as usize - 1][8] += 1,
                Event::Pickup { fighter, kind: victris_engine::map::PadKind::Health, .. } => out.stats[*fighter as usize - 1][9] += 1,
                _ => {}
            }
        }
    }
    if dumping {
        use std::io::Write;
        let mut g = 0.0;
        let mut lines = String::new();
        for (i, (f, r)) in trace.iter().enumerate().rev() {
            g = r + 0.98 * g;
            if i % 3 == 0 {
                for v in f {
                    lines.push_str(&format!("{v:.3} "));
                }
                lines.push_str(&format!("{g:.2}\n"));
            }
        }
        if let Some(path) = std::env::var_os("ARENA_DUMP") {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = file.write_all(lines.as_bytes());
            }
        }
    }
    let Some(r) = s.result else {
        out.ticks = s.tick;
        return out;
    };
    if let Some(path) = az {
        // saved only when the saved game replays to the same end (the format must carry every turn exactly)
        if let Some(z) = victris_engine::pvsearch::outcome(&s) {
            let log = victris_engine::azdata::GameLog { seed, z: z as i8, ticks: lessons };
            let mut bytes = Vec::new();
            log.write(&mut bytes);
            let back = victris_engine::azdata::GameLog::read_all(&bytes);
            let mut again = engine.new_match(seed);
            if let Some(g) = back.first() {
                for t in &g.ticks {
                    if again.result.is_some() {
                        break;
                    }
                    engine.step(&mut again, &t.turns);
                }
            }
            static FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            if engine.state_hash(&again) == engine.state_hash(&s) {
                let _guard = FILE.lock();
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                    let _ = std::io::Write::write_all(&mut file, &bytes);
                }
            } else {
                eprintln!("ARENA_AZ: map {} seed {seed}: the saved game does not replay to the same end, left out", engine.map.name);
            }
        }
    }
    if let (Some(mut text), Some(dir)) = (replay, std::env::var_os("ARENA_REPLAYS")) {
        static WRITTEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        text.push_str(&format!("{}\n", serde_json::json!({ "type": "result", "winner": r.winner, "reason": format!("{:?}", r.reason).to_lowercase(), "final_tick": r.final_tick })));
        let path = std::path::Path::new(&dir).join(format!("{}-{:04}-{}-{}.jsonl", std::process::id(), n, engine.map.name, seed));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(path, text);
    }
    out.winner = r.winner.map(|w| (w - 1) as usize);
    out.ticks = r.final_tick + 1;
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub games: u32,
    pub a_wins: u32,
    pub b_wins: u32,
    pub draws: u32,
    pub ticks: u64,
    pub mismatches: u32,
    pub sims: u64,
    /// the game statistics of `GameResult::stats`, summed for A and for B
    pub stats: [[u64; 10]; 2],
}

impl Tally {
    pub fn add(&mut self, o: &Tally) {
        self.games += o.games;
        self.a_wins += o.a_wins;
        self.b_wins += o.b_wins;
        self.draws += o.draws;
        self.ticks += o.ticks;
        self.mismatches += o.mismatches;
        self.sims += o.sims;
        for x in 0..2 {
            for k in 0..10 {
                self.stats[x][k] += o.stats[x][k];
            }
        }
    }
    /// A's score per game (win 1, draw 1/2) and the half-width of its 95% interval.
    pub fn score(&self) -> (f64, f64) {
        let n = self.games.max(1) as f64;
        let mean = (self.a_wins as f64 + 0.5 * self.draws as f64) / n;
        let var = (self.a_wins as f64 * (1.0 - mean).powi(2) + self.b_wins as f64 * mean.powi(2) + self.draws as f64 * (0.5 - mean).powi(2)) / n;
        (mean, 1.96 * (var / n).sqrt())
    }
}

/// Plays `pairs` seeds on each shipped map, each seed twice with the seats swapped, so
/// spawn and seat effects cancel. Runs on `threads` threads.
pub fn run_match(a: &Playbook, b: &Playbook, pairs: u32, first_seed: i64, threads: usize) -> Tally {
    run_match_with(a, Some(b), pairs, first_seed, threads)
}

/// As `run_match`; with no `b`, A plays the clone of the ladder's strong bots.
pub fn run_match_with(a: &Playbook, b: Option<&Playbook>, pairs: u32, first_seed: i64, threads: usize) -> Tally {
    // ARENA_MAPS=columns-21,pillars-21 keeps only those maps (default: all three)
    let only: Vec<String> = std::env::var("ARENA_MAPS").map(|v| v.split(',').map(str::to_string).collect()).unwrap_or_default();
    let mut engines: Vec<Engine> = victris_engine::shipped::MAP_NAMES.iter().filter(|n| only.is_empty() || only.iter().any(|o| o == *n)).map(|n| Engine::shipped(n)).collect();
    // ARENA_CLOCK=K: the bots are told a tick limit and a match budget K times the ladder's.
    // For a gate sized by lines (`tree_iters`) on a machine slower than the one the bots live
    // on: the think cap follows the tick limit (`Tracker::think_cap_ms`), so a slow core would
    // cut every search off at the clock before it reached its lines. The game is unchanged.
    let clock: f64 = std::env::var("ARENA_CLOCK").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    if clock > 0.0 && clock != 1.0 {
        for e in &mut engines {
            e.rules.limits.tick_ms = (e.rules.limits.tick_ms as f64 * clock) as i32;
            e.rules.limits.match_budget_ms = (e.rules.limits.match_budget_ms as f64 * clock) as i32;
        }
    }
    // (as a bot that has been up for a minute; ARENA_COLD=1: as one whose first match comes at once)
    if std::env::var_os("ARENA_COLD").is_some() {
        [Some(a), b].into_iter().flatten().for_each(crate::policy::read_ahead);
    } else {
        let names: Vec<String> = engines.iter().map(|e| e.map.name.clone()).collect();
        [Some(a), b].into_iter().flatten().for_each(|p| crate::policy::ready(p, &names));
    }
    let jobs: Vec<(usize, i64, bool)> = (0..pairs)
        .flat_map(|k| (0..engines.len()).flat_map(move |m| [(m, first_seed + k as i64, false), (m, first_seed + k as i64, true)]))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut total = Tally::default();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads.max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut t = Tally::default();
                    loop {
                        let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&(m, seed, swapped)) = jobs.get(j) else { break };
                        let books = if swapped { [b, Some(a)] } else { [Some(a), b] };
                        let g = play_with(&engines[m], seed, books);
                        {
                            let (ia, ib) = if swapped { (1, 0) } else { (0, 1) };
                            let d = |k: usize| g.stats[k][..4].iter().map(|v| *v as i64).sum::<i64>();
                            let r = match g.winner { None => 'D', Some(w) if w == ia => 'A', Some(_) => 'B' };
                            println!("GAME {} {seed} {} {r} ticks {} dealt {} {} zone {} {} power {} {} health {} {}", engines[m].map.name, swapped as u8, g.ticks, d(ia), d(ib), g.stats[ia][4], g.stats[ib][4], g.stats[ia][8], g.stats[ib][8], g.stats[ia][9], g.stats[ib][9]);
                        }
                        t.games += 1;
                        t.ticks += g.ticks as u64;
                        t.mismatches += g.mismatches;
                        t.sims += g.sims;
                        for seat in 0..2 {
                            let side = if (seat == 0) != swapped { 0 } else { 1 };
                            for k in 0..10 {
                                t.stats[side][k] += g.stats[seat][k] as u64;
                            }
                        }
                        match g.winner {
                            None => t.draws += 1,
                            Some(w) if (w == 0) != swapped => t.a_wins += 1,
                            Some(_) => t.b_wins += 1,
                        }
                    }
                    t
                })
            })
            .collect();
        for h in handles {
            total.add(&h.join().unwrap());
        }
    });
    total
}

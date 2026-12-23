//! onepass MAP PACK HABITS [--ticks 200] [--least 0.02] [--games DIR] [--forms sees,mixes,odds,seesfor:0.1,mixesfor:0.1] [--powers 0,1,2,3] [--shots 1]
//!
//! The one pass of searcher/crossing/FORM.md in its three forms (they see our move, they know only our mix, they move by their
//! odds in what they get too): does it settle, how large do both numbers get, over the whole table and on real boards.

use std::time::Instant;
use victris_engine::geom::chebyshev;
use victris_engine::habits::Odds;
use victris_engine::movemap::{parallel, wait_of, MoveMap, GOS};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::turn::AttackIn;
use victris_engine::Engine;
use victris_movegpu::{half, asks, Answer, Arms, Classes, Form, MoveGpu, Paid};

const PER_HP: f32 = 512.0;
/// what comes of a setup (--paid FILE: as `rates3` counts it, default as on columns)
static PAID: std::sync::OnceLock<Paid> = std::sync::OnceLock::new();
/// `once_more_by` with a weapon that waits (`hot`): what comes of setups then, the waits of gun, push and frost of both.
static COLD: std::sync::RwLock<Option<(Paid, [[i32; 3]; 2])>> = std::sync::RwLock::new(None);
/// how often in a tick a setup is on that is not one with every weapon ready (--waiting FILE, `rates3`): as --three
static WAITING: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();

fn waiting(g: &mut MoveGpu, places: usize, w: usize) {
    let by = |i: usize, a: usize, b: usize, x: usize| WAITING.get().map_or(0.0, |v| v[((i * places + a) * places + b) * w + x]);
    g.waiting([&|a, b, x| by(0, a, b, x), &|a, b, x| by(1, a, b, x)]);
}

fn spread(mut v: Vec<f32>) -> String {
    v.sort_unstable_by(f32::total_cmp);
    let at = |x: f64| v[((v.len() - 1) as f64 * x) as usize];
    format!("{:6.2} on average, half under {:6.2}, one in ten under {:6.2}, one in ten over {:6.2}, one in a hundred over {:6.2}, the most {:6.2}", v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64, at(0.5), at(0.1), at(0.9), at(0.99), at(1.0))
}

/// How both move, by where they stand; the odds of one with the weapons in them also hang on whether the other's dash is ready.
struct Habits {
    /// as `MoveGpu::all_habits` has them
    sets: [Moves; 6],
}

/// `Odds`, each to the power of --flat X.
struct Moves {
    tiles: usize,
    p: Vec<f32>,
}
impl Moves {
    fn new(m: &MoveMap, odds: Odds, flat: f32) -> Moves {
        let tiles = m.tiles.len();
        Moves { tiles, p: (0..tiles * 4 * GOS).flat_map(|i| { let v = odds.of(i / GOS / 4, i / GOS % 4, i % GOS); assert_eq!(v.len(), tiles); v.iter().map(|x| if flat == 1.0 { *x } else { x.powf(flat) }).collect::<Vec<f32>>() }).collect() }
    }
    fn of(&self, other: usize, can: usize, go: usize) -> &[f32] {
        &self.p[((other * 4 + can) * GOS + go) * self.tiles..][..self.tiles]
    }
}

impl Habits {
    fn new(m: &MoveMap, by: [[Odds; 3]; 2]) -> Habits {
        let args: Vec<String> = std::env::args().collect();
        Habits::as_flat(m, by, args.iter().position(|a| a == "--flat").map_or(1.0, |i| args[i + 1].parse::<f32>().unwrap()))
    }
    fn as_flat(m: &MoveMap, by: [[Odds; 3]; 2], flat: f32) -> Habits {
        // (theirs while our dash is ready, on its way, far off; ours the same way: as `all_habits` counts the sets)
        let [[a, b, x], [c, d, y]] = by.map(|x| x.map(|x| Moves::new(m, x, flat)));
        Habits { sets: [a, b, c, d, x, y] }
    }

    /// Their move `go` when they may do `can`, see us on `seen`, and we may do `ours`: by their place.
    fn them(&self, ours: usize, seen: usize, can: usize, go: usize) -> &[f32] {
        self.sets[if ours & 2 != 0 { 0 } else if ours & 4 == 0 { 1 } else { 4 }].of(seen, can, go)
    }

    /// Ours, the other way round.
    fn us(&self, theirs: usize, seen: usize, can: usize, go: usize) -> &[f32] {
        self.sets[if theirs & 2 != 0 { 2 } else if theirs & 4 == 0 { 3 } else { 5 }].of(seen, can, go)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |n: &str| args.iter().any(|a| a == n);
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].as_str());
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    // (a file from before a flag was added has none for it: 0)
    let full = |v: &serde_json::Value| { let mut w: Vec<f32> = serde_json::from_value(v["weights"][word("--weights").unwrap_or("map, now")].clone()).unwrap(); w.resize(victris_engine::habits::WEIGHTS, 0.0); w };
    let weights = full(&habits);
    let facts = victris_engine::movemap::facts::Facts::of(&e);
    let mut s = e.new_match(0);
    s.tick = 100;
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
    // (our own side by the odds of the bots that fought songbird, where there are such)
    let own: Vec<f32> = word("--own").map_or(weights.clone(), |f| {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        full(&v)
    });
    let odds_at = |power: usize| [&weights, &own].map(|w| [0, 5, victris_engine::habits::FAR_OFF + 1].map(|dash| {
        let mut s = s;
        let mover = if std::ptr::eq(w, &weights) { 1 } else { 0 };
        // (fighter 0 is the one that moves here)
        s.fighters[0].power_until = if power >> mover & 1 != 0 { s.tick + 50 } else { 0 };
        s.fighters[1].power_until = if power >> (1 - mover) & 1 != 0 { s.tick + 50 } else { 0 };
        s.fighters[1].cd_dash = dash;
        Odds::new(facts, &e, &s, 0, w)
    }));
    let habits_at = |power: usize| Habits::new(&m, odds_at(power));
    // --habits-out PREFIX: the odds of every move as a file, and stops: u16, 65535 is 1, by [who moves: songbird, its opponents][the
    // other's dash ready, on its way][the other's tile][what it may do: step, dash, both][move][its tile]
    if let Some(f) = word("--habits-out") {
        let h = habits_at(0);
        let n = m.tiles.len();
        let of: Vec<u8> = (0..4).flat_map(|set| (0..n).flat_map(move |other| (1..4).flat_map(move |can| (0..GOS).map(move |go| (set, other, can, go))))).flat_map(|(set, other, can, go)| {
            h.sets[set].of(other, can, go).iter().flat_map(|p| ((p.max(0.0) * 65535.0).round() as u16).to_le_bytes()).collect::<Vec<u8>>()
        }).collect();
        std::fs::write(format!("{f}.u16"), of).unwrap();
        let moves: Vec<String> = (0..GOS).map(|g| if g == 0 { "stand".into() } else { let d = victris_engine::geom::DIR_VEC[(g - 1) % 8]; format!("{} {},{}", if g < 9 { "step" } else { "dash" }, d[0], d[1]) }).collect();
        std::fs::write(format!("{f}.json"), serde_json::json!({ "map": e.map.name, "tiles": m.tiles.iter().map(|t| m.tile(*t)).collect::<Vec<_>>(), "moves": moves, "waits": m.waits.iter().map(|x| [x.step, x.dash, x.held]).collect::<Vec<_>>() }).to_string()).unwrap();
        return;
    }
    // --foresee GAMES --them NAME: only how well these odds foresee the moves NAME made there, and stops
    if let Some(d) = word("--foresee") {
        let real = boards(&e, &m, &pack, d, word("--them").unwrap_or("songbird"));
        foresee(&m, &(0..4).map(habits_at).collect::<Vec<_>>(), &real);
        return;
    }
    // --steps-in: how often one makes a move after which a setup of the other's is on it, against the odds of such moves; and stops
    if has("--steps-in") {
        steps_in(&m, &pack, &habits_at(0), &boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird")));
        return;
    }
    // --dashes TABLE (a block, 1/512 hp): what each side then took in 12 ticks and what the table says of it, by how far the two are
    // apart and by how long the other's dash still takes; and stops
    if let Some(f) = word("--dashes") {
        dashes(&m, &std::fs::read(f).unwrap(), &boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird")), word("--ready").map_or(3, |x| x.parse().unwrap()));
        return;
    }
    // (before anything that works out a table: without it every place counts as the first kind)
    if let Some(f) = word("--waiting") {
        WAITING.set(std::fs::read(f).unwrap().chunks_exact(4).map(|x| victris_movegpu::half(f32::from_le_bytes([x[0], x[1], x[2], x[3]]))).collect()).unwrap();
        assert_eq!(WAITING.get().unwrap().len(), 2 * m.tiles.len() * m.tiles.len() * m.n_waits());
    }
    // --pads PREFIX OUT: power-ups that lie on the board or are about to come, from the tables PREFIX-nobody, -ours-50 and -theirs-50
    if let Some(i) = args.iter().position(|a| a == "--pads") {
        let real = boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird"));
        // (--health: the two health pads in their place, for --missing A,B: the share of the hp ours and theirs are missing;
        // --unit X: X hp for the one who takes it instead of what it heals, to see how likely each takes it)
        let missing: Vec<f32> = word("--missing").map_or(vec![0.5, 0.5], |x| x.split(',').map(|x| x.parse().unwrap()).collect());
        let heals = e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0, |h| h.amount) as f32;
        let gain = [0, 1].map(|i| word("--unit").map_or(heals.min(missing[i] * e.rules.max_hp as f32), |x| x.parse().unwrap()));
        let what = if has("--health") { victris_engine::map::PadKind::Health } else { victris_engine::map::PadKind::Power };
        let odds = |there: u32, power: usize| Habits::new(&m, [&weights, &own].map(|w| [0, 5, victris_engine::habits::FAR_OFF + 1].map(|dash| {
            let mut s = s;
            let mut pads = e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == what).map(|(i, _)| i);
            (0..2).for_each(|k| { let i = pads.next().unwrap(); if there >> k & 1 != 0 { (s.pads[i].available, s.pads[i].respawn_tick) = (true, 0) } });
            let _ = power;
            s.fighters[1].cd_dash = dash;
            // (the one that moves is drawn to a health pad by what it is missing; the other has as much, so that nobody leads)
            if has("--health") {
                let hp = e.rules.max_hp - (missing[std::ptr::eq(w, &weights) as usize] * e.rules.max_hp as f32).round() as i32;
                (s.fighters[0].hp, s.fighters[1].hp) = (hp, hp);
            }
            Odds::new(facts, &e, &s, 0, w)
        })));
        let three: Vec<f32> = std::fs::read(word("--three").unwrap()).unwrap().chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect();
        pads(&e, &m, &pack, what, gain, &missing, odds, &three, &real, &args[i + 1], &args[i + 2], match word("--share").unwrap_or("0.35") { "habit" => Answer::Habit, x => Answer::SeesFor(x.parse().unwrap()) }, read_paid(word("--paid")));
        return;
    }
    // --hot WEAPON TABLE OUT: what it changes that this weapon (gun, push, frost) of ours, or of theirs, still waits for so long; TABLE a
    // block (nobody with a power-up), --weapons the hp a tick of each weapon
    if let Some(i) = args.iter().position(|a| a == "--hot") {
        let real = boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird"));
        let paid = read_paid(word("--paid"));
        let floats = |f: &str| -> Vec<f32> { std::fs::read(word(f).unwrap()).unwrap().chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect() };
        let said: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(word("--paid").unwrap()).unwrap()).unwrap();
        let k = ["gun", "push", "frost"].iter().position(|x| *x == args[i + 1]).unwrap();
        // (as long as each waits right after it is used)
        let most = [6, 12, 14][k];
        hot(&m, &pack, k, most - 1, &habits_at(0), &floats("--three"), &floats("--weapons"), &floats("--fit"), &said["paid"]["hot"], &real, &args[i + 2], &args[i + 3], paid);
        return;
    }
    // --hot-test TABLE PREFIX: the table with those against what came in the real games
    if let Some(i) = args.iter().position(|a| a == "--hot-test") {
        let real = boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird"));
        hot_test(&m, &real, &args[i + 1], &args[i + 2]);
        return;
    }
    // --gone TABLE: only one's dash is gone: what the table says and what came, by who the other is (`gone`)
    if let Some(i) = args.iter().position(|a| a == "--gone") {
        let real = boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird"));
        gone(&m, &real, &args[i + 1]);
        return;
    }
    // --counted TABLE OUT: what the real games say each weapon's wait adds to the table (`Counted`)
    if let Some(i) = args.iter().position(|a| a == "--counted") {
        let real = boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird"));
        counted(&m, &real, &args[i + 1], &args[i + 2]);
        return;
    }
    // --views PREFIX: how far ahead the tables PREFIX-nobody, -ours-10 .. and -theirs-10 .. have us, read from either side, against what came
    if let Some(f) = word("--views") {
        views(&m, &boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird")), f);
        return;
    }
    // --table FILE (a block, 1/512 hp): how well it goes with the real moves by the first of --forms, and how well its odds foresee
    // them; and stops
    if let Some(f) = word("--table") {
        let answer = match word("--forms").unwrap() { "habit" => Answer::Habit, x if x.starts_with("seesfor:") => Answer::SeesFor(x[8..].parse().unwrap()), x => { let v: Vec<&str> = x.split(':').collect(); Answer::Answers(v[1].parse().unwrap(), v[2].parse().unwrap()) } };
        let (mut now, real) = (from_block(&m, &std::fs::read(f).unwrap()), boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird")));
        // (--even: what a place is worth for both alike: the mean of the table and of the same place seen by the other)
        if args.iter().any(|a| a == "--even") {
            now = even(&m, &now);
        }
        let of = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); now[((wa * m.n_waits() + wb) * m.homes.len() + m.homes.binary_search(&h).unwrap()) * m.tiles.len() + m.place(m.image(b, by))] };
        // (--moves TURNS OUT: what the table says of every move in the turns of a file, a json line each; a line for each with
        // [the way it goes, 0 to 2 steps x and y, a dash or not, hp])
        if let Some(i) = args.iter().position(|a| a == "--moves") {
            let odds = habits_at(0);
            let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
            let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
            let share = match answer { Answer::SeesFor(x) => x, _ => 0.0 };
            // (--with PREFIX: with what the weapons change that wait; a line has [nothing, gun, push, frost] used in this turn)
            let hots = word("--with").map(|f| Hots::read(&m, f));
            // (--count FILE: with what --counted found)
            let count = word("--count").map(|f| Counted::read(f));
            let text = std::fs::read_to_string(&args[i + 1]).unwrap();
            let mut out = String::new();
            for line in text.lines() {
                let v: serde_json::Value = serde_json::from_str(line).unwrap();
                let who = |k: &str| {
                    let x = &v[k];
                    let n = |k: &str| x[k].as_i64().unwrap() as i32;
                    (m.tile_at([x["at"][0].as_i64().unwrap() as i32, x["at"][1].as_i64().unwrap() as i32]), m.wait(n("step"), n("dash")))
                };
                let ((a, wa), (b, wb)) = (who("us"), who("them"));
                let arms = |k: &str, use_: usize| -> [i32; 3] {
                    let x = v[k]["attacks"].as_array().unwrap();
                    let mut w = [1, 2, 0].map(|i| (x[i].as_i64().unwrap() as i32 - 1).max(0));
                    if use_ > 0 { w[use_ - 1] = [5, 11, 13][use_ - 1] }
                    w
                };
                let rows: Vec<Vec<(i32, i32, bool, f64)>> = (0..if hots.is_some() || count.is_some() { 4 } else { 1 }).map(|fired| match (wa, wb) {
                    (Some(wa), Some(wb)) if a != b && a != u16::MAX && b != u16::MAX => {
                        let b = Board { tiles: [a, b], waits: [wa, wb], ..real[0].clone() };
                        let b = Board { made: [0, 0], ..b };
                        let cool = [arms("us", fired), arms("them", 0)];
                        let of = |a: u16, b: u16, wa: usize, wb: usize| {
                            let mut x = of(a, b, wa, wb);
                            if let Some(h) = &hots {
                                for k in 0..3 { for s in 0..2 {
                                    let d = h.at(&m, [a, b], [wa, wb], k, s, cool[s][k]);
                                    x[0] += if x[0] < 0.0 { -d[0] } else { d[0] } * PER_HP;
                                    x[1] += d[1] * PER_HP;
                                } }
                            }
                            if let Some(c) = &count {
                                let d = c.at(&m, [a, b], [wa, wb], &cool);
                                x[0] += if x[0] < 0.0 { -d[0] } else { d[0] } * PER_HP;
                                x[1] += d[1] * PER_HP;
                            }
                            x
                        };
                        worths(&m, &odds, &b, share, &can, &of).map_or(Vec::new(), |(goes, worth, _)| goes.iter().zip(&worth).map(|(g, x)| {
                            let d = if *g == 0 { [0, 0] } else { victris_engine::geom::DIR_VEC[(g - 1) % 8] };
                            (d[0], d[1], *g > 8, *x)
                        }).collect())
                    }
                    _ => Vec::new(),
                }).collect();
                out += &if hots.is_some() || count.is_some() { serde_json::to_string(&rows) } else { serde_json::to_string(&rows[0]) }.unwrap();
                out.push('\n');
            }
            std::fs::write(&args[i + 2], out).unwrap();
            return;
        }
        if args.iter().any(|a| a == "--by-distance") {
            by_distance(&m, &real, of);
            seen(&e, &m, &real, of);
            return;
        }
        // (--choices: whether the moves the table likes did better in the real games)
        if args.iter().any(|a| a == "--choices") {
            let share = match answer { Answer::SeesFor(x) => x, _ => 0.0 };
            choices(&e, &m, &Habits::as_flat(&m, odds_at(0), 1.0), &real, share, of);
            return;
        }
        // (--shares: how often the other's real move is its best answer, by our dash and how far apart)
        if args.iter().any(|a| a == "--shares") {
            shares(&e, &m, &Habits::as_flat(&m, odds_at(0), 1.0), &real, of);
            return;
        }
        let ready: i32 = word("--ready").map_or(0, |x| x.parse().unwrap());
        on_boards(&real, 0, ready, |a, b, wa, wb| { let x = of(a, b, wa, wb); [get(x[0]) / PER_HP, x[1] / PER_HP] });
        answered_well(&m, &pack, &habits_at(0), &Habits::as_flat(&m, odds_at(0), 1.0), &real, ready, answer, of);
        return;
    }
    let mut odds = habits_at(0);
    let most: usize = word("--ticks").map_or(200, |x| x.parse().unwrap());
    let least: f32 = word("--least").map_or(0.02, |x| x.parse().unwrap());
    let shot: f32 = word("--shots").map_or(1.0, |x| x.parse().unwrap());
    let paid = read_paid(word("--paid"));
    let mut g = MoveGpu::open_as(&m, false, Form { fade: 0.98, hp: PER_HP, fine: true, clear: clears(), paid, leans: has("--zone"), ..Form::default() }).unwrap();
    g.setups(&pack);
    g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
    // until the table of the best aims is there: by distance, where one sees the other
    let hit = [1.0, 0.80, 0.76, 0.30, 0.20, 0.13, 0.09, 0.06, 0.04, 0.03, 0.02];
    let far = |a: usize, b: usize| {
        let (p, q) = (m.tile(m.tiles[a]), m.tile(m.tiles[b]));
        let d = (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) as usize;
        if a != b && d < hit.len() && e.map.has_line_of_sight(p, q) { hit[d] * shot } else { 0.0 }
    };
    let aims: Option<Vec<f32>> = word("--aims").map(|f| std::fs::read(f).unwrap().chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]]) as f32 / 65535.0).collect());
    let (places, w) = (m.tiles.len(), m.n_waits());
    if let Some(aims) = &aims {
        assert_eq!(aims.len(), places * places * w);
    }
    let rates: Option<serde_json::Value> = word("--rates").map(|f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap());
    // (what the gun really brings by where they stand (`gunrates`), in place of a sixth of a shot in every tick)
    let rates: Option<[Rate; 2]> = rates.map(|r| [if has("--same-guns") { "both" } else { "others" }, if has("--same-guns") { "both" } else { "songbird" }].map(|x| Rate { likely: serde_json::from_value(r[x]["likely"].clone()).unwrap(), far: serde_json::from_value(r[x]["far"].clone()).unwrap() }));
    // (--three FILE: gun, push and frost beside setups together, hp a tick, as `rates3` counts them)
    let three: Option<Vec<f32>> = word("--three").map(|f| std::fs::read(f).unwrap().chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect());
    if let Some(v) = &three {
        assert_eq!(v.len(), 2 * places * places * w);
    }
    let hits_by = |i: usize, a: usize, b: usize, x: usize| {
        if let Some(v) = &three {
            return half(v[((i * places + a) * places + b) * w + x] / 2.0);
        }
        let p = aims.as_ref().map_or_else(|| far(a, b), |y| y[(a * places + b) * w + x]);
        half(rates.as_ref().map_or(p, |r| r[i].of(p, chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[b]))) / 2.0))
    };
    waiting(&mut g, places, w);
    // --roll: from the real boards on by the table's rule, tick by tick: what is taken by what, and how far apart they get, beside
    // what really happened; and stops
    if has("--roll") {
        roll(&m, &pack, &odds, &hits_by, &boards(&e, &m, &pack, word("--games").unwrap(), word("--them").unwrap_or("songbird")), word("--roll").map_or(12, |x| x.parse().unwrap()),
            // (--by TABLE: we by its best move, they 35% of the time by the answer that is worst for us)
            word("--by").map(|f| { let t = from_block(&m, &std::fs::read(f).unwrap()); if has("--even") { even(&m, &t) } else { t } }).as_ref());
        return;
    }
    g.shots([&|a, b, x| hits_by(0, a, b, x), &|a, b, x| hits_by(1, a, b, x)]);
    let (homes, n) = (m.homes.len(), places);
    // hp a tick by the tile of the one who shoots, the tile of the other and the other's wait, without a power-up: ours, then theirs
    if let Some(f) = word("--rates-out") {
        let bytes = (0..2).flat_map(|i| (0..n * n * w).map(move |k| (i, k))).flat_map(|(i, k)| (2.0 * hits_by(i, k / w / n, k / w % n, k % w)).to_le_bytes()).collect::<Vec<u8>>();
        std::fs::write(f, bytes).unwrap();
    }
    let there: Vec<bool> = (0..homes * n).map(|i| m.homes[i / n] != m.tiles[i % n]).collect();
    println!("{}: {} setups; {} positions", args[0], pack.len(), homes * w * w * n);
    let share = |x: &str| x.split_once(':').map_or(0.1, |y| y.1.parse().unwrap());
    let forms: Vec<Answer> = word("--forms").unwrap_or("sees,mixes,odds").split(',').map(|x| match x {
        "sees" => Answer::Sees,
        "mixes" => Answer::Mixes,
        "odds" => Answer::Odds,
        "habit" => Answer::Habit,
        // (answers:0.15:2: so much a hp, so many rounds; with --flat 0.6)
        x if x.starts_with("answers") => { let v: Vec<&str> = x.split(':').collect(); Answer::Answers(v[1].parse().unwrap(), v[2].parse().unwrap()) }
        x if x.starts_with("seesfor") => Answer::SeesFor(share(x)),
        x if x.starts_with("mixesfor") => Answer::MixesFor(share(x)),
        _ => panic!("{x}?"),
    }).collect();
    let powers: Vec<usize> = word("--powers").map_or((0..4).collect(), |x| x.split(',').map(|x| x.parse().unwrap()).collect());
    let real = word("--games").map(|d| boards(&e, &m, &pack, d, word("--them").unwrap_or("songbird")));
    let ready: i32 = word("--ready").map_or(0, |x| x.parse().unwrap());
    // --zone FROM: from the last tick back to tick FROM, the ring closing as the game closes it
    if let Some(from) = word("--zone") {
        zone(&e, &m, &pack, &mut g, &odds, &hits_by, real.as_ref().unwrap(), forms[0], from.parse().unwrap(), &word);
        return;
    }
    let mut out: Vec<u8> = Vec::new();
    for answer in forms {
        let mut meets = Vec::new();
        for &power in &powers {
            // (always: a run with power-ups before this one has left its own there)
            {
                odds = habits_at(power);
                g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
            }
            let t = Instant::now();
            let (mut ms, mut ticks) = (g.pass_begin(power).unwrap(), 0);
            println!("they answer: {answer:?}; power-ups {power}");
            let mut held = false;
            // what comes after a setup: `go_on` times the mean of both numbers over real positions of the first half of the games
            let go_on: f32 = word("--go-on").map_or(1.0, |x| x.parse().unwrap());
            let typical: Vec<usize> = real.iter().flatten().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready && b.game % 2 == 1).map(|b| {
                let (h, by) = m.home_of(b.tiles[0]);
                ((b.waits[0] * w + b.waits[1]) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b.tiles[1], by))
            }).collect();
            let later = |now: &[[f32; 2]]| {
                let sum = typical.iter().map(|i| now[*i]).fold([0f64; 2], |s, x| [s[0] + get(x[0]) as f64, s[1] + x[1] as f64]);
                sum.map(|x| if go_on > 0.0 { go_on * (x / typical.len() as f64) as f32 } else { 0.0 })
            };
            let mut after = [0.0; 2];
            while ticks < most {
                let k = if ticks % 40 == 0 { 8 } else { 32 };
                ms += g.pass(power, answer, k, held, false, after).unwrap();
                ticks += k;
                let [now, then] = g.both();
                // by how much what we get, what they get and the one less the other changed at most; in how many by more than `least`
                let (mut large, mut many) = ([0f32; 3], [0usize; 3]);
                for (x, y) in now.iter().zip(then) {
                    let ([a, b], [c, d]) = ([get(x[0]), x[1]], [get(y[0]), y[1]]);
                    for (z, off) in [a - c, b - d, (a - b) - (c - d)].iter().enumerate() {
                        large[z] = large[z].max(off.abs() / PER_HP);
                        many[z] += (off.abs() > least * PER_HP) as usize;
                    }
                }
                // (once the difference rests the moves are held, and both numbers come to rest: where two moves are worth the same
                // both can jump for ever otherwise)
                let was = std::mem::replace(&mut after, later(now));
                let moved = (after[0] - was[0]).abs().max((after[1] - was[1]).abs()) / PER_HP;
                // (a handful whose difference still goes to and fro by a few hundredths of a hp are held too)
                let rests = !held && moved <= least && (large[2] <= least || ticks >= 400 && many[2] < 100) && !answer.by_odds();
                let done = moved <= least && (held || answer.by_odds()) && large.iter().all(|x| *x <= least);
                if ticks % 40 == 0 || done || rests {
                    println!("  {ticks} ticks: the last one changed what we get by {:.3} hp at most (by more than {least} in {}), what they get by {:.3} ({}), the difference by {:.3} ({})", large[0], many[0], large[1], many[1], large[2], many[2]);
                }
                held |= rests;
                if done {
                    break;
                }
            }
            let now = g.both()[0];
            if let (Some(_), Answer::SeesFor(_) | Answer::Habit | Answer::Answers(..)) = (word("--out"), answer) {
                let [now, then] = g.both();
                println!("  what comes after a setup counts {} and {}", after[0] / PER_HP, after[1] / PER_HP);
                once_more(&m, &pack, &odds, &hits_by, now, then, g.best_goes(), g.answers(), power, 15, answer, after);
                out.extend(block(&m, now, g.best_goes(), g.answers(), 1.0));
            }
            if let Some(real) = &real {
                if has("--fit") {
                    meets.extend(real.iter().filter(|b| b.power == power && b.ready <= ready).filter_map(|b| meet(&m, &pack, b, &odds, |a, b, wa, wb| {
                        let (h, by) = m.home_of(a);
                        let x = now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))];
                        ([get(x[0]) / PER_HP, x[1] / PER_HP], x[0] < 0.0)
                    })));
                }
            }
            // both have one: is what the table says the sum of what each brings alone? (--running: where the blocks for one are)
            if let (0, Some(to), true) = (power, word("--running"), has("--both")) {
                let nobody = now.to_vec();
                let read = |whose: usize, left: usize| {
                    let b = std::fs::read(format!("{to}-{}-{left}.still", ["ours", "theirs"][whose])).unwrap();
                    let k = homes * w * w * n;
                    move |i: usize| { let (x, h) = (i % (homes * n), i / (homes * n)); let j = ((x / n) * w * w + h) * n + x % n; [0, 1].map(|z| u16::from_le_bytes([b[2 * (z * k + j)], b[2 * (z * k + j) + 1]]) as f32 / PER_HP) }
                };
                for (a, b) in (1..=5).flat_map(|a| (1..=5).map(move |b| (10 * a, 10 * b))) {
                    let (long, mut was) = (a.max(b), 0);
                    let mut means = vec![after];
                    for k in 1..=long {
                        let left = [a, b].map(|x: usize| (k + x).saturating_sub(long));
                        let on = (left[0] > 0) as usize + 2 * (left[1] > 0) as usize;
                        if on != was {
                            odds = habits_at(on);
                            g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
                        }
                        was = on;
                        g.pass_running((k == 1).then_some(&nobody[..]), on, left.map(|x| x as i32)).unwrap();
                        let after = means[k.saturating_sub(3)];
                        g.pass(on, answer, 1, false, false, after).unwrap();
                        means.push(later(g.both()[0]));
                    }
                    let now = g.both()[0];
                    let (x, y) = (read(0, a), read(1, b));
                    let mut off: [Vec<f32>; 5] = Default::default();
                    let at = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
                    let sum = |i: usize| { let (p, q) = (x(i), y(i)); [0, 1].map(|z| p[z] + q[z] - if z == 0 { get(nobody[i][0]) } else { nobody[i][1] } / PER_HP) };
                    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
                    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
                    let share = match answer { Answer::SeesFor(x) => x, _ => 0.0 };
                    for b in real.iter().flatten().filter(|b| b.power == 3 && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready) {
                        let i = at(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]);
                        let (is, s) = ([get(now[i][0]) / PER_HP, now[i][1] / PER_HP], sum(i));
                        (0..2).for_each(|z| off[z].push(s[z] - is[z]));
                        off[2].push(s[0] - s[1] - is[0] + is[1]);
                        off[3].push(is[0] - is[1]);
                        // (what the move the sum picks gives away by the table itself)
                        let by_sum = |a: u16, b: u16, wa: usize, wb: usize| { let i = at(a, b, wa, wb); let s = sum(i).map(|x| x * PER_HP); [if now[i][0] < 0.0 { -1.0 - s[0] } else { s[0] }, s[1]] };
                        if let (Some((_, v, _)), Some((_, u, _))) = (worths(&m, &odds, b, share, &can, &|a, b, wa, wb| now[at(a, b, wa, wb)]), worths(&m, &odds, b, share, &can, &by_sum)) {
                            let best = (0..u.len()).fold(0, |x, y| if u[y] > u[x] { y } else { x });
                            off[4].push((v.iter().copied().fold(f64::MIN, f64::max) - v[best]) as f32);
                        }
                    }
                    println!("both {a} {b}, after a setup {:.6} {:.6}, on real positions {:.6} {:.6}: the sum less the table itself on {} real positions:", means[long - 3][0] / PER_HP, means[long - 3][1] / PER_HP, means[long][0] / PER_HP / go_on, means[long][1] / PER_HP / go_on, off[0].len());
                    for (z, name) in ["what we get", "what they get", "the difference", "(the difference itself)", "a move by the sum costs"].iter().enumerate() {
                        println!("    {name:<24} {}", spread(off[z].clone()));
                    }
                }
                continue;
            }
            // power-ups that run out: from the table for nobody back, one tick at a time, for us and for them; a block every tenth tick
            if let (0, Some(to), Some(share)) = (power, word("--running"), match answer { Answer::SeesFor(x) => Some(x), Answer::Habit | Answer::Answers(..) => Some(0.0), _ => None }) {
                let nobody = now.to_vec();
                for whose in [1, 2] {
                    odds = habits_at(whose);
                    g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
                    // (a setup takes 3 ticks: what comes after it is what the table 3 ticks on says)
                    let mut means = vec![after];
                    let t = Instant::now();
                    for left in 1..=50usize {
                        let after = means[left.saturating_sub(3)];
                        g.pass_running((left == 1).then_some(&nobody[..]), whose, [left as i32; 2]).unwrap();
                        g.pass(whose, answer, 1, false, false, after).unwrap();
                        means.push(later(g.both()[0]));
                        if left % 10 != 0 {
                            continue;
                        }
                        let [now, then] = g.both();
                        println!("  power-up {}, {left} more ticks ({:.1?}); on real positions {:.2} and {:.2}, after a setup {:.6} and {:.6}", ["ours", "theirs"][whose - 1], t.elapsed(), means[left][0] / PER_HP / go_on, means[left][1] / PER_HP / go_on, after[0] / PER_HP, after[1] / PER_HP);
                        {
                            once_more(&m, &pack, &odds, &hits_by, now, then, g.best_goes(), g.answers(), whose, (left as i32).min(15), answer, after);
                            std::fs::write(format!("{to}-{}-{left}.still", ["ours", "theirs"][whose - 1]), block(&m, now, g.best_goes(), g.answers(), word("--fine").map_or(1.0, |x| x.parse().unwrap()))).unwrap();
                        }
                        // (the real positions in which it runs for about as long)
                        let near: Vec<Board> = real.iter().flatten().filter(|b| b.power == whose && (b.arms[whose - 1].power + 1 - left as i32).abs() <= 4).cloned().collect();
                        let of = |a: u16, b: u16, wa: usize, wb: usize| {
                            let (h, by) = m.home_of(a);
                            now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))]
                        };
                        on_boards(&near, whose, ready, |a, b, wa, wb| { let x = of(a, b, wa, wb); [get(x[0]) / PER_HP, x[1] / PER_HP] });
                        judge(&m, &odds, &near, whose, ready, share, of);
                    }
                }
                continue;
            }
            let now = g.both()[0];
            if answer == Answer::Habit && has("--turned") {
                // (with the same odds, guns and CLEAR 1 what we get is what they get with the sides swapped)
                let at = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
                let mut off = vec![];
                for (i, x) in now.iter().enumerate().step_by(97) {
                    let (a, b, wa, wb) = (m.homes[i / n % homes], m.tiles[i % n], i / n / homes / w, i / n / homes % w);
                    if a != b {
                        let y = now[at(b, a, wb, wa)];
                        off.push((((get(x[0]) - y[1]).abs() / PER_HP), a, b, wa, wb, get(x[0]) / PER_HP, x[1] / PER_HP, get(y[0]) / PER_HP, y[1] / PER_HP));
                    }
                }
                off.sort_by(|x, y| y.0.total_cmp(&x.0));
                println!("  turned: {} of {} not the same; {:?}", off.iter().filter(|x| x.0 > 0.02).count(), off.len(), &off[..4]);
            }
            let table: Vec<[f32; 2]> = now.iter().enumerate().filter(|(i, _)| there[i % (homes * n)]).map(|(_, x)| [get(x[0]) / PER_HP, x[1] / PER_HP]).collect();
            println!("  we get   {}", spread(table.iter().map(|x| x[0]).collect()));
            println!("  they get {}", spread(table.iter().map(|x| x[1]).collect()));
            println!("  apart    {}", spread(table.iter().map(|x| x[0] - x[1]).collect()));
            println!("  we start a setup in {} of {}; {:.0} ms a tick on the GPU, {:.1?} in all", now.iter().filter(|x| x[0] < 0.0).count(), table.len(), ms / ticks as f64, t.elapsed());
            let now = g.both()[0];
            // (--games2 DIR --them2 NAME: the same on other games: all of them, both halves)
            let others = word("--games2").map(|d| boards(&e, &m, &pack, d, word("--them2").unwrap()));
            if let Some(v) = others.or_else(|| real.clone()).filter(|_| has("--games2")) {
                for half in 0..2 {
                    let v: Vec<Board> = v.iter().filter(|b| half == 0 || b.when.0 < 41).cloned().map(|mut b| { b.game *= 2; b }).collect();
                    println!("  -- the other games{}", if half == 0 { "" } else { ", only their first 41 ticks" });
                    let of = |a: u16, b: u16, wa: usize, wb: usize| {
                        let (h, by) = m.home_of(a);
                        now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))]
                    };
                    on_boards(&v, power, ready, |a, b, wa, wb| { let x = of(a, b, wa, wb); [get(x[0]) / PER_HP, x[1] / PER_HP] });
                    if let Answer::SeesFor(share) = answer {
                        stretches(&m, &odds, &v, power, ready, share, of);
                        judge(&m, &odds, &v, power, ready, share, of);
                    }
                }
                continue;
            }
            if let Some(real) = &real {
                on_boards(real, power, ready, |a, b, wa, wb| {
                    let (h, by) = m.home_of(a);
                    let x = now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))];
                    [get(x[0]) / PER_HP, x[1] / PER_HP]
                });
            }
            if let (Some(real), Some(share), true) = (&real, match answer { Answer::SeesFor(x) => Some(x), Answer::Habit => Some(0.0), _ => None }, has("--judge")) {
                let of = |a: u16, b: u16, wa: usize, wb: usize| {
                    let (h, by) = m.home_of(a);
                    now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))]
                };
                if answer != Answer::Habit {
                    stretches(&m, &odds, real, power, ready, share, of);
                }
                let calm: Vec<Board> = if has("--calm") { real.iter().filter(|b| b.calm).cloned().collect() } else { Vec::new() };
                judge(&m, &odds, if has("--calm") { &calm } else { real }, power, ready, share, |a, b, wa, wb| {
                    let (h, by) = m.home_of(a);
                    now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))]
                });
            }
            if let (Some(real), true) = (&real, has("--parts")) {
                // the guns' part, then how many of the ticks to come (0.98 of one for every tick later, 50 at most) are spent so
                // far apart, until a setup starts: two at a time, in the place of our gun and of theirs
                let some: Vec<&Board> = real.iter().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready && b.game % 2 == 0).collect();
                let mut mean = |g: &mut MoveGpu| {
                    g.pass_begin(power).unwrap();
                    let mut after = [0.0; 2];
                    (0..25).for_each(|_| { g.pass(power, answer, 8, held, true, after).unwrap(); after = later(g.both()[0]); });
                    let now = g.both()[0];
                    let sum = some.iter().map(|b| {
                        let (h, by) = m.home_of(b.tiles[0]);
                        let x = now[((b.waits[0] * w + b.waits[1]) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b.tiles[1], by))];
                        [get(x[0]) as f64, x[1] as f64]
                    }).fold([0.0; 2], |x, y| [x[0] + y[0], x[1] + y[1]]);
                    sum.map(|x| x / some.len() as f64 / PER_HP as f64 / (1.0 - 0.98f64.powi(200)))
                };
                let guns = mean(&mut g);
                println!("  the guns' part on these: we get {:.2}, they get {:.2}", guns[0], guns[1]);
                let mut line = String::new();
                for k in (0..FAR.len()).step_by(2) {
                    let so = |k: usize, a: usize, b: usize| (far_class(chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[b]))) == k) as u8 as f32 / 2.0;
                    g.shots([&|a, b, _| so(k, a, b), &|a, b, _| so(k + 1, a, b)]);
                    let x = mean(&mut g);
                    for z in 0..2 {
                        line += &format!("  {} or less: {:.1} (in the games {:.1})", FAR[k + z], x[z], some.iter().map(|b| b.far[k + z] as f64).sum::<f64>() / some.len() as f64);
                    }
                }
                println!("  ticks so far apart:{line}");
                println!("  what comes after a setup counts {:.2} and {:.2}", after[0] / PER_HP, after[1] / PER_HP);
                g.shots([&|a, b, x| hits_by(0, a, b, x), &|a, b, x| hits_by(1, a, b, x)]);
            }
        }
        if has("--fit") {
            fit(&meets);
        }
    }
    if let Some(f) = word("--out") {
        std::fs::write(f, &out).unwrap();
        println!("{} bytes written", out.len());
    }
}

/// Every position worked out once more on the cores from the table of a tick later, as the page says it and by nothing of the
/// GPU's: how far the table is from that.
#[allow(clippy::too_many_arguments)]
/// A block in the form of the page: what we get, what they get (512 = 1 hp, to `fine` of that), our move (255: we start a setup).
fn block(m: &MoveMap, now: &[[f32; 2]], went: &[u8], said: &[u16], fine: f32) -> Vec<u8> {
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let every = || (0..homes).flat_map(|h| (0..w * w).flat_map(move |x| (0..n).map(move |b| (x * homes + h) * n + b)));
    let word = |x: f32| (((x / fine).round() * fine).clamp(0.0, 65535.0) as u16).to_le_bytes();
    let mut out: Vec<u8> = every().flat_map(|i| word(get(now[i][0]))).collect();
    out.extend(every().flat_map(|i| word(now[i][1])));
    out.extend(every().map(|i| if went[i] == 254 { said[i] as u8 & 31 } else { went[i] }));
    out
}

/// How much likelier than by its habits the other makes a move because of the ring, by place * waits + wait: for the check on the cores.
static LEANS: std::sync::RwLock<Option<Vec<[f32; GOS]>>> = std::sync::RwLock::new(None);

fn once_more(m: &MoveMap, pack: &Pack, odds: &Habits, hits: &(impl Fn(usize, usize, usize, usize) -> f32 + Sync), now: &[[f32; 2]], then: &[[f32; 2]], went: &[u8], said: &[u16], power: usize, runs: i32, answer: Answer, after: [f32; 2]) {
    once_more_by(m, pack, odds, hits, now, then, went, said, power, runs, answer, after, |_, _, _, _, _| None)
}

/// `turn`: where a pair of moves (both from, both to, both goes) leads to something else than the same table: what is had then at this
/// place of the tables, standing still for a tick that is over before it begins (`usize::MAX`) included.
fn once_more_by(m: &MoveMap, pack: &Pack, odds: &Habits, hits: &(impl Fn(usize, usize, usize, usize) -> f32 + Sync), now: &[[f32; 2]], then: &[[f32; 2]], went: &[u8], said: &[u16], power: usize, runs: i32, answer: Answer, after: [f32; 2], turn: impl Fn([u16; 2], [u16; 2], [usize; 2], usize, bool) -> Option<[f32; 2]> + Sync) {
    let (paid_now, cold) = COLD.read().unwrap().unwrap_or((*PAID.get().unwrap(), [[0; 3]; 2]));
    let (t, on) = (Instant::now(), after.map(|x| x as f64));
    let (e, habit) = match answer { Answer::SeesFor(x) => (x as f64, false), Answer::Habit | Answer::Answers(..) => (0.0, true), _ => panic!("no check for {answer:?}") };
    let answers = match answer { Answer::Answers(_, n) => Some((answer.slope(PER_HP), n)), _ => None };
    let leans = LEANS.read().unwrap();
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let place = |a: u16, b: u16, wa: usize, wb: usize| {
        let (h, by) = m.home_of(a);
        ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))
    };
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let cans: Vec<usize> = (0..w).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let arms = [1, 2].map(|z| Arms { waits: cold[z - 1], power: if power & z != 0 { runs } else { 0 } });
    let damage = [1, 2].map(|z| if power & z != 0 { 18.0 } else { 12.0 } / 6.0);
    // how many of what we get, what they get and the difference are off by more than 0.01 hp, the most; in how many the move
    // is another one that is worth less by more than 0.01 hp
    let parts = parallel(homes, |h| {
        let a = m.homes[h];
        let (mut wrong, mut most, mut poor) = ([0u64; 3], [0f64; 3], 0u64);
        for wa in 0..w {
            let ours: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
            for wb in 0..w {
                let ask = asks(m, arms, wa, wb);
                for (i, b) in m.tiles.iter().copied().enumerate().filter(|(_, b)| *b != a) {
                    let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(b, wb, x)?))).collect();
                    let from = m.place(a);
                    let at = ((wa * w + wb) * homes + h) * n + i;
                    if let Some(x) = turn([a, b], [a, b], [0, 0], at, true) {
                        let off = [now[at][0] - x[0], now[at][1] - x[1]].map(|x| x.abs() as f64 / PER_HP as f64);
                        (0..2).for_each(|k| { most[k] = most[k].max(off[k]); wrong[k] += (off[k] > 0.01) as u64 });
                        continue;
                    }
                    let lean = |y: usize| leans.as_ref().map_or(1.0, |l| l[i * w + wb][y] as f64);
                    let chances: Vec<f64> = theirs.iter().map(|(y, _)| lean(*y) * if cans[wb] == 0 { 1.0 } else { odds.them(cans[wa] | far_off(m, wa), from, cans[wb], *y)[i] as f64 }).collect();
                    let mut more = [0.0; 2];
                    let mut answered = None;
                    if let Some((slope, rounds)) = answers {
                        let after: Vec<Vec<[f64; 2]>> = ours.iter().map(|(x, wa2)| theirs.iter().map(|(y, wb2)| {
                            let (a2, b2) = m.after(a, b, *x, *y);
                            let to = place(a2, b2, *wa2, *wb2);
                            let [g, l] = turn([a, b], [a2, b2], [*x, *y], to, false).unwrap_or(then[to]);
                            [get(g) as f64, l as f64]
                        }).collect()).collect();
                        let ps: Vec<f64> = ours.iter().map(|(x, _)| if cans[wa] == 0 { 1.0 } else { odds.us(cans[wb] | far_off(m, wb), i, cans[wa], *x)[from] as f64 }).collect();
                        let x = answering(&after, &ps, &chances, slope, rounds);
                        more = x.more;
                        answered = Some(x);
                    }
                    let each: Vec<[f64; 2]> = if let Some(x) = &answered { x.each.clone() } else { ours.iter().map(|(x, wa2)| {
                        let after: Vec<(f64, f64, f64)> = theirs.iter().zip(&chances).map(|((y, wb2), p)| {
                            let (a2, b2) = m.after(a, b, *x, *y);
                            let to = place(a2, b2, *wa2, *wb2);
                            let [g, l] = turn([a, b], [a2, b2], [*x, *y], to, false).unwrap_or(then[to]);
                            (if g < 0.0 { p * clear_of(m, a, b, cans[wb]) as f64 } else { *p }, get(g) as f64, l as f64)
                        }).collect();
                        let all: f64 = after.iter().map(|x| x.0).sum();
                        let bad = after.iter().fold(None::<&(f64, f64, f64)>, |x, y| if x.is_none_or(|x| y.1 - y.2 < x.1 - x.2) { Some(y) } else { x }).unwrap();
                        [(1.0 - e) * after.iter().map(|x| x.0 * x.1).sum::<f64>() / all + e * bad.1, (1.0 - e) * after.iter().map(|x| x.0 * x.2).sum::<f64>() / all + e * bad.2]
                    }).collect() };
                    let best = (0..each.len()).fold(0, |x, y| if each[y][0] - each[y][1] > each[x][0] - each[x][1] { y } else { x });
                    let [gc, lc] = if let Some(x) = &answered { x.mean.map(|x| 0.98 * x) } else if habit {
                        let ps: Vec<f64> = ours.iter().map(|(x, _)| if cans[wa] == 0 { 1.0 } else { odds.us(cans[wb] | far_off(m, wb), i, cans[wa], *x)[from] as f64 }).collect();
                        let all: f64 = ps.iter().sum();
                        [0, 1].map(|z| 0.98 * ps.iter().zip(&each).map(|(p, v)| p * v[z]).sum::<f64>() / all)
                    } else {
                        each[best].map(|x| 0.98 * x)
                    };
                    let [mine, his] = [pack.best(a as usize, b as usize, ask[0]), pack.best(b as usize, a as usize, ask[1])].map(|on| on.map_or(0.0, |on| (pack.win(on).net * PER_HP).round() as f64));
                    let v = [gc + (hits(0, from, i, wb) * damage[0] * PER_HP) as f64, lc + (hits(1, i, from, wa) * damage[1] * PER_HP) as f64];
                    let one = PER_HP as f64;
                    let here = paid_now.here as f64;
                    let c = WAITING.get().map_or([0.0; 2], |c| [c[(from * n + i) * w + wb], c[((n + i) * n + from) * w + wa]].map(|x| x as f64));
                    let lit = [power & 1 != 0, power & 2 != 0];
                    let keep = paid_now.keeps(c);
                    let v = [v[0] - gc * (1.0 - keep), v[1] - lc * (1.0 - keep)];
                    more = more.map(|x| x * keep);
                    let on = [0, 1].map(|z| on[z] + here * (v[z] - on[z]));
                    let v = WAITING.get().map_or(v, |_| {
                        let paid = &paid_now;
                        let p = paid.waits(c);
                        more = more.map(|x| x * (1.0 - p[0] - p[1]));
                        let [x, y] = [0, 1].map(|q| paid.other_at(q, c, on.map(|x| x / one), lit));
                        [0, 1].map(|z| v[z] * (1.0 - p[0] - p[1]) + (p[0] * x[z] + p[1] * y[z]) * one)
                    });
                    let paid = paid_now.played_at(c, [mine / one, his / one], on.map(|x| x / one), lit).map(|x| x * one);
                    let habit = habit && answers.is_none();
                    let better = paid[0] - paid[1] >= v[0] - v[1] + 0.98 * more[0];
                    let ready = [0, 1].map(|q| paid_now.ready_at(q, c));
                    let some = |q: usize| [0, 1].map(|z| v[z] + ready[q] * (paid[z] - v[z]));
                    let (v, start) = match (mine > 0.0, his > 0.0) {
                        (true, true) => (some(0), true),
                        (false, true) if habit || paid[1] - paid[0] >= v[1] - v[0] + 0.98 * more[1] => (some(1), false),
                        (true, false) if habit || better => (some(0), true),
                        _ => (v, false),
                    };
                    let is = [get(now[at][0]) as f64, now[at][1] as f64];
                    for (k, off) in [is[0] - v[0], is[1] - v[1], (is[0] - is[1]) - (v[0] - v[1])].map(|x| x.abs() / PER_HP as f64).into_iter().enumerate() {
                        most[k] = most[k].max(off);
                        wrong[k] += (off > 0.01) as u64;
                    }
                    let go = went[at];
                    let go = if go == 254 { said[at] as u8 & 31 } else { go };
                    poor += if start || go == 255 { start != (go == 255) } else {
                        ours.iter().position(|x| x.0 == go as usize).is_none_or(|k| each[k][0] - each[k][1] < each[best][0] - each[best][1] - 0.01 * PER_HP as f64)
                    } as u64;
                }
            }
        }
        (wrong, most, poor)
    });
    let sum = |k: usize| parts.iter().map(|p| p.0[k]).sum::<u64>();
    let most = |k: usize| parts.iter().map(|p| p.1[k]).fold(0.0, f64::max);
    println!("  on the cores ({:.1?}), of {} entries off by more than 0.01 hp: what we get {} (at most {:.4}), what they get {} ({:.4}), the difference {} ({:.4}); another move in {}",
        t.elapsed(), homes * w * w * n, sum(0), most(0), sum(1), most(1), sum(2), most(2), parts.iter().map(|p| p.2).sum::<u64>());
}

/// `Answer::Answers` for one position: what each pair of moves leads to (ours, theirs), how likely each is to begin with.
struct Answered {
    /// for each move of ours what we get and what they get against their last odds; the same over all of them
    each: Vec<[f64; 2]>,
    mean: [f64; 2],
    /// how much more than that the best move leaves us, and theirs them
    more: [f64; 2],
    odds: [Vec<f64>; 2],
}
fn answering(after: &[Vec<[f64; 2]>], ps: &[f64], qs: &[f64], slope: f64, rounds: u32) -> Answered {
    let one = |v: Vec<f64>| { let all: f64 = v.iter().sum(); v.into_iter().map(|x| x / all).collect::<Vec<f64>>() };
    let left = |p: &[f64], q: &[f64]| -> [Vec<f64>; 2] {
        [after.iter().map(|row| row.iter().zip(q).map(|(v, q)| q * (v[0] - v[1])).sum()).collect(),
         (0..q.len()).map(|j| after.iter().zip(p).map(|(row, p)| p * (row[j][1] - row[j][0])).sum()).collect()]
    };
    let (mut p, mut q) = (one(ps.to_vec()), one(qs.to_vec()));
    for _ in 0..rounds {
        let [u, t] = left(&p, &q);
        let next = |habit: &[f64], v: &[f64]| { let top = v.iter().copied().fold(f64::MIN, f64::max); one(habit.iter().zip(v).map(|(h, v)| h * (slope * (v - top)).exp()).collect()) };
        (p, q) = (next(ps, &u), next(qs, &t));
    }
    let [u, t] = left(&p, &q);
    let each: Vec<[f64; 2]> = after.iter().map(|row| [0, 1].map(|z| row.iter().zip(&q).map(|(v, q)| q * v[z]).sum())).collect();
    let mean = [0, 1].map(|z| each.iter().zip(&p).map(|(v, p)| p * v[z]).sum::<f64>());
    let top = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    Answered { more: [top(&u) - mean[0] + mean[1], top(&t) - mean[1] + mean[0]], each, mean, odds: [p, q] }
}

/// A turn of theirs: the game it is from, for each of their moves how likely it is by habit, what is left for us less what is
/// left for them after it (our move the one really made), and which one they made.
const PLAIN: f32 = 7.0;
struct Meet {
    game: usize,
    moves: Vec<(f32, f32, f32)>,
    made: usize,
}

fn meet(m: &MoveMap, pack: &Pack, b: &Board, odds: &Habits, of: impl Fn(u16, u16, usize, usize) -> ([f32; 2], bool)) -> Option<Meet> {
    let ([a, t], [wa, wb]) = (b.tiles, b.waits);
    if a == t || !b.songbird {
        return None;
    }
    let ours = m.may(a, wa, b.made[0])?;
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = m.may(open, wb, 1).is_some() as usize + 2 * m.may(open, wb, 9).is_some() as usize;
    if can == 0 {
        return None;
    }
    let ours_can = 2 * m.may(open, wa, 9).is_some() as usize;
    let (mut moves, mut made) = (Vec::new(), None);
    for go in 0..GOS {
        let Some(theirs) = m.may(t, wb, go) else { continue };
        if go == b.made[1] {
            made = Some(moves.len());
        }
        let (a2, t2) = m.after(a, t, b.made[0], go);
        // (the table has every weapon ready: what is on is asked again with the waits as they are)
        let set = |arms: [Arms; 2]| {
            let [x, y] = asks(m, arms, ours, theirs);
            [pack.best(a2 as usize, t2 as usize, x), pack.best(t2 as usize, a2 as usize, y)].map(|on| on.map_or(0.0, |on| pack.win(on).net))
        };
        let ([mine, his], all) = (set(b.arms), set(b.arms.map(|a| Arms { waits: [0; 3], ..a })));
        let ([g, l], _) = of(a2, t2, ours, theirs);
        let later = if all == [mine, his] { g - l } else { PLAIN };
        let left = if mine > 0.0 && his > 0.0 { mine - his } else if mine > 0.0 { later.max(mine) } else if his > 0.0 { later.min(-his) } else { later };
        let on = mine > 0.0;
        let p = odds.them(ours_can, m.place(a), can, go)[m.place(t)];
        moves.push((if on { p * clear_of(m, a, t, can) } else { p }, left, his));
    }
    let all: f32 = moves.iter().map(|x| x.0).sum();
    moves.iter_mut().for_each(|x| x.0 /= all);
    Some(Meet { game: b.game, moves, made: made? })
}

/// How often they take the answer that is worst for us, over what their habit does anyway.
fn fit(meets: &[Meet]) {
    // (moves within 0.1 hp of the worst for us are the worst as well)
    let worst = |x: &Meet| { let least = x.moves.iter().map(|y| y.1).fold(f32::MAX, f32::min); x.moves.iter().map(|y| y.1 <= least + 0.1).collect::<Vec<_>>() };
    let stake = |x: &Meet| x.moves.iter().map(|y| y.0 * y.1).sum::<f32>() - x.moves.iter().map(|y| y.1).fold(f32::MAX, f32::min);
    let sure = |v: &[&Meet], share: f64| v.iter().map(|x| {
        let w = worst(x);
        let many = w.iter().filter(|x| **x).count() as f64;
        ((1.0 - share) * x.moves[x.made].0.max(1e-6) as f64 + if w[x.made] { share / many } else { 0.0 }).ln()
    }).sum::<f64>() / v.len().max(1) as f64;
    for least in [1.0, 5.0, 10.0, 15.0] {
        let some: Vec<&Meet> = meets.iter().filter(|x| x.moves.iter().any(|y| y.2 >= least) && x.moves.iter().any(|y| y.2 < 1.0)).collect();
        for k in 0..2 {
            let v: Vec<&&Meet> = some.iter().filter(|x| x.game % 2 == k).collect();
            let habit: f64 = v.iter().map(|x| x.moves.iter().filter(|y| y.2 >= least).map(|y| y.0 as f64).sum::<f64>()).sum();
            let took = v.iter().filter(|x| x.moves[x.made].2 >= least).count();
            println!("  {} turns in which some move of theirs brings a setup of {least} hp or more on us and some move none: they made such a move {took} times, by habit {habit:.1}", v.len());
        }
    }
    println!("  {} turns of theirs with a choice", meets.len());
    for (from, to) in [(0.0, 1e9), (0.0, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 1e9), (3.0, 1e9)] {
        let all: Vec<&Meet> = meets.iter().filter(|x| (from..to).contains(&stake(x))).collect();
        let [half, other]: [Vec<&Meet>; 2] = [0, 1].map(|k| all.iter().filter(|x| x.game % 2 == k).copied().collect());
        if half.len() < 50 || other.len() < 50 {
            continue;
        }
        let share = (0..=100).map(|k| k as f64 / 100.0).max_by(|a, b| sure(&half, *a).total_cmp(&sure(&half, *b))).unwrap();
        let share2 = (0..=100).map(|k| k as f64 / 100.0).max_by(|a, b| sure(&other, *a).total_cmp(&sure(&other, *b))).unwrap();
        let took = |v: &[&Meet]| v.iter().filter(|x| worst(x)[x.made]).count() as f64 / v.len() as f64;
        let habit = |v: &[&Meet]| v.iter().map(|x| worst(x).iter().zip(&x.moves).map(|(w, y)| if *w { y.0 as f64 } else { 0.0 }).sum::<f64>()).sum::<f64>() / v.len() as f64;
        println!("    {from} to {to} hp at stake: {} and {} turns; they took the worst for us in {:.3} and {:.3}, by habit {:.3} and {:.3}; the share that fits best {share:.2} (the other half {share2:.2}); how likely their moves were in the other half: by habit alone {:.4}, with the share {:.4}",
            half.len(), other.len(), took(&half), took(&other), habit(&half), habit(&other), sure(&other, 0.0), sure(&other, share));
    }
}

/// What a gun brings a tick: by how likely the best aim hits (between the values it was counted at), where none can by how far.
struct Rate {
    likely: Vec<(f32, f32)>,
    far: Vec<(i32, f32)>,
}
impl Rate {
    fn of(&self, p: f32, far: i32) -> f32 {
        if p <= 0.0 {
            return self.far.iter().find(|x| far <= x.0).unwrap().1;
        }
        let v = &self.likely;
        let k = v.iter().take_while(|x| x.0 <= p).count();
        if k == 0 || k == v.len() {
            return v[k.min(v.len() - 1)].1;
        }
        let ([a, x], [b, y]) = ([v[k - 1].0, v[k - 1].1], [v[k].0, v[k].1]);
        x + (y - x) * (p - a) / (b - a)
    }
}

/// What a wait of the feet says besides what they may do: 4 while the dash is far off.
fn far_off(m: &MoveMap, wait: usize) -> usize {
    4 * (m.waits[wait].dash as i32 >= victris_engine::habits::FAR_OFF) as usize
}

fn get(x: f32) -> f32 {
    if x < 0.0 { -1.0 - x } else { x }
}

/// How much oftener than its habits say the other makes a move after which a setup of ours is on it: with its dash ready, without
/// (--clear X,Y; or --walks FILE, by how far apart too, as `--steps-in --out FILE` counted it).
fn clears() -> [[f32; 7]; 2] {
    static CLEARS: std::sync::OnceLock<[[f32; 7]; 2]> = std::sync::OnceLock::new();
    *CLEARS.get_or_init(|| {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--walks") { return serde_json::from_str(&std::fs::read_to_string(&args[i + 1]).unwrap()).unwrap() }
        args.iter().position(|a| a == "--clear").map_or([[victris_engine::crossing::CLEAR; 7]; 2], |i| {
            let v: Vec<f32> = args[i + 1].split(',').map(|x| x.parse().unwrap()).collect();
            [[v[0]; 7], [v[v.len() - 1]; 7]]
        })
    })
}

fn clear_of(m: &MoveMap, a: u16, b: u16, can: usize) -> f32 {
    clears()[(can & 2 == 0) as usize][band_of(chebyshev(m.tile(a), m.tile(b)))]
}
/// The bands of `Classes`.
fn band_of(d: i32) -> usize {
    [1, 2, 4, 6, 8, 12, 99].iter().position(|x| d <= *x).unwrap()
}

/// The table's rule played out from the real boards of a kind (both by habit): by how far apart and by how long our dash still
/// takes, what each takes in `ahead` ticks by single shots, by setups there with every weapon ready, by setups that wait for one,
/// how many of these there are, and where the two then are (within 2 tiles, 3 to 4, further) beside the real places.
fn roll(m: &MoveMap, pack: &Pack, odds: &Habits, hits: &(impl Fn(usize, usize, usize, usize) -> f32 + Sync), real: &[Board], ahead: usize, table: Option<&Vec<[f32; 2]>>) {
    let (w, n) = (m.n_waits(), m.tiles.len());
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let cans: Vec<usize> = (0..w).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let paid = PAID.get().unwrap();
    let typical: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.songbird && b.ready <= 3 && b.tiles[0] != b.tiles[1]).collect();
    let nets = |a: u16, b: u16, wa: usize, wb: usize| { let ask = asks(m, [Arms::default(); 2], wa, wb); [pack.best(a as usize, b as usize, ask[0]), pack.best(b as usize, a as usize, ask[1])].map(|on| on.map_or(0.0, |on| pack.win(on).net as f64)) };
    let near = |d: i32| match d { 1 | 2 => 0, 3 | 4 => 1, 5..=7 => 2, _ => 3 };
    // the same rates on the way they really went: single shots, setups ready, setups waiting (to us, to them), and how many of these
    let by_tick: std::collections::HashMap<(usize, usize, usize), usize> = real.iter().enumerate().map(|(i, b)| ((b.game, b.when.1, b.when.0), i)).collect();
    let rate = |b: &Board| -> [f64; 8] {
        let mut s = [0.0; 8];
        if b.inside || b.tiles[0] == b.tiles[1] { return s }
        let ([a, c], [wa, wc]) = (b.tiles, b.waits);
        let (p, q) = (m.place(a), m.place(c));
        let net = nets(a, c, wa, wc);
        let v = WAITING.get().unwrap();
        let c = [v[(p * n + q) * w + wc], v[((n + q) * n + p) * w + wa]].map(|x| x as f64);
        let wait = paid.waits(c);
        let first = if net[0] > 0.0 { 0 } else { 1 };
        let on = if net[0].max(net[1]) > 0.0 { paid.ready_at(first, c) } else { 0.0 };
        let hp = paid.played_at(c, net, [0.0; 2], [false; 2]);
        (0..2).for_each(|z| s[2 + z] = on * hp[z]);
        for z in 0..2 {
            let hp = paid.other_at(z, c, [0.0; 2], [false; 2]);
            (0..2).for_each(|y| s[4 + y] += (1.0 - on) * wait[z] * hp[y]);
        }
        let none = (1.0 - on) * (1.0 - wait[0] - wait[1]).max(0.0);
        (s[0], s[1]) = (none * 2.0 * hits(0, p, q, wc) as f64, none * 2.0 * hits(1, q, p, wa) as f64);
        (s[6], s[7]) = (on, (1.0 - on) * (wait[0] + wait[1]));
        s
    };
    let slot: Vec<usize> = (0..SOON.len()).filter(|z| SOON[*z] <= ahead).collect();
    // (--from TICK: only boards from then on: at first every weapon is ready)
    let from_tick = { let v: Vec<String> = std::env::args().collect(); v.iter().position(|a| a == "--from").map_or(0, |i| v[i + 1].parse().unwrap()) };
    for far in 0..3 {
        for (from, to) in [(0, 0), (1, 3), (4, 6), (7, 9), (10, 12)] {
            let of: Vec<&Board> = real.iter().filter(|b| b.when.0 as usize >= from_tick && b.power == 0 && b.songbird && !b.inside && b.tiles[0] != b.tiles[1] && b.hp[0].min(b.hp[1]) >= 70.0 && near(chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]))) == far && (from..=to).contains(&(m.waits[b.waits[0]].dash as i32))).collect();
            let times = (60_000 / of.len().max(1)).clamp(1, 400) / if table.is_some() { 4 } else { 1 };
            let times = times.max(1);
            // singles, ready setups, waiting setups (hp to us, to them), their number, then the places after each of `SOON`
            let sums = parallel(of.len(), |i| {
                let (mut s, mut at) = ([0f64; 10], vec![[0f64; 4]; SOON.len()]);
                let mut seed = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(i as u64 + 1) | 1;
                let of_one = of[i];
                let mut any = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
                for _ in 0..times {
                    let ([mut a, mut b], [mut wa, mut wb]) = (of[i].tiles, of[i].waits);
                    let mut gone = false;
                    let mut t = 0;
                    while t < ahead {
                        let by = 0.98f64.powi(t as i32);
                        let (p, q) = (m.place(a), m.place(b));
                        let net = nets(a, b, wa, wb);
                        let c = WAITING.get().unwrap();
                        let c = [c[(p * n + q) * w + wb], c[((n + q) * n + p) * w + wa]].map(|x| x as f64);
                        let wait = paid.waits(c);
                        let first = if net[0] > 0.0 { 0 } else { 1 };
                        let (mut hp, mut kind, mut whose) = ([0.0; 2], 0, first);
                        if net[0].max(net[1]) > 0.0 && any() < paid.ready_at(first, c) {
                            (hp, kind) = (paid.played_at(c, net, [0.0; 2], [false; 2]), 1);
                        } else {
                            let x = any();
                            for q in 0..2 { if (if q == 0 { 0.0..wait[0] } else { wait[0]..wait[0] + wait[1] }).contains(&x) { (hp, kind, whose) = (paid.other_at(q, c, [0.0; 2], [false; 2]), 2, q) } }
                        }
                        if kind == 0 { hp = [2.0 * hits(0, p, q, wb) as f64, 2.0 * hits(1, q, p, wa) as f64] }
                        (0..2).for_each(|z| s[2 * kind + z] += by * hp[z]);
                        s[6 + kind] += 1.0;
                        // (a setup takes some ticks, and so does a tick after which one holds the other: 6 on average)
                        t += if kind > 0 { (paid.long(whose, c) + any()) as usize } else if any() < (1.0 - paid.keeps(c)) / 0.114 { 7 } else { 1 };
                        if kind > 0 && any() > paid.here as f64 {
                            let x = typical[(any() * typical.len() as f64) as usize];
                            ((a, b), (wa, wb)) = (x.tiles.into(), x.waits.into());
                            gone = true;
                        }
                        let step = |a: u16, x: usize, p: &dyn Fn(usize) -> f64, any: &mut dyn FnMut() -> f64| {
                            let v: Vec<(usize, usize, f64)> = (0..GOS).filter_map(|g| Some((g, m.may(a, x, g)?, p(g)))).collect();
                            let mut x = any() * v.iter().map(|x| x.2).sum::<f64>();
                            for y in &v { x -= y.2; if x <= 0.0 { return (y.0, y.1) } }
                            (v[v.len() - 1].0, v[v.len() - 1].1)
                        };
                        let (p, q) = (m.place(a), m.place(b));
                        let played = table.filter(|_| a != b).and_then(|now| {
                            let of = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); now[((wa * w + wb) * m.homes.len() + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))] };
                            let (goes, worth, _) = worths(m, odds, &Board { tiles: [a, b], waits: [wa, wb], made: [0, 0], ..of_one.clone() }, 0.35, &|x| cans[x], &of)?;
                            let x = goes[(0..goes.len()).max_by(|i, j| worth[*i].total_cmp(&worth[*j])).unwrap()];
                            let wa2 = m.may(a, wa, x)?;
                            let worst = (any() < 0.35).then(|| (0..GOS).filter_map(|g| { let to = m.may(b, wb, g)?; let (a2, b2) = m.after(a, b, x, g); let [g2, l2] = of(a2, b2, wa2, to); Some((g, to, get(g2) - l2)) }).min_by(|x, y| x.2.total_cmp(&y.2)).unwrap());
                            Some((x, wa2, worst.map(|x| (x.0, x.1))))
                        });
                        let (x, wa2) = if let Some((x, wa2, _)) = played { (x, wa2) } else { step(a, wa, &|g| if cans[wa] == 0 { 1.0 } else { odds.us(cans[wb] | far_off(m, wb), q, cans[wa], g)[p] as f64 }, &mut any) };
                        let (y, wb2) = if let Some((_, _, Some(y))) = played { y } else { step(b, wb, &|g| {
                            let habit = if cans[wb] == 0 { 1.0 } else { odds.them(cans[wa] | far_off(m, wa), p, cans[wb], g)[q] as f64 };
                            let Some(to) = m.may(b, wb, g) else { return 0.0 };
                            let (a2, b2) = m.after(a, b, x, g);
                            if a2 != b2 && nets(a2, b2, wa2, to)[0] > 0.0 { habit * clear_of(m, a, b, cans[wb]) as f64 } else { habit }
                        }, &mut any) };
                        ((a, b), (wa, wb)) = (m.after(a, b, x, y), (wa2, wb2));
                        if let Some(z) = SOON.iter().position(|x| *x == t).filter(|_| !gone) { at[z][0] += 1.0; at[z][1 + near(chebyshev(m.tile(a), m.tile(b))).min(2)] += 1.0 }
                    }
                }
                (s, at)
            });
            let k = (of.len() * times).max(1) as f64;
            let s = sums.iter().fold([0f64; 10], |mut s, x| { (0..10).for_each(|i| s[i] += x.0[i]); s }).map(|x| x / k);
            let really = |q: usize| { let z = SOON.iter().position(|x| *x == ahead).unwrap(); let v: Vec<f64> = of.iter().filter_map(|b| b.soon[z].map(|t| t.took[q] as f64)).collect(); v.iter().sum::<f64>() / v.len().max(1) as f64 };
            println!("{} apart, our dash {from} to {to}: {} boards; off us by the rule {:.2} (single shots {:.2}, setups ready {:.2}, waiting {:.2}), really {:.2}; off songbird {:.2} ({:.2}, {:.2}, {:.2}), really {:.2}; setups begun {:.2} ready, {:.2} waiting",
                ["1 to 2", "3 to 4", "5 to 7"][far], of.len(), s[1] + s[3] + s[5], s[1], s[3], s[5], really(1), s[0] + s[2] + s[4], s[0], s[2], s[4], really(0), s[7], s[8]);
            // (the moves in the first tick: by habit and really, where no setup is on)
            let (mut k, mut said, mut did) = (0.0, [[0f64; 5]; 2], [[0f64; 5]; 2]);
            for b in of.iter().filter(|b| nets(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]) == [0.0; 2]) {
                k += 1.0;
                let (p, q) = (m.place(b.tiles[0]), m.place(b.tiles[1]));
                let d = |a: u16, c: u16| chebyshev(m.tile(a), m.tile(c));
                for z in 0..2 {
                    let (from, other, x) = (b.tiles[z], b.tiles[1 - z], b.waits[z]);
                    let v: Vec<(usize, f64, i32)> = (0..GOS).filter(|g| m.may(from, x, *g).is_some()).map(|g| {
                        let p = if cans[x] == 0 { 1.0 } else if z == 0 { odds.us(cans[b.waits[1]] | far_off(m, b.waits[1]), q, cans[x], g)[p] as f64 } else { odds.them(cans[b.waits[0]] | far_off(m, b.waits[0]), p, cans[x], g)[q] as f64 };
                        (g, p, d(m.after(from, other, g, 0).0, other) - d(from, other))
                    }).collect();
                    let all: f64 = v.iter().map(|x| x.1).sum();
                    for (g, p, far) in v {
                        for (to, p) in [(&mut said, p / all), (&mut did, (g == b.made[z]) as u8 as f64)] {
                            to[z][0] += if g == 0 { p } else { 0.0 };
                            to[z][1] += if g > 8 { p } else { 0.0 };
                            to[z][2] += if far > 0 { p } else { 0.0 };
                            to[z][3] += if far < 0 { p } else { 0.0 };
                            to[z][4] += p * far as f64;
                        }
                    }
                }
            }
            for z in 0..2 { println!("      {} move, {k:.0} boards without a setup, by habit / really: stands {:.3} / {:.3}, dashes {:.3} / {:.3}, away {:.3} / {:.3}, nearer {:.3} / {:.3}, tiles further {:+.3} / {:+.3}", ["our", "their"][z], said[z][0] / k, did[z][0] / k, said[z][1] / k, did[z][1] / k, said[z][2] / k, did[z][2] / k, said[z][3] / k, did[z][3] / k, said[z][4] / k, did[z][4] / k) }
            let way = of.iter().fold([0f64; 9], |mut s, b| {
                for t in 0..ahead {
                    if let Some(i) = by_tick.get(&(b.game, b.when.1, b.when.0 + t)) {
                        let x = rate(&real[*i]);
                        (0..8).for_each(|z| s[z] += if z < 6 { 0.98f64.powi(t as i32) } else { 1.0 } * x[z]);
                        s[8] += !real[*i].inside as u8 as f64;
                    }
                }
                s
            }).map(|x| x / of.len().max(1) as f64);
            println!("      by the rates on the way they really went: off us {:.2} (single shots {:.2}, setups ready {:.2}, waiting {:.2}), off songbird {:.2} ({:.2}, {:.2}, {:.2}); setups {:.2} ready, {:.2} waiting; {:.1} of the ticks free",
                way[1] + way[3] + way[5], way[1], way[3], way[5], way[0] + way[2] + way[4], way[0], way[2], way[4], way[6], way[7], way[8]);
            let line: Vec<String> = slot.iter().map(|z| {
                let r = sums.iter().fold([0f64; 4], |s, x| [0, 1, 2, 3].map(|i| s[i] + x.1[*z][i]));
                let v: Vec<usize> = of.iter().filter_map(|b| b.soon[*z].and_then(|t| t.at).filter(|t| t.0[0] != t.0[1]).map(|t| near(chebyshev(m.tile(t.0[0]), m.tile(t.0[1]))).min(2))).collect();
                let share = |k: usize| v.iter().filter(|x| **x == k).count() as f64 / v.len().max(1) as f64;
                format!("{}: {:.2} {:.2} {:.2} / {:.2} {:.2} {:.2}", SOON[*z], r[1] / r[0], r[2] / r[0], r[3] / r[0], share(0), share(1), share(2))
            }).collect();
            println!("      after so many ticks within 2, 3 to 4, further, by the rule / really: {}", line.join("; "));
        }
    }
}

fn classes_of(v: &serde_json::Value) -> victris_movegpu::Classes {
    let of: Vec<Vec<Vec<f32>>> = serde_json::from_value(v["of"].clone()).unwrap();
    victris_movegpu::Classes { of: [0, 1].map(|q| std::array::from_fn(|c| std::array::from_fn(|i| of[q][c][i]))), slope: serde_json::from_value(v["slope"].clone()).unwrap(), after: serde_json::from_value(v["after"].clone()).unwrap() }
}

fn read_paid(file: Option<&str>) -> Paid {
    *PAID.get_or_init(|| file.map_or(Paid::COLUMNS, |f| {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let mut v = v;
        // (--here X: `Paid::here`, with nothing on top of what comes after)
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--here") {
            v["paid"]["here"] = serde_json::json!(args[i + 1].parse::<f32>().unwrap());
            v["paid"]["after"] = serde_json::json!([[1.0, 1.0], [1.0, 1.0]]);
        }
        let get = |k: &str| v["paid"][k].clone();
        Paid { ours: serde_json::from_value(get("ours")).unwrap(), theirs: serde_json::from_value(get("theirs")).unwrap(), cost: serde_json::from_value(get("cost")).unwrap(), after: serde_json::from_value(get("after")).unwrap(), ready: serde_json::from_value(get("ready")).unwrap_or([1.0; 2]), other: serde_json::from_value(get("other")).unwrap_or([0.0; 2]), here: serde_json::from_value(get("here")).unwrap_or(0.0), classes: (!get("classes").is_null()).then(|| &*Box::leak(Box::new(classes_of(&get("classes"))))) }
    }))
}

/// Both numbers with power-ups on the board: first with one there (on a map that only knows the left-right mirror), then with both.
/// Each then goes back 20 ticks: they come in so many. Written as OUT-one-K and OUT-both-K: by position (as `block` has them) what
/// it adds to the table for nobody, what we get and what they get, i8, 1/4 hp (one) or 1/2 hp (both).
#[allow(clippy::too_many_arguments)]
fn pads(e: &Engine, m: &MoveMap, pack: &Pack, what: victris_engine::map::PadKind, gain: [f32; 2], missing: &[f32], odds_at: impl Fn(u32, usize) -> Habits, three: &[f32], real: &[Board], from: &str, to: &str, answer: Answer, paid: Paid) {
    let (w, n) = (m.n_waits(), m.tiles.len());
    let power: Vec<u16> = e.map.pads.iter().filter(|d| d.kind == what).map(|d| m.tile_at(d.pos)).collect();
    let half = MoveMap::new(e, |k| !k.y);
    let health = what == victris_engine::map::PadKind::Health;
    println!("{} on {:?}; {} homes with both mirrors, {} with one", if health { "health pads" } else { "power-ups" }, power.iter().map(|p| m.tile(*p)).collect::<Vec<_>>(), m.homes.len(), half.homes.len());
    // a table by position of a map with other mirrors
    let at = |m: &MoveMap, a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * m.homes.len() + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
    let anew = |to: &MoveMap, of: &(dyn Fn(u16, u16, usize, usize) -> [f32; 2] + Sync)| -> Vec<[f32; 2]> {
        let homes = to.homes.len();
        parallel(w * w * homes, |i| { let (x, a) = (i / homes, to.homes[i % homes]); to.tiles.iter().map(|b| if a == *b { [0.0; 2] } else { of(a, *b, x / w, x % w) }).collect::<Vec<_>>() }).concat()
    };
    let read = |name: &str| -> Vec<[f32; 2]> {
        let b = std::fs::read(format!("{from}-{name}.still")).unwrap();
        let (homes, k) = (m.homes.len(), m.homes.len() * w * w * n);
        (0..k).map(|i| {
            let (x, h) = (i % (homes * n), i / (homes * n));
            let j = ((x / n) * w * w + h) * n + x % n;
            let [g, l] = [0, 1].map(|z| u16::from_le_bytes([b[2 * (z * k + j)], b[2 * (z * k + j) + 1]]) as f32);
            [if b[4 * k + j] == 255 { -1.0 - g } else { g }, l]
        }).collect()
    };
    // (a health pad: nothing changes but that the one who takes it has its hp, `gain`, on its number)
    let took = if health {
        let more = |z: usize| read("nobody").into_iter().map(|mut x| { x[z] += if z == 0 && x[0] < 0.0 { -gain[z] * PER_HP } else { gain[z] * PER_HP }; x }).collect::<Vec<_>>();
        [more(0), more(1), read("nobody")]
    } else {
        [read("ours-50"), read("theirs-50"), read("nobody")]
    };
    let plain = |x: [f32; 2]| [get(x[0]), x[1]];
    let whole = m;
    // what one that is there adds, by position of `half` (the first of the two), then what both add, by position of `m`
    let mut one: Vec<[f32; 2]> = Vec::new();
    for both in [false, true] {
        let m = if both { whole } else { &half };
        let there: u32 = if both { 3 } else { 1 };
        let mine: Vec<Vec<[f32; 2]>> = took.iter().map(|t| if both { t.clone() } else { anew(m, &|a, b, x, y| t[at(whole, a, b, x, y)]) }).collect();
        let nobody = &mine[2];
        // (the second one there: the first in the top-bottom mirror)
        let left: Vec<Vec<[f32; 2]>> = if both { (0..2).map(|k| anew(m, &|a, b, x, y| { let by = |t| m.image(t, victris_engine::movemap::Mirror { x: false, y: k == 1 }); one[at(&half, by(a), by(b), x, y)] })).collect() } else { vec![Vec::new(), Vec::new()] };
        let form = Form { fade: 0.98, hp: PER_HP, fine: true, paid, clear: clears(), pads: if both { [power[0], power[1]] } else { [power[0], u16::MAX] }, ..Form::default() };
        let mut g = MoveGpu::open_as(m, false, form).unwrap();
        g.setups(pack);
        let odds = odds_at(there, 0);
        g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
        let hits = |i: usize, a: usize, b: usize, x: usize| victris_movegpu::half(three[((i * n + a) * n + b) * w + x] / 2.0);
        g.shots([&|a, b, x| hits(0, a, b, x), &|a, b, x| hits(1, a, b, x)]);
        waiting(&mut g, m.tiles.len(), m.n_waits());
        g.pass_begin(0).unwrap();
        g.pads([&mine[0], &mine[1], &mine[2]], [&left[0], &left[1]]);
        g.pass_from(nobody);
        // (with no pad there, and by the habits then, the table without one must stay as it is, else this rule isn't the one it was
        // made by)
        {
            let plain_odds = odds_at(0, 0);
            g.all_habits(|set, seen, can, go, b| plain_odds.sets[set].of(seen, can, go)[b]);
            let typical: Vec<usize> = real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= 3 && b.game % 2 == 1).map(|b| at(m, b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])).collect();
            let mean = typical.iter().map(|i| plain(nobody[*i])).fold([0f64; 2], |s, x| [s[0] + x[0] as f64, s[1] + x[1] as f64]).map(|x| (x / typical.len() as f64) as f32);
            g.pass(0, answer, 1, false, false, mean).unwrap();
            let far = g.both()[0].iter().zip(nobody).filter(|(x, y)| { let (x, y) = (plain(**x), plain(**y)); ((x[0] - x[1]) - (y[0] - y[1])).abs() > 0.02 * PER_HP }).count();
            println!("with none there {far} differences of {} move by more than 0.02 hp in a tick", nobody.len());
            assert!(far < nobody.len() / 1000, "the table without a pad is by another rule");
            g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
            g.pass_from(nobody);
        }
        // (what comes after a setup: the mean over the real places, all ticks of the games)
        let typical: Vec<usize> = real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= 3 && b.game % 2 == 1).map(|b| at(m, b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])).collect();
        let later = |now: &[[f32; 2]]| typical.iter().map(|i| plain(now[*i])).fold([0f64; 2], |s, x| [s[0] + x[0] as f64, s[1] + x[1] as f64]).map(|x| (x / typical.len() as f64) as f32);
        let bare = later(nobody);
        let (t, mut after, mut held, mut ms) = (Instant::now(), bare, false, 0.0);
        g.there = there;
        for k in 1..=60 {
            // (both by their habits: there is no move to hold)
            ms += g.pass(0, answer, 8, held && answer != Answer::Habit, false, after).unwrap();
            let [now, then] = g.both();
            let mut large = [0f32; 3];
            for (x, y) in now.iter().zip(then) {
                let ([a, b], [c, d]) = (plain(*x), plain(*y));
                for (z, off) in [a - c, b - d, (a - b) - (c - d)].iter().enumerate() {
                    large[z] = large[z].max(off.abs() / PER_HP);
                }
            }
            let was = std::mem::replace(&mut after, later(now));
            let still = (0..2).all(|z| (after[z] - was[z]).abs() <= 0.01 * PER_HP);
            if held && still && large.iter().all(|x| *x <= 0.01) || k == 60 {
                println!("{} there: {} ticks, the last changed what we get by {:.3} hp at most, what they get by {:.3}, the difference by {:.3} ({ms:.0} ms on the GPU, {:.1?} in all)", there.count_ones(), 8 * k, large[0], large[1], large[2], t.elapsed());
                break;
            }
            held |= still && large[2] <= 0.01;
        }
        // where a move leads by the engine's rules: a step has what it lands on, a dash all it enters, one that stands on it has it
        let pads = &power[..there.count_ones() as usize];
        let enters = |from: u16, to: u16, go: usize| {
            let (mut p, mut out, mut n) = (m.tile(from), (0u32, 0), 0);
            let on = |p: [i32; 2]| pads.iter().position(|x| m.tile(*x) == p).map_or(0, |i| 1u32 << i);
            if go == 0 { out = (on(p), 0) }
            while go > 0 && p != m.tile(to) {
                p = [0, 1].map(|z| p[z] + victris_engine::geom::DIR_VEC[(go - 1) % 8][z]);
                n += 1;
                if on(p) != 0 { out = (on(p), if go < 9 { 99 } else { n }) }
            }
            out
        };
        let turn = |from: [u16; 2], to: [u16; 2], goes: [usize; 2], i: usize, stands: bool| -> Option<[f32; 2]> {
            // (dashes come before steps, tile by tile; where both enter the same one the first has it)
            let [(mut a, x), (mut b, y)] = [0, 1].map(|z| enters(from[z], to[z], goes[z]));
            if a & b != 0 { if x < y { b = 0 } else { a = 0 } }
            if a | b == 0 { return None }
            let _ = stands;
            let first = mine[if a != 0 { 0 } else { 1 }][i];
            let mut v = plain(first);
            if a != 0 && b != 0 { (0..2).for_each(|z| v[z] += plain(mine[1][i])[z] - plain(mine[2][i])[z]) }
            // (which one is left, as seen from the home the place `i` stands for)
            for k in (0..pads.len()).filter(|k| (a | b) >> k & 1 == 0) {
                let flips = m.home_of(to[0]).1.y;
                (0..2).for_each(|z| v[z] += left[if flips { 1 - k } else { k }][i][z]);
            }
            Some([if first[0] < 0.0 { -1.0 - v[0] } else { v[0] }, v[1]])
        };
        let [now, then] = g.both();
        once_more_by(m, pack, &odds, &hits, now, then, g.best_goes(), g.answers(), 0, 15, answer, after, turn);
        let add = |now: &[[f32; 2]]| -> Vec<[f32; 2]> { now.iter().zip(nobody).map(|(x, y)| { let (x, y) = (plain(*x), plain(*y)); [x[0] - y[0], x[1] - y[1]] }).collect() };
        let homes = m.homes.len();
        // (in a byte: a quarter of a hp a step for one, a half for both: health is worth up to 32 hp, two of them more)
        let steps = if both { 2.0 } else { 4.0 };
        let write = |k: usize, add: &[[f32; 2]]| {
            // (what doesn't fit is moved for both alike: the difference, which decides the move, stays)
            let room = 127.0 / steps * PER_HP;
            let fits: Vec<[f32; 2]> = add.iter().map(|x| {
                let by = (x[0].max(x[1]) - room).max(0.0) + (x[0].min(x[1]) + room).min(0.0);
                x.map(|x| x - by)
            }).collect();
            let over = fits.iter().flatten().filter(|x| (*x / PER_HP * steps).abs() > 127.5).count();
            let moved = add.iter().zip(&fits).filter(|(x, y)| x != y).count();
            let most = add.iter().flatten().fold(0f32, |x, y| x.max(y.abs())) / PER_HP;
            println!("  in the file {} hp a step; the most {most:.2} hp; {moved} places moved for both alike to fit{}", 1.0 / steps, if over > 0 { format!("; {over} numbers don't fit in a byte") } else { String::new() });
            let every = || (0..homes).flat_map(|h| (0..w * w).flat_map(move |x| (0..n).map(move |b| (x * homes + h) * n + b)));
            let bytes: Vec<u8> = (0..2).flat_map(|z| every().map(move |i| (i, z))).flat_map(|(i, z)| ((fits[i][z] / PER_HP * steps).round().clamp(-127.0, 127.0) as i8).to_le_bytes()).collect();
            std::fs::write(format!("{to}-{}-{k}.add", if both { "both" } else { "one" }), bytes).unwrap();
        };
        let mut news = add(now);
        if both {
            // is it the sum of what each adds?
            let mut off: [Vec<f32>; 2] = Default::default();
            for i in &typical { (0..2).for_each(|z| off[z].push((news[*i][z] - left[0][*i][z] - left[1][*i][z]) / PER_HP)); }
            println!("both there less one and one: we get {}\n                             they get {}", spread(off[0].clone()), spread(off[1].clone()));
        }
        g.there = 0;
        // (--before K: up to K ticks before they come)
        let before = std::env::args().skip_while(|a| a != "--before").nth(1).map_or(20, |x| x.parse().unwrap());
        for k in 0..=before {
            if k > 0 {
                g.pass(0, answer, 1, false, false, after).unwrap();
                after = later(g.both()[0]);
                news = add(g.both()[0]);
            }
            println!("{} in {k:>2} ticks: on the real places what we get {}\n                                      what they get {}", if both { "both" } else { "one" }, spread(typical.iter().map(|i| news[*i][0] / PER_HP).collect()), spread(typical.iter().map(|i| news[*i][1] / PER_HP).collect()));
            write(k, &news);
            if health && k == 0 {
                // the real positions in which the same ones lie there and no power-up, and both miss about as much: how often each
                // really had them first, 0.98 for every tick until then
                let bits = if both { 3 } else { 1 };
                for (name, near) in [("missing about as much", 0.2), ("all", 2.0)] {
                    let mut c = [0f64; 5];
                    for b in real.iter().filter(|b| b.songbird && b.power == 0 && b.tiles[0] != b.tiles[1] && b.lies & 3 == bits && b.lies >> 2 == 0 && !b.inside) {
                        if (0..2).any(|z| ((1.0 - b.hp[z] as f32 / e.rules.max_hp as f32) - missing[z]).abs() > near) { continue }
                        let i = at(m, b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]);
                        for (z, x) in [1.0, b.first[0], b.first[1], news[i][0] / PER_HP / gain[0].max(0.01), news[i][1] / PER_HP / gain[1].max(0.01)].iter().enumerate() { c[z] += *x as f64 }
                    }
                    println!("  {} real positions, {name}: we really took {:.3}, they {:.3}; by the table {:.3} and {:.3}", c[0], c[1] / c[0], c[2] / c[0], c[3] / c[0], c[4] / c[0]);
                }
            }
            // the real positions so many ticks before they first come: what came of them, by the table for nobody and by this one
            if both && !health {
                let first = e.rules.pickups.as_ref().unwrap().first_spawn as usize;
                let v: Vec<([f64; 2], [f64; 2], [f64; 2])> = real.iter().filter(|b| b.songbird && b.power == 0 && b.when.0 + k == first && b.tiles[0] != b.tiles[1]).map(|b| {
                    let i = at(m, b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]);
                    let bare = plain(nobody[i]).map(|x| (x / PER_HP) as f64);
                    (b.dealt.map(|x| x as f64), bare, [0, 1].map(|z| bare[z] + (news[i][z] / PER_HP) as f64))
                }).collect();
                let c = v.len() as f64;
                let mean = |f: &dyn Fn(&([f64; 2], [f64; 2], [f64; 2])) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / c;
                // (how far the two go along with each other, and a hp of the table in hp of the games)
                let along = |f: &dyn Fn(&([f64; 2], [f64; 2], [f64; 2])) -> f64, g: &dyn Fn(&([f64; 2], [f64; 2], [f64; 2])) -> f64| {
                    let (a, b) = (mean(f), mean(g));
                    let (xy, xx, yy) = (mean(&|x| (f(x) - a) * (g(x) - b)), mean(&|x| (f(x) - a).powi(2)), mean(&|x| (g(x) - b).powi(2)));
                    format!("{:.2}, {:.2} (+-{:.2})", xy / (xx * yy).sqrt(), xy / xx, (yy / xx / c).sqrt())
                };
                let really = |x: &([f64; 2], [f64; 2], [f64; 2])| x.0[0] - x.0[1];
                println!("    {} real games {k} ticks before: we took {:.1}, they {:.1}; for nobody {:.1} and {:.1}, with the power-ups {:.1} and {:.1}; the difference goes along with the game's: for nobody {}, with them {}", v.len(), mean(&|x| x.0[0]), mean(&|x| x.0[1]), mean(&|x| x.1[0]), mean(&|x| x.1[1]), mean(&|x| x.2[0]), mean(&|x| x.2[1]), along(&|x| x.1[0] - x.1[1], &really), along(&|x| x.2[0] - x.2[1], &really));
            }
            if k == 0 && !both { one = news.clone() }
        }
        let _ = bare;
    }
}

fn steps_in(m: &MoveMap, pack: &Pack, odds: &Habits, real: &[Board]) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    // by who moves (0 songbird into ours, 1 the others into songbird's), by how long its dash still takes, by whether the setup is
    // on with the weapons as they really are: moves by the odds, really made; turns
    let mut sum = [[[[0f64; 3]; 2]; 5]; 2];
    let mut far = [[[0f64; 3]; 6]; 2];
    let mut each = [[[[0f64; 3]; 7]; 2]; 2];
    for b in real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && b.when.0 >= 60) {
        // (the first of the two is the one whose setup it is)
        let who = !b.songbird as usize;
        let ([a, t], [wa, wb]) = (b.tiles, b.waits);
        let Some(wa2) = m.may(a, wa, b.made[0]) else { continue };
        let goes: Vec<(usize, usize)> = (0..GOS).filter_map(|y| Some((y, m.may(t, wb, y)?))).collect();
        if goes.len() < 2 || !goes.iter().any(|x| x.0 == b.made[1]) { continue }
        let (from, to) = (m.place(a), m.place(t));
        let p: Vec<f64> = goes.iter().map(|(y, _)| if who == 0 { odds.them(can(wa) | far_off(m, wa), from, can(wb), *y)[to] } else { odds.us(can(wa) | far_off(m, wa), from, can(wb), *y)[to] } as f64).collect();
        let all: f64 = p.iter().sum();
        let on = |y: usize, wb2: usize, arms: [Arms; 2]| {
            let (a2, b2) = m.after(a, t, b.made[0], y);
            pack.best(a2 as usize, b2 as usize, victris_movegpu::asks(m, arms, wa2, wb2)[0]).is_some_and(|on| pack.win(on).net > 0.0)
        };
        let dash = match m.waits[wb].dash { 0 => 0, 1..=3 => 1, 4..=6 => 2, 7..=9 => 3, _ => 4 };
        let d = far_class(chebyshev(m.tile(a), m.tile(t)));
        for ((y, wb2), p) in goes.iter().zip(&p) {
            if !on(*y, *wb2, [Arms::default(); 2]) { continue }
            let really = on(*y, *wb2, b.arms) as usize;
            let made = (*y == b.made[1]) as u8 as f64;
            for c in [&mut sum[who][dash][really], &mut far[who][d], &mut each[who][(dash > 0) as usize][band_of(chebyshev(m.tile(a), m.tile(t)))]] { *c = [c[0] + p / all, c[1] + made, c[2] + 1.0] }
        }
    }
    // (--out FILE: songbird's, with ten moves by the odds put to each so that a few don't decide)
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--out") {
        std::fs::write(&args[i + 1], serde_json::to_string(&[0, 1].map(|k| each[0][k].map(|x| ((x[1] + 10.0) / (x[0] + 10.0)) as f32))).unwrap()).unwrap();
    }
    for who in 0..2 {
        println!("{}:", ["songbird into our setups", "the others into songbird's"][who]);
        for (dash, name) in ["ready", "back in 1 to 3", "4 to 6", "7 to 9", "just dashed"].iter().enumerate() {
            let [x, y] = sum[who][dash];
            println!("  dash {name}: by the odds {:.0}, really {:.0} ({:.2}); where a weapon waits {:.2}, where it is really on {:.2}", x[0] + y[0], x[1] + y[1], (x[1] + y[1]) / (x[0] + y[0]), x[1] / x[0], y[1] / y[0]);
        }
        for (k, name) in ["ready", "not ready"].iter().enumerate() {
            println!("  dash {name}, by how far apart: {}", each[who][k].iter().zip([1, 2, 4, 6, 8, 12, 99]).map(|(x, d)| format!("{d} or less {:.2} ({:.0})", x[1] / x[0], x[0])).collect::<Vec<_>>().join(", "));
        }
        println!("  by how far apart: {}", far[who].iter().zip(FAR).map(|(x, d)| format!("{d} or less {:.2} ({:.0})", x[1] / x[0], x[0])).collect::<Vec<_>>().join(", "));
    }
}

/// By how far apart and how long our dash still takes, theirs ready: what the table says of the real positions from tick 60 on, and
/// what then came in the games in 12 ticks and to their end (0.98 of a hp for every tick later).
fn by_distance(m: &MoveMap, real: &[Board], of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    let mut sum = [[[0f64; 7]; 7]; 4];
    for b in real.iter().filter(|b| b.power == 0 && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 50.0)) {
        let [x, y] = b.waits.map(|w| m.waits[w].dash);
        let Some(then) = b.soon[4] else { continue };
        if y > 0 {
            continue;
        }
        let k = if x == 0 { 0 } else if x <= 3 { 1 } else if x <= 6 { 2 } else { 3 };
        let v = of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]);
        let s = &mut sum[k][band_of(chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1])))];
        for (s, x) in s.iter_mut().zip([1.0, get(v[0]) / PER_HP, v[1] / PER_HP, then.took[0], then.took[1], b.dealt[0], b.dealt[1]]) {
            *s += x as f64;
        }
    }
    for (k, name) in ["ready", "back in 1 to 3", "in 4 to 6", "in 7 and more"].iter().enumerate() {
        println!("our dash {name}, theirs ready:");
        for (s, d) in sum[k].iter().zip([1, 2, 4, 6, 8, 12, 99]) {
            let n = s[0].max(1.0);
            println!("  {d:2} or less: {:7.0}; the table: we get {:5.1}, they {:5.1}, the difference {:+5.2}; in 12 ticks: we {:5.1}, they {:5.1}, {:+5.2}; to the end: we {:5.1}, they {:5.1}, {:+5.2}", s[0], s[1] / n, s[2] / n, (s[1] - s[2]) / n, s[3] / n, s[4] / n, (s[3] - s[4]) / n, s[5] / n, s[6] / n, (s[5] - s[6]) / n);
        }
    }
}

/// What it is worth to be seen, at the same distance and with the same dashes: by the table, and what came in the real games
/// (seen less hidden, a turn's error by whole games).
fn seen(e: &Engine, m: &MoveMap, real: &[Board], of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    // by our dash, their dash, the band: by game, by hidden or seen, how many and the sums
    let calm = std::env::args().any(|a| a == "--calm");
    for who in [true, false] {
    let mut sum = std::collections::BTreeMap::<(usize, usize, usize), std::collections::HashMap<usize, [[f64; 4]; 2]>>::new();
    for b in real.iter().filter(|b| b.power == 0 && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 50.0) && b.songbird == who && (b.calm || !calm)) {
        let Some(then) = b.soon[4] else { continue };
        let [x, y] = b.waits.map(|w| match m.waits[w].dash { 0 => 0, 1..=6 => 1, _ => 2 });
        let [p, q] = b.tiles.map(|t| m.tile(t));
        let v = of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]);
        let to = [1.0, ((get(v[0]) - v[1]) / PER_HP) as f64, (then.took[0] - then.took[1]) as f64, (b.dealt[0] - b.dealt[1]) as f64];
        let s = &mut sum.entry((x, y, band_of(chebyshev(p, q)))).or_default().entry(b.game).or_insert([[0.0; 4]; 2])[e.map.has_line_of_sight(p, q) as usize];
        for (s, x) in s.iter_mut().zip(to) {
            *s += x;
        }
    }
    println!("{}: seen less hidden, by our dash (0 ready, 1: 1 to 6 ticks, 2: 7 and more), theirs, how far:", if who { "songbird" } else { "the others" });
    for ((x, y, d), by) in &sum {
        let mean = |leave: Option<usize>| {
            let mut s = [[0f64; 4]; 2];
            by.iter().filter(|(g, _)| Some(**g) != leave).for_each(|(_, v)| (0..2).for_each(|i| (0..4).for_each(|j| s[i][j] += v[i][j])));
            ([1, 2, 3].map(|j| s[1][j] / s[1][0].max(1.0) - s[0][j] / s[0][0].max(1.0)), [s[0][0], s[1][0]])
        };
        let (all, n) = mean(None);
        if n[0] < 200.0 || n[1] < 200.0 {
            continue;
        }
        let mut off = [0f64; 3];
        for g in by.keys() {
            let x = mean(Some(*g)).0;
            (0..3).for_each(|j| off[j] += (x[j] - all[j]).powi(2));
        }
        println!("  {x} {y} {:2} or less: hidden {:6} seen {:6}; the table {:+5.2}; in 12 ticks {:+5.2} (+-{:.2}); to the end {:+5.2} (+-{:.2})", [1, 2, 4, 6, 8, 12, 99][*d], n[0], n[1], all[0], all[1], off[1].sqrt(), all[2], off[2].sqrt());
    }
    }
}

/// How far ahead the first is, by how far apart, for the power-ups and the dashes: by its own table, by the other's, by the mean of
/// both, and what came in 12 ticks and to the end of the game. With --against only where the other is the one of --them.
fn views(m: &MoveMap, real: &[Board], prefix: &str) {
    let at = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * m.n_waits() + wb) * m.homes.len() + m.homes.binary_search(&h).unwrap()) * m.tiles.len() + m.place(m.image(b, by)) };
    let against = std::env::args().any(|a| a == "--against");
    let real: Vec<&Board> = real.iter().filter(|b| b.power != 3 && (b.songbird || !against) && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 40.0) && b.soon[4].is_some()).collect();
    let left = |b: &Board| if b.power == 0 { 0 } else { b.arms[b.power - 1].power + 1 };
    let mut rows = vec![[0f64; 5]; real.len()];
    // (between two of them by how long it lasts)
    for (name, side, last) in std::iter::once(("nobody".to_string(), 0, 0)).chain([("ours", 1), ("theirs", 2)].into_iter().flat_map(|(n, s)| (1..=5).map(move |k| (format!("{n}-{}", 10 * k), s, 10 * k)))) {
        let table = table_of(m, &format!("{prefix}-{name}.still"));
        for (b, r) in real.iter().zip(&mut rows) {
            let part = (1.0 - (left(b) - last).abs() as f64 / 10.0).max(0.0);
            let net = |a: usize, c: usize| { let x = table[at(b.tiles[a], b.tiles[c], b.waits[a], b.waits[c])]; ((get(x[0]) - x[1]) / PER_HP) as f64 };
            if part > 0.0 && (last == 0 || side == b.power) { r[0] += part * net(0, 1) }
            if part > 0.0 && (last == 0 || side == 3 - b.power) { r[1] -= part * net(1, 0) }
        }
    }
    for (b, r) in real.iter().zip(&mut rows) {
        let t = b.soon[4].unwrap();
        (r[3], r[4]) = ((t.took[0] - t.took[1]) as f64, (b.dealt[0] - b.dealt[1]) as f64);
        r[2] = (r[0] + r[1]) / 2.0;
    }
    let dash = |b: &Board, x: usize| m.waits[b.waits[x]].dash;
    let kinds: [(&str, &dyn Fn(&Board) -> bool); 8] = [
        ("nobody powered, both dashes ready", &|b| b.power == 0 && dash(b, 0) == 0 && dash(b, 1) == 0),
        ("our dash back in 1 to 6, theirs ready", &|b| b.power == 0 && (1..=6).contains(&dash(b, 0)) && dash(b, 1) == 0),
        ("our dash back in 7 and more, theirs ready", &|b| b.power == 0 && dash(b, 0) > 6 && dash(b, 1) == 0),
        ("theirs back in 1 to 6, ours ready", &|b| b.power == 0 && (1..=6).contains(&dash(b, 1)) && dash(b, 0) == 0),
        ("theirs back in 7 and more, ours ready", &|b| b.power == 0 && dash(b, 1) > 6 && dash(b, 0) == 0),
        ("we alone powered, 31 and more ticks left", &|b| b.power == 1 && left(b) > 30),
        ("they alone powered, 31 and more ticks left", &|b| b.power == 2 && left(b) > 30),
        ("we alone powered, up to 30 ticks left", &|b| b.power == 1 && left(b) <= 30),
    ];
    println!("how far ahead the first is by its own table, by the other's, the mean; in 12 ticks, to the end ({} positions)", real.len());
    for (name, of) in kinds {
        println!(" {name}:");
        for z in 0..7 {
            let of: Vec<(usize, &[f64; 5])> = real.iter().zip(&rows).filter(|(b, _)| of(b) && band_of(chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]))) == z).map(|(b, r)| (b.game, r)).collect();
            if of.len() < 100 { continue }
            let n = of.len() as f64;
            let mean = |k: usize| of.iter().map(|r| r.1[k]).sum::<f64>() / n;
            let off = |k: usize| { let a = mean(k); let mut by = std::collections::HashMap::<usize, f64>::new(); of.iter().for_each(|r| *by.entry(r.0).or_default() += r.1[k] - a); by.values().map(|x| x * x).sum::<f64>().sqrt() / n };
            println!("   {:2} or less: {:6}; {:+6.2} {:+6.2} {:+6.2}; {:+6.2} (+-{:.2}), {:+6.2} (+-{:.2})", [1, 2, 4, 6, 8, 12, 99][z], of.len(), mean(0), mean(1), mean(2), mean(3), off(3), mean(4), off(4));
        }
    }
}

/// How often the other's real move is its best answer to ours by the table, and by habit else: the share that makes the real moves
/// likeliest, and how much of the way from habit to the best answer what they really chose goes (in hp). By the other (the one of
/// --them, everyone else), by our dash, by how far apart.
fn shares(e: &Engine, m: &MoveMap, odds: &Habits, real: &[Board], of: impl Fn(u16, u16, usize, usize) -> [f32; 2] + Sync) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    let boards: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 40.0)).collect();
    // (who, our dash, their dash, how far apart, the game; how likely by habit, whether it is the best answer, the hp by habit, chosen, best)
    let rows: Vec<_> = parallel(boards.len(), |i| {
        let b = boards[i];
        let ([a, t], [wa, wb]) = (b.tiles, b.waits);
        let wa2 = m.may(a, wa, b.made[0])?;
        let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(t, wb, x)?))).collect();
        if theirs.len() < 2 { return None }
        let y = theirs.iter().position(|x| x.0 == b.made[1])?;
        // (theirs by songbird's odds or by the others')
        let q: Vec<f64> = theirs.iter().map(|x| (if b.songbird { odds.them(can(wa) | far_off(m, wa), m.place(a), can(wb), x.0)[m.place(t)] } else { odds.us(can(wa) | far_off(m, wa), m.place(a), can(wb), x.0)[m.place(t)] }) as f64).collect();
        let all: f64 = q.iter().sum();
        // (what it does more than by habit: comes nearer, is seen, stands, dashes; a setup of ours is on it then; what we get, they get)
        let marks: Vec<[f64; 7]> = theirs.iter().map(|(g, w)| {
            let (a2, b2) = m.after(a, t, b.made[0], *g);
            let [x, y] = [a2, b2].map(|x| m.tile(x));
            let [g2, l2] = of(a2, b2, wa2, *w);
            [-chebyshev(x, y) as f64, e.map.has_line_of_sight(x, y) as usize as f64, (*g == 0) as usize as f64, (*g > 8) as usize as f64, (g2 < 0.0) as usize as f64, (get(g2) / PER_HP) as f64, (l2 / PER_HP) as f64]
        }).collect();
        let more: [f64; 7] = std::array::from_fn(|k| marks[y][k] - marks.iter().zip(&q).map(|(x, q)| x[k] * q).sum::<f64>() / all);
        let v: Vec<f64> = theirs.iter().map(|(g, w)| { let (a2, b2) = m.after(a, t, b.made[0], *g); let [g, l] = of(a2, b2, wa2, *w); ((l - get(g)) / PER_HP) as f64 }).collect();
        let best = v.iter().copied().fold(f64::MIN, f64::max);
        let as_good = v.iter().filter(|x| **x > best - 0.05).count() as f64;
        let habit = v.iter().zip(&q).map(|(v, q)| v * q).sum::<f64>() / all;
        let dash = |w: usize| match m.waits[w].dash { 0 => 0usize, 1..=6 => 1, _ => 2 };
        Some((b.songbird, dash(wa), dash(wb), band_of(chebyshev(m.tile(a), m.tile(t))), b.game, q[y] / all, if v[y] > best - 0.05 { 1.0 / as_good } else { 0.0 }, habit, v[y], best, more))
    }).into_iter().flatten().collect();
    println!("the share of best answers: the likeliest (by moves), and how far from habit to the best (by hp); what a best answer is worth over habit");
    for who in [true, false] {
        for x in 0..3 { for y in 0..3 {
            println!(" {} answers, dash of the one answered {}, its own {}:", if who { "the one of --them" } else { "another" }, ["ready", "back in 1 to 6", "7 and more"][x], ["ready", "back in 1 to 6", "7 and more"][y]);
            for z in 0..6 {
                let of: Vec<_> = rows.iter().filter(|r| r.0 == who && r.1 == x && r.2 == y && r.3 == z).collect();
                if of.len() < 300 { continue }
                let like = |e: f64| of.iter().map(|r| ((1.0 - e) * r.5 + e * r.6).max(1e-9).ln()).sum::<f64>();
                let e = (0..100).map(|k| k as f64 / 100.0).max_by(|a, b| like(*a).total_cmp(&like(*b))).unwrap();
                let (up, down) = of.iter().fold((0.0, 0.0), |s, r| (s.0 + r.8 - r.7, s.1 + r.9 - r.7));
                let mut by = std::collections::HashMap::<usize, f64>::new();
                of.iter().for_each(|r| *by.entry(r.4).or_default() += (r.8 - r.7) - up / down * (r.9 - r.7));
                let off = by.values().map(|x| x * x).sum::<f64>().sqrt() / down;
                println!("   {:2} or less: {:6}; by moves {e:.2}; by hp {:.2} (+-{off:.2}); best over habit {:.2} hp", [1, 2, 4, 6, 8, 12, 99][z], of.len(), up / down, down / of.len() as f64);
                let more: [f64; 7] = std::array::from_fn(|k| of.iter().map(|r| r.10[k]).sum::<f64>() / of.len() as f64);
                println!("        more than by habit: nearer {:+.3} tiles, seen {:+.3}, stands {:+.3}, dashes {:+.3}, on a setup of the other's {:+.3}; what the other gets {:+.3}, what it gets {:+.3}", more[0], more[1], more[2], more[3], more[4], more[5], more[6]);
            }
        } }
    }
}

/// A table for two that play alike: the mean of what it says for one and what it says for the other of the same places. In the form
/// for one that picks its best move against one that answers by habit both would be ahead, each by its own table.
fn even(m: &MoveMap, now: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let (w, homes, n) = (m.n_waits(), m.homes.len(), m.tiles.len());
    parallel(w * w, |x| {
        let (wa, wb) = (x / w, x % w);
        (0..homes * n).map(|i| {
            let (a, b) = (m.homes[i / n], m.tiles[i % n]);
            let mine = now[(x * homes + i / n) * n + i % n];
            let (h, by) = m.home_of(b);
            let his = now[((wb * w + wa) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(a, by))];
            let (g, l) = ((get(mine[0]) + his[1]) / 2.0, (mine[1] + get(his[0])) / 2.0);
            [if mine[0] < 0.0 { -1.0 - g } else { g }, l]
        }).collect::<Vec<_>>()
    }).concat()
}

/// The two numbers of a table in a file (in 1/512 hp), as `MoveGpu::both` has them.
fn table_of(m: &MoveMap, file: &str) -> Vec<[f32; 2]> {
    let b = std::fs::read(file).unwrap();
    let (homes, ww, n) = (m.homes.len(), m.n_waits() * m.n_waits(), m.tiles.len());
    let k = homes * ww * n;
    parallel(ww * homes, |x| (0..n).map(|b2| {
        let j = ((x % homes) * ww + x / homes) * n + b2;
        let [g, l] = [0, 1].map(|z| u16::from_le_bytes([b[2 * (z * k + j)], b[2 * (z * k + j) + 1]]) as f32);
        [if b[4 * k + j] == 255 { -1.0 - g } else { g }, l]
    }).collect::<Vec<_>>()).concat()
}

/// What it changes that weapon `k` of ours, or of theirs, still waits for 0 to `most` ticks. Back from the tick in which it is ready
/// again, a tick at a time: no hp from it, only setups that are on with it waiting so long (and the other's that are on as it
/// waits), begun as often as in the games then. While it is ready: what it brings in a ready tick, and as often as it is used what it
/// costs that it waits then.
#[allow(clippy::too_many_arguments)]
fn hot(m: &MoveMap, pack: &Pack, k: usize, most: usize, odds: &Habits, three: &[f32], each: &[f32], fit: &[f32], said: &serde_json::Value, real: &[Board], table: &str, to: &str, paid: Paid) {
    const NAMES: [&str; 3] = ["gun", "push", "frost"];
    const STEPS: f32 = 8.0;
    let (w, n, homes) = (m.n_waits(), m.tiles.len(), m.homes.len());
    let at = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
    let plain = |x: [f32; 2]| [get(x[0]), x[1]];
    let nobody = table_of(m, table);
    let typical: Vec<usize> = real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= 3 && b.game % 2 == 1).map(|b| at(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])).collect();
    let later = |now: &[[f32; 2]]| typical.iter().map(|i| plain(now[*i])).fold([0f64; 2], |s, x| [s[0] + x[0] as f64, s[1] + x[1] as f64]).map(|x| (x / typical.len() as f64) as f32);
    let bands: Vec<u8> = (0..homes * n).map(|i| band_of(chebyshev(m.tile(m.homes[i / n]), m.tile(m.tiles[i % n]))) as u8).collect();
    // (how the feet wait when a table is asked: what a place is worth over all of the other's waits)
    let feet: [Vec<f32>; 2] = [0, 1].map(|z| { let mut v = vec![0f32; w]; real.iter().filter(|b| b.songbird && b.power == 0 && b.when.0 >= 60).for_each(|b| v[b.waits[z]] += 1.0); let s: f32 = v.iter().sum(); v.iter().map(|x| x / s).collect() });
    let size = n * n * w;
    for side in 0..2 {
        // how often it waits how long there
        let waits: Vec<Vec<f32>> = serde_json::from_value(said["waits"][side][k].clone()).unwrap();
        // while it waits, while it is ready
        let forms = ["begin", "warm"].map(|name| {
            let begin: Vec<Vec<[f32; 2]>> = (0..2).map(|q| serde_json::from_value(said[name][q][(q != side) as usize][k].clone()).unwrap()).collect();
            let mut classes = paid.classes.unwrap().clone();
            for q in 0..2 { for (x, y) in classes.of[q].iter_mut().zip(&begin[q]) { (x[Classes::P], x[Classes::READY]) = (y[0], y[1]) } }
            Paid { classes: Some(Box::leak(Box::new(classes))), ..paid }
        });
        let own = |i: usize, j: usize| if i == side { each[(i * 3 + k) * size + j] } else { 0.0 };
        let mut boards = forms.map(|paid| {
            let mut g = MoveGpu::open_as(m, false, Form { fade: 0.98, hp: PER_HP, fine: true, paid, clear: clears(), ..Form::default() }).unwrap();
            g.setups(pack);
            g.all_habits(|set, seen, can, go, b| odds.sets[set].of(seen, can, go)[b]);
            waiting(&mut g, n, w);
            g.pass_begin(0).unwrap();
            g
        });
        let hits = |i: usize, a: usize, b: usize, x: usize| { let j = (a * n + b) * w + x; victris_movegpu::half((three[i * size + j] - own(i, j)).max(0.0) / 2.0) };
        boards[0].shots([&|a, b, x| hits(0, a, b, x), &|a, b, x| hits(1, a, b, x)]);
        let mut ready: Vec<[f32; 2]> = nobody.iter().map(|x| plain(*x)).collect();
        // what it costs its owner's side, and brings the other, that it waits after it was used: by place and by the waits `hits` is asked with
        let mut price = vec![0f32; 2 * size];
        let mut last = Vec::new();
        let rounds: usize = std::env::args().skip_while(|a| a != "--rounds").nth(1).map_or(30, |x| x.parse().unwrap());
        let ticks: usize = std::env::args().skip_while(|a| a != "--each").nth(1).map_or(1, |x| x.parse().unwrap());
        // (the last time from the mean over how long it waits: this is what the table is)
        let mut base: Vec<[f32; 2]> = Vec::new();
        for round in 0..=rounds + 1 {
            let t = Instant::now();
            let g = &mut boards[0];
            g.pass_from(&ready);
            let (mut after, mut ms) = (later(&ready), 0.0);
            let mut sum = vec![[0f32; 2]; nobody.len()];
            for c in 1..=most {
                let mut cold = [[0; 3]; 2];
                cold[side][k] = c as i32;
                ms += g.cold(cold, 0).unwrap();
                ms += g.pass(0, Answer::SeesFor(0.35), 1, false, false, after).unwrap();
                let [now, then] = g.both();
                after = later(now);
                if round > rounds {
                    if [1, 2, most].contains(&c) {
                        *COLD.write().unwrap() = Some((forms[0], cold));
                        once_more_by(m, pack, odds, &hits, now, then, g.best_goes(), g.answers(), 0, 15, Answer::SeesFor(0.35), later(then), |_, _, _, _, _| None);
                        *COLD.write().unwrap() = None;
                    }
                    write_change(m, now, &base, STEPS, &format!("{to}-{}-{}-{c}.add", NAMES[k], ["ours", "theirs"][side]));
                }
                if round == rounds {
                    sum = parallel(sum.len() / (homes * n), |x| (0..homes * n).map(|i| {
                        let (j, p) = (x * homes * n + i, waits[bands[i] as usize][c]);
                        let (a, b) = (plain(now[j]), plain(nobody[j]));
                        [sum[j][0] + p * (a[0] - b[0]), sum[j][1] + p * (a[1] - b[1])]
                    }).collect::<Vec<_>>()).concat();
                }
            }
            if round > rounds {
                write_change(m, &ready, &base, STEPS, &format!("{to}-{}-{}-0.add", NAMES[k], ["ours", "theirs"][side]));
                break;
            }
            if round == rounds {
                base = parallel(sum.len() / (homes * n), |x| (0..homes * n).map(|i| {
                    let (j, p) = (x * homes * n + i, waits[bands[i] as usize][0]);
                    let b = plain(nobody[j]);
                    [0, 1].map(|z| b[z] + sum[j][z] + p * (ready[j][z] - b[z]))
                }).collect::<Vec<_>>()).concat();
                // (over how long it waits in the games the mean should be the table)
                let mut off = [[0f64; 5]; 7];
                for i in &typical {
                    let z = bands[i % (homes * n)] as usize;
                    let (p, b) = (waits[z][0], plain(nobody[*i]));
                    let x = [0, 1].map(|q| (sum[*i][q] + p * (ready[*i][q] - b[q])) / PER_HP);
                    for (s, x) in off[z].iter_mut().zip([1.0, x[0], x[1], (ready[*i][0] - b[0]) / PER_HP, (ready[*i][1] - b[1]) / PER_HP]) { *s += x as f64 }
                }
                println!("{} {}: over how long it waits the mean is off the table by (we get, they get), and ready is off it by: {}", ["our", "their"][side], NAMES[k], off[..5].iter().zip([1, 2, 4, 6, 8]).map(|(x, d)| format!("{d} or less {:+.2} {:+.2}, {:+.2} {:+.2}", x[1] / x[0], x[2] / x[0], x[3] / x[0], x[4] / x[0])).collect::<Vec<_>>().join("; "));
                continue;
            }
            // (the last of these is what it is worth right after it is used)
            let used: Vec<[f32; 2]> = g.both()[0].iter().map(|x| plain(*x)).collect();
            let new = parallel(2 * n, |x| {
                let (q, a) = (x / n, x % n);
                (0..n * w).map(|i| {
                    // (`a` the one who shoots by `q`, `b` the other with the wait `x`; ours and theirs as the table has them)
                    let (b, x) = (i / w, i % w);
                    if a == b { return 0.0 }
                    let (us, them) = if q == 0 { (m.tiles[a], m.tiles[b]) } else { (m.tiles[b], m.tiles[a]) };
                    let v: f32 = (0..w).map(|y| { let j = if q == 0 { at(us, them, y, x) } else { at(us, them, x, y) }; feet[q][y] * (used[j][q] - ready[j][q]) }).sum();
                    v / PER_HP
                }).collect::<Vec<f32>>()
            }).concat();
            // (the mean of this time and the last: a step is made every second tick, so what comes out swings from tick to tick, and what
            // it costs to have used it would make the swing grow)
            let two: Vec<f32> = if round == 0 { new.clone() } else { new.iter().zip(&last).map(|(x, y)| (x + y) / 2.0).collect() };
            last = new;
            let new = two;
            let moved = new.iter().zip(&price).fold((0f32, 0f64), |s, (x, y)| (s.0.max((x - y).abs()), s.1 + (x - y).abs() as f64));
            price = new;
            // how likely it is used: by its owner's place and the other's feet; for the other's number by the mean of these
            let use_of = |i: usize, a: usize, b: usize, x: usize| if i == side { fit[(side * 6 + 3 + k) * size + (a * n + b) * w + x] } else { (0..w).map(|y| feet[i][y] * fit[(side * 6 + 3 + k) * size + (b * n + a) * w + y]).sum::<f32>() };
            let warm: Vec<f32> = parallel(2 * n, |z| (0..n * w).map(|i| {
                let (q, a, b, x) = (z / n, z % n, i / w, i % w);
                if a == b { return 0.0 }
                let j = (a * n + b) * w + x;
                let rate = three[q * size + j] - own(q, j) + if q == side { own(q, j) / fit[(q * 6 + k) * size + j].max(0.02) } else { 0.0 };
                victris_movegpu::half((rate + use_of(q, a, b, x) * price[q * size + j]) / 2.0)
            }).collect::<Vec<f32>>()).concat();
            let hits = |i: usize, a: usize, b: usize, x: usize| warm[i * size + (a * n + b) * w + x];
            let g = &mut boards[1];
            g.shots([&|a, b, x| hits(0, a, b, x), &|a, b, x| hits(1, a, b, x)]);
            g.pass_from(&ready);
            let mean = later(&nobody);
            ms += g.pass(0, Answer::SeesFor(0.35), ticks, false, false, mean).unwrap();
            let [now, then] = g.both();
            if round == rounds - 1 { *COLD.write().unwrap() = Some((forms[1], [[0; 3]; 2])); once_more_by(m, pack, odds, &hits, now, then, g.best_goes(), g.answers(), 0, 15, Answer::SeesFor(0.35), mean, |_, _, _, _, _| None); *COLD.write().unwrap() = None }
            let (mut most_off, mut mean) = ([0f32; 2], [0f64; 2]);
            for (x, y) in ready.iter_mut().zip(now) {
                let v = plain(*y);
                for z in 0..2 { most_off[z] = most_off[z].max((v[z] - x[z]).abs() / PER_HP); mean[z] += ((v[z] - x[z]).abs() / PER_HP) as f64 }
                // (halfway: what swings from tick to tick stands still so)
                *x = [(x[0] + v[0]) / 2.0, (x[1] + v[1]) / 2.0];
            }
            if round % 5 == 4 { println!("{} {}, round {round}: what it costs that it waits changed by {:.3} hp at most, {:.4} on average; ready changed by {:.2} and {:.2} hp at most, {:.4} and {:.4} on average ({ms:.0} ms on the GPU, {:.1?} in all)", ["our", "their"][side], NAMES[k], moved.0, moved.1 / price.len() as f64, most_off[0], most_off[1], mean[0] / ready.len() as f64, mean[1] / ready.len() as f64, t.elapsed()) }
        }
    }
}

/// `now` less `table` in a byte, `steps` to a hp: the first number of every place, then the second; by home, waits, their place.
fn write_change(m: &MoveMap, now: &[[f32; 2]], table: &[[f32; 2]], steps: f32, to: &str) {
    let (ww, n, homes) = (m.n_waits() * m.n_waits(), m.tiles.len(), m.homes.len());
    let of = |i: usize| {
        let x = [get(now[i][0]) - get(table[i][0]), now[i][1] - table[i][1]].map(|x| x / PER_HP * steps);
        let by = (x[0].max(x[1]) - 127.0).max(0.0) + (x[0].min(x[1]) + 127.0).min(0.0);
        (x.map(|x| (x - by).round().clamp(-127.0, 127.0) as i8 as u8), by != 0.0, x.map(|x| x.abs() / steps))
    };
    let parts = parallel(homes, |h| (0..ww).flat_map(|x| (0..n).map(move |b| (x * homes + h) * n + b)).map(of).collect::<Vec<_>>()).concat();
    let moved = parts.iter().filter(|x| x.1).count();
    let most = parts.iter().fold([0f32; 2], |s, x| [s[0].max(x.2[0]), s[1].max(x.2[1])]);
    println!("  {}: at most {:.2} and {:.2} hp; {moved} moved for both alike to fit", to.rsplit('/').next().unwrap(), most[0], most[1]);
    std::fs::write(to, (0..2).flat_map(|z| parts.iter().map(move |x| x.0[z])).collect::<Vec<u8>>()).unwrap();
}

/// The changes `hot` wrote, [weapon][ours, theirs][ticks]: none where there is no file.
struct Hots {
    of: Vec<Vec<Vec<Vec<u8>>>>,
    k: usize,
}
impl Hots {
    fn read(m: &MoveMap, prefix: &str) -> Hots {
        Hots { k: m.homes.len() * m.n_waits() * m.n_waits() * m.tiles.len(), of: ["gun", "push", "frost"].iter().map(|k| ["ours", "theirs"].iter().map(|s| (0..16).map_while(|c| std::fs::read(format!("{prefix}-{k}-{s}-{c}.add")).ok()).collect()).collect()).collect() }
    }
    /// what weapon `k` of `side` changes, waiting so long
    /// (--even: the mean of it and of what the same place changes seen by the other)
    fn at(&self, m: &MoveMap, t: [u16; 2], waits: [usize; 2], k: usize, side: usize, wait: i32) -> [f32; 2] {
        static EVEN: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::args().any(|a| a == "--even"));
        let x = self.one(m, t, waits, k, side, wait);
        if !*EVEN { return x }
        let y = self.one(m, [t[1], t[0]], [waits[1], waits[0]], k, 1 - side, wait);
        [(x[0] + y[1]) / 2.0, (x[1] + y[0]) / 2.0]
    }
    fn one(&self, m: &MoveMap, t: [u16; 2], waits: [usize; 2], k: usize, side: usize, wait: i32) -> [f32; 2] {
        let v = &self.of[k][side];
        if v.is_empty() { return [0.0; 2] }
        let f = &v[(wait.max(0) as usize).min(v.len() - 1)];
        let (h, by) = m.home_of(t[0]);
        let w = m.n_waits();
        let i = (m.homes.binary_search(&h).unwrap() * w * w + waits[0] * w + waits[1]) * m.tiles.len() + m.place(m.image(t[1], by));
        [0, 1].map(|z| f[z * self.k + i] as i8 as f32 / 8.0)
    }
}

/// The table and what the weapons change against what came in the real games from tick 60 on: by how far apart and how long a weapon
/// waits; then what a hp of each is worth there.
fn hot_test(m: &MoveMap, real: &[Board], table: &str, prefix: &str) {
    let (mut now, hots) = (table_of(m, table), Hots::read(m, prefix));
    if std::env::args().any(|a| a == "--even") { now = even(m, &now) }
    let (w, homes, n) = (m.n_waits(), m.homes.len(), m.tiles.len());
    let of = |b: &Board| { let (h, by) = m.home_of(b.tiles[0]); let x = now[((b.waits[0] * w + b.waits[1]) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b.tiles[1], by))]; [get(x[0]) / PER_HP, x[1] / PER_HP] };
    let calm = std::env::args().any(|a| a == "--calm");
    let boards: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 50.0) && b.soon[4].is_some() && (b.calm || !calm)).collect();
    // (--calm: only with nothing in the air: what was thrown before hits as well)
    // (the difference: the table's, what each weapon of both adds, in 12 ticks, to the end)
    let rows: Vec<(usize, usize, [f64; 9])> = boards.iter().map(|b| {
        let v = of(b);
        let mut x = [0f64; 9];
        x[0] = (v[0] - v[1]) as f64;
        for k in 0..3 { for s in 0..2 { let d = hots.at(m, b.tiles, b.waits, k, s, b.cool[s][k]); x[1 + 2 * k + s] = (d[0] - d[1]) as f64 } }
        let t = b.soon[4].unwrap();
        x[7] = (t.took[0] - t.took[1]) as f64;
        x[8] = (b.dealt[0] - b.dealt[1]) as f64;
        (band_of(chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]))), b.game, x)
    }).collect();
    for (k, name) in ["gun", "push", "frost"].iter().enumerate().filter(|(k, _)| !hots.of[*k][1].is_empty()) {
        println!("their {name} waits (its owner's side is the mirror of it): the difference by the table, with every weapon's change; what came in 12 ticks, to the end; all less the mean of this distance");
        for z in 0..5 {
            let mean = |f: &dyn Fn(&Board) -> bool| { let mut s = [0f64; 5]; for (b, r) in boards.iter().zip(&rows).filter(|(b, r)| r.0 == z && f(b)) { let _ = b; let x = &r.2; for (s, x) in s.iter_mut().zip([1.0, x[0], x[0] + x[1..7].iter().sum::<f64>(), x[7], x[8]]) { *s += x } } let c = s[0].max(1.0); [s[0], s[1] / c, s[2] / c, s[3] / c, s[4] / c] };
            let all = mean(&|_| true);
            let line: Vec<String> = [(0, 0), (1, 3), (4, 6), (7, 20)].iter().map(|(l, h)| { let x = mean(&|b| (*l..=*h).contains(&b.cool[1][k])); format!("{l}-{h}: {:.0} times {:+.2}, {:+.2}; {:+.2}, {:+.2}", x[0], x[1] - all[1], x[2] - all[2], x[3] - all[3], x[4] - all[4]) }).collect();
            println!("  {:2} or less: {}", [1, 2, 4, 6, 8][z], line.join(" | "));
        }
    }
    // least squares within a distance, the error by games
    for (name, y) in [("in 12 ticks", 7), ("to the end", 8)] {
        for (from, to) in [(0, 1), (2, 2), (3, 6), (0, 6)] {
            let v: Vec<&(usize, usize, [f64; 9])> = rows.iter().filter(|r| (from..=to).contains(&r.0)).collect();
            let used: Vec<usize> = (0..7).filter(|i| v.iter().any(|r| r.2[*i] != 0.0)).collect();
            let cols = |r: &(usize, usize, [f64; 9])| used.iter().map(|i| r.2[*i]).chain((0..7).map(|z| (r.0 == z) as u8 as f64)).collect::<Vec<f64>>();
            let c = used.len() + 7;
            let mut a = vec![vec![0f64; 2 * c]; c];
            let mut b = vec![0f64; c];
            for r in &v { let x = cols(r); for i in 0..c { for j in 0..c { a[i][j] += x[i] * x[j] } b[i] += x[i] * r.2[y] } }
            for i in 0..c { a[i][i] += 1e-6; a[i][c + i] = 1.0 }
            for i in 0..c { let p = a[i][i]; a[i].iter_mut().for_each(|x| *x /= p); for q in 0..c { if q != i { let f = a[q][i]; for j in 0..2 * c { let x = a[i][j]; a[q][j] -= f * x } } } }
            let fit: Vec<f64> = (0..c).map(|i| (0..c).map(|j| a[i][c + j] * b[j]).sum()).collect();
            let mut by: std::collections::HashMap<usize, Vec<f64>> = Default::default();
            for r in &v { let x = cols(r); let e = r.2[y] - x.iter().zip(&fit).map(|(x, f)| x * f).sum::<f64>(); let s = by.entry(r.1).or_insert(vec![0.0; c]); for i in 0..c { s[i] += e * x[i] } }
            let error = |i: usize| by.values().map(|s| (0..c).map(|j| a[i][c + j] * s[j]).sum::<f64>().powi(2)).sum::<f64>().sqrt();
            println!("  {name}, band {from} to {to}, {} positions: a hp of it is worth {}", v.len(), used.iter().enumerate().map(|(i, u)| format!("{} {:.2} (+-{:.2})", ["the table", "our gun", "their gun", "our push", "their push", "our frost", "their frost"][*u], fit[i], error(i))).collect::<Vec<_>>().join(", "));
        }
    }
}

/// What a weapon that is ready, or waits so long, adds to the table (which has them as they are on average) by the real games: for what
/// its owner takes, and for what is taken off its owner; by how long the dash of the one it is aimed at still takes and how far it is.
static OWN_DASH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
struct Counted {
    /// [its owner takes, is taken off its owner], by `slot`
    of: [Vec<f32>; 2],
}
impl Counted {
    /// (gun: ready, 1 or 2, more; push: ready, 1 to 4, 5 to 8, more; frost: ready, 1 to 4, 5 to 7, more: it is in the air)
    const TO: [&'static [i32]; 3] = [&[0, 2, 99], &[0, 4, 8, 99], &[0, 4, 7, 99]];
    const FROM: [usize; 3] = [0, 3, 7];
    const DASH: [i32; 4] = [0, 6, 9, 99];
    const FAR: [i32; 4] = [2, 4, 7, 99];
    const N: usize = 11 * 16;
    fn slot(k: usize, wait: i32, dash: i32, far: i32) -> usize {
        let of = |v: &[i32], x: i32| v.iter().position(|t| x <= *t).unwrap();
        (Self::FROM[k] + of(Self::TO[k], wait)) * 16 + of(&Self::DASH, dash) * 4 + of(&Self::FAR, far)
    }
    fn slots(m: &MoveMap, t: [u16; 2], waits: [usize; 2], cool: &[[i32; 3]; 2], owner: usize) -> [usize; 3] {
        let d = chebyshev(m.tile(t[0]), m.tile(t[1]));
        // (--own-dash: the push by its owner's own dash instead: who has neither can't get away)
        let own = OWN_DASH.get_or_init(|| std::env::args().any(|a| a == "--own-dash"));
        [0, 1, 2].map(|k| Self::slot(k, cool[owner][k], m.waits[waits[if *own && k == 1 { owner } else { 1 - owner }]].dash as i32, d))
    }
    /// what it adds to what the first takes, and to what the other takes
    fn at(&self, m: &MoveMap, t: [u16; 2], waits: [usize; 2], cool: &[[i32; 3]; 2]) -> [f32; 2] {
        let of = [0, 1].map(|o| Self::slots(m, t, waits, cool, o));
        [0, 1].map(|o| of[o].iter().map(|s| self.of[0][*s]).sum::<f32>() + of[1 - o].iter().map(|s| self.of[1][*s]).sum::<f32>())
    }
    fn read(file: &str) -> Counted {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        Counted { of: ["takes", "taken"].map(|k| serde_json::from_value(v[k].clone()).unwrap()) }
    }
}

/// What came in 12 ticks and what the place then is worth, less what the table said: solved for what each weapon's wait adds now less what
/// it adds then, all at once. Within a dash and a distance the mean over how long a weapon waits is nothing: that is the table's.
fn counted(m: &MoveMap, real: &[Board], table: &str, to: &str) {
    let mut now = table_of(m, table);
    if std::env::args().any(|a| a == "--even") { now = even(m, &now) }
    let (w, homes, n) = (m.n_waits(), m.homes.len(), m.tiles.len());
    let of = |t: [u16; 2], x: [usize; 2]| { let (h, by) = m.home_of(t[0]); get(now[((x[0] * w + x[1]) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(t[1], by))][0]) as f64 / PER_HP as f64 };
    let at: std::collections::HashMap<(usize, usize, usize), usize> = real.iter().enumerate().map(|(i, b)| ((b.game, b.when.0, b.when.1), i)).collect();
    let calm = std::env::args().any(|a| a == "--calm");
    let who = std::env::args().skip_while(|a| a != "--owner").nth(1);
    const C: usize = 2 * Counted::N;
    let rows: Vec<(usize, [usize; 6], [usize; 6], f64, f64)> = real.iter().filter_map(|b| {
        if b.power != 0 || b.when.0 < 40 || b.tiles[0] == b.tiles[1] || b.hp[0].min(b.hp[1]) < 60.0 || (calm && !b.calm) { return None }
        if who.as_deref().is_some_and(|x| (x == "songbird") == b.songbird) { return None }
        let then = b.soon[4]?;
        let (t, x) = then.at?;
        let after = &real[*at.get(&(b.game, b.when.0 + b.ticks[4] as usize, b.when.1))?];
        if after.tiles != t || t[0] == t[1] { return None }
        let g = 0.98f64.powi(b.ticks[4] as i32);
        let slots = |b: &Board| { let (p, q) = (Counted::slots(m, b.tiles, b.waits, &b.cool, 0), Counted::slots(m, b.tiles, b.waits, &b.cool, 1)); [p[0], p[1], p[2], q[0] + Counted::N, q[1] + Counted::N, q[2] + Counted::N] };
        Some((b.game, slots(b), slots(after), g, then.took[0] as f64 + g * of(t, x) - of(b.tiles, b.waits)))
    }).collect();
    let (mut a, mut b) = (vec![0f64; C * 2 * C], vec![0f64; C]);
    let mut seen = vec![0f64; C];
    for (_, p, q, g, y) in &rows {
        for i in p {
            seen[*i] += 1.0;
            b[*i] += y;
            for j in p { a[i * 2 * C + j] += 1.0 }
            for j in q { a[i * 2 * C + j] -= g }
        }
    }
    for i in 0..C { a[i * 2 * C + i] += 1.0; a[i * 2 * C + C + i] = 1.0 }
    for i in 0..C {
        let p = (i..C).max_by(|x, y| a[x * 2 * C + i].abs().total_cmp(&a[y * 2 * C + i].abs())).unwrap();
        if p != i { for j in 0..2 * C { a.swap(i * 2 * C + j, p * 2 * C + j) } }
        let d = a[i * 2 * C + i];
        for j in 0..2 * C { a[i * 2 * C + j] /= d }
        let row = a[i * 2 * C..(i + 1) * 2 * C].to_vec();
        for q in (0..C).filter(|q| *q != i) {
            let f = a[q * 2 * C + i];
            if f != 0.0 { for (x, y) in a[q * 2 * C..(q + 1) * 2 * C].iter_mut().zip(&row) { *x -= f * y } }
        }
    }
    let inverse = |i: usize, j: usize| a[i * 2 * C + C + j];
    let fit: Vec<f64> = (0..C).map(|i| (0..C).map(|j| inverse(i, j) * b[j]).sum()).collect();
    // (less the mean over how long it waits; the error by games)
    let kind = |i: usize| { let (side, i) = (i / Counted::N, i % Counted::N); let c = i / 16; let k = (0..3).rev().find(|k| Counted::FROM[*k] <= c).unwrap(); (side, k, i % 16) };
    let level = |v: &[f64]| -> Vec<f64> { (0..C).map(|i| { let k = kind(i); let of: Vec<usize> = (0..C).filter(|j| kind(*j) == k).collect(); let s: f64 = of.iter().map(|j| seen[*j]).sum(); v[i] - of.iter().map(|j| seen[*j] * v[*j]).sum::<f64>() / s.max(1.0) }).collect() };
    let add = level(&fit);
    let mut by: std::collections::HashMap<usize, Vec<f64>> = Default::default();
    for (game, p, q, g, y) in &rows {
        let off = y - p.iter().map(|i| fit[*i]).sum::<f64>() + g * q.iter().map(|i| fit[*i]).sum::<f64>();
        let u = by.entry(*game).or_insert(vec![0.0; C]);
        for i in p { u[*i] += off }
    }
    let mut err = vec![0f64; C];
    for u in by.values() {
        let x: Vec<f64> = (0..C).map(|i| (0..C).map(|j| inverse(i, j) * u[j]).sum()).collect();
        for (e, x) in err.iter_mut().zip(level(&x)) { *e += x * x }
    }
    println!("{} positions of {} games", rows.len(), by.len());
    for (k, name) in ["gun", "push", "frost"].iter().enumerate() {
        for side in 0..2 {
            println!("{name}: what it adds to what {}, by how long it waits: {:?}", ["its owner takes", "is taken off its owner"][side], Counted::TO[k]);
            for z in 0..16 {
                let line: Vec<String> = (0..Counted::TO[k].len()).map(|c| { let i = side * Counted::N + (Counted::FROM[k] + c) * 16 + z; format!("{:+.2} (+-{:.2}, {})", add[i], err[i].sqrt(), seen[i]) }).collect();
                println!("  {} tiles, dash {:>5}: {}", ["1-2", "3-4", "5-7", "8+ "][z % 4], ["ready", "1-6", "7-9", "10-11"][z / 4], line.join("  "));
            }
        }
    }
    // (a cell seen in too few ticks stays with the table)
    let keep: Vec<f32> = (0..C).map(|i| if seen[i] < 200.0 { 0.0 } else { add[i] as f32 }).collect();
    std::fs::write(to, serde_json::to_string(&serde_json::json!({ "waits to": Counted::TO, "dash to": Counted::DASH, "far to": Counted::FAR, "order": "gun's waits, push's, frost's; by each the dash of the other, by each how far", "takes": keep[..Counted::N], "taken": keep[Counted::N..], "error": err.iter().map(|x| x.sqrt() as f32).collect::<Vec<f32>>(), "seen": seen })).unwrap()).unwrap();
}

/// One's dash still takes so long, the other's (the owner's) is ready: how far ahead the table has the owner, and what came: in 12 and 20 ticks,
/// with what the table says of the place then.
fn gone(m: &MoveMap, real: &[Board], table: &str) {
    let mut now = table_of(m, table);
    if std::env::args().any(|a| a == "--even") { now = even(m, &now) }
    let (w, homes, n) = (m.n_waits(), m.homes.len(), m.tiles.len());
    let of = |t: [u16; 2], x: [usize; 2]| { let (h, by) = m.home_of(t[0]); let v = now[((x[0] * w + x[1]) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(t[1], by))]; [get(v[0]), v[1]].map(|x| (x / PER_HP) as f64) };
    let fewest: usize = std::env::args().skip_while(|a| a != "--fewest").nth(1).map_or(40, |x| x.parse().unwrap());
    // the most the table ever has one ahead whose dash is ready and who may step
    for (name, f) in [("the other's dash 7 and more", (&|x: usize| m.waits[x].dash >= 7 && m.waits[x].held == 0) as &dyn Fn(usize) -> bool), ("the other held", &|x| m.waits[x].held > 0)] {
        for far in 1..=7 {
            let mut v: Vec<f64> = m.tiles.iter().flat_map(|a| m.tiles.iter().filter(move |b| chebyshev(m.tile(*a), m.tile(**b)) == far).map(move |b| [*a, *b])).flat_map(|t| (0..w).filter(|x| f(*x)).map(move |x| (t, x))).map(|(t, x)| { let y = of(t, [x, 0]); y[1] - y[0] }).collect();
            if v.is_empty() { continue }
            v.sort_by(f64::total_cmp);
            println!("{name}, {far} tiles: ahead by {:.1} in the middle case, {:.1} in 1 of 100, {:.1} at most", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]);
        }
    }
    for (who, name) in [(false, "the owner isn't"), (true, "the owner is")] {
        if std::env::args().any(|a| a == "--weapons") {
            // the same by the weapons on top: what came more than with both dashes ready at the same distance
            println!("{name}: in 20 ticks");
            for (far, a) in [("1-2", 1..=2), ("3-4", 3..=4), ("5-7", 5..=7)] {
                let mut base = [0.0; 2];
                for (what, f) in [("both dashes ready", (&|_: &Board, d: usize| d == 0) as &dyn Fn(&Board, usize) -> bool), ("dash 7-11", &|_, d| d >= 7), ("dash 7-11, his push 7+ too", &|b, d| d >= 7 && b.cool[0][1] >= 7),
                    ("dash 7-11, our frost ready", &|b, d| d >= 7 && b.cool[1][2] == 0), ("dash 7-11, our frost not", &|b, d| d >= 7 && b.cool[1][2] > 0), ("dash 7-11, his push 7+, our gun, push, frost ready", &|b, d| d >= 7 && b.cool[0][1] >= 7 && b.cool[1] == [0; 3])] {
                    let v: Vec<(usize, f64, f64)> = real.iter().filter(|b| b.songbird == who && b.power == 0 && b.when.0 >= 40 && b.when.0 < 380 && b.tiles[0] != b.tiles[1] && b.hp[0].min(b.hp[1]) >= 50.0
                        && m.waits[b.waits[1]].dash == 0 && a.contains(&chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]))) && f(b, m.waits[b.waits[0]].dash as usize)).filter_map(|b| {
                        let t = b.soon[5]?;
                        let g = 0.98f64.powi(b.ticks[5] as i32);
                        let x = of(b.tiles, b.waits);
                        let y = match t.at { None => [0.0; 2], Some((t, _)) if t[0] == t[1] => return None, Some((t, w)) => of(t, w) };
                        Some((b.game, x[1] - x[0] - g * (y[1] - y[0]), (t.took[1] - t.took[0]) as f64))
                    }).collect();
                    if v.len() < fewest { continue }
                    let k = v.len() as f64;
                    let c = [v.iter().map(|x| x.1).sum::<f64>() / k, v.iter().map(|x| x.2).sum::<f64>() / k];
                    let mut by: std::collections::HashMap<usize, f64> = Default::default();
                    for x in &v { *by.entry(x.0).or_default() += x.2 - c[1] }
                    let err = by.values().map(|s| s * s).sum::<f64>().sqrt() / k;
                    if what == "both dashes ready" { base = c }
                    println!("  {far} tiles, {what}: {} of {} games; table {:+.1}, came {:+.1} (+-{err:.1}); more than with both ready: table {:+.1}, came {:+.1}", v.len(), by.len(), c[0], c[1], c[0] - base[0], c[1] - base[1]);
                }
            }
            continue;
        }
        println!("{name} {}: only the other's dash is loading; how far ahead the table has the owner: now, after 20 ticks (0.98 a tick); by it so much should come, what came: the owner takes, loses, less", std::env::args().skip_while(|a| a != "--them").nth(1).unwrap_or("songbird".into()));
        for (far, a) in [("1-2", 1..=2), ("3-4", 3..=4), ("5-7", 5..=7), ("1-7", 1..=7)] {
            for (dash, d) in [("ready", 0..=0), ("1-3", 1..=3), ("4-6", 4..=6), ("7-9", 7..=9), ("10-11", 10..=11), ("7-11", 7..=11)] {
                for (z, ticks) in [(4, 12), (5, 20)] {
                    // (`b`: the first is the one whose dash is gone, the other the owner)
                    let v: Vec<(usize, [f64; 6])> = real.iter().filter(|b| b.songbird == who && b.power == 0 && b.when.0 >= 40 && b.when.0 < 380 && b.tiles[0] != b.tiles[1] && b.hp[0].min(b.hp[1]) >= 50.0
                        && m.waits[b.waits[1]].dash == 0 && d.contains(&(m.waits[b.waits[0]].dash as i32)) && a.contains(&chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1])))).filter_map(|b| {
                        let t = b.soon[z]?;
                        let g = 0.98f64.powi(b.ticks[z] as i32);
                        let x = of(b.tiles, b.waits);
                        let y = match t.at { None => [0.0; 2], Some((t, _)) if t[0] == t[1] => return None, Some((t, w)) => of(t, w) };
                        Some((b.game, [x[1] - x[0], g * (y[1] - y[0]), t.took[1] as f64, t.took[0] as f64, x[1] - g * y[1], x[0] - g * y[0]]))
                    }).collect();
                    if v.len() < fewest { continue }
                    let k = v.len() as f64;
                    let c: [f64; 6] = std::array::from_fn(|i| v.iter().map(|x| x.1[i]).sum::<f64>() / k);
                    let mut by: std::collections::HashMap<usize, [f64; 2]> = Default::default();
                    for x in &v { let s = by.entry(x.0).or_default(); s[0] += x.1[2] - x.1[3] - c[2] + c[3]; s[1] += x.1[4] - x.1[5] - x.1[2] + x.1[3] - (c[4] - c[5] - c[2] + c[3]) }
                    let err = [0, 1].map(|i| by.values().map(|s| s[i] * s[i]).sum::<f64>().sqrt() / k);
                    println!("  {far} tiles, dash {dash:>5}, {ticks} ticks: {:5} of {:4} games; {:+5.1}, {:+5.1}; should {:4.1} {:4.1} {:+5.1}; came {:4.1} {:4.1} {:+5.1} (+-{:.1}); too much {:+.1} (+-{:.1})", v.len(), by.len(), c[0], c[1], c[4], c[5], c[4] - c[5], c[2], c[3], c[2] - c[3], err[0], c[4] - c[5] - c[2] + c[3], err[1]);
                }
            }
        }
    }
}

fn dashes(m: &MoveMap, table: &[u8], real: &[Board], ready: i32) {
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let of = |a: u16, b: u16, wa: usize, wb: usize| {
        let (h, by) = m.home_of(a);
        let i = ((m.homes.binary_search(&h).unwrap() * w * w + wa * w + wb) * n) + m.place(m.image(b, by));
        [0, 1].map(|z| { let j = 2 * (z * homes * w * w * n + i); u16::from_le_bytes([table[j], table[j + 1]]) as f64 / PER_HP as f64 })
    };
    // what a dash is worth by the table: the same place, one with it, one a few ticks before it is back
    println!("the same places with the dash of one still taking so long, less both ready (what we get, what they get, the difference):");
    let wait = |dash: i32| m.waits.iter().position(|x| x.dash == dash && x.step == 0 && (x.held == 0 || dash == 11)).unwrap();
    for (near, far) in [(1, 2), (3, 4), (5, 7), (8, 20)] {
        for dash in [3, 6, 9, 11] {
            let mut sum = [0f64; 7];
            for b in real.iter().filter(|b| b.power == 0 && b.songbird && b.tiles[0] != b.tiles[1]) {
                let d = chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]));
                if d < near || d > far { continue }
                let [x, y, z] = [(0, 0), (dash, 0), (0, dash)].map(|(p, q)| of(b.tiles[0], b.tiles[1], wait(p), wait(q)));
                let off = [1.0, y[0] - x[0], y[1] - x[1], z[0] - x[0], z[1] - x[1]];
                (0..5).for_each(|i| sum[i] += off[i]);
            }
            let s = sum.map(|x| x / sum[0]);
            println!("  {near} to {far} tiles, {dash} ticks: ours away {:+.2} {:+.2}, {:+.2}; theirs away {:+.2} {:+.2}, {:+.2}", s[1], s[2], s[1] - s[2], s[3], s[4], s[3] - s[4]);
        }
    }
    let slot = |ticks: usize| SOON.iter().position(|x| *x == ticks).unwrap();
    // by how much hp both still have (a game ends with one of them): really to the end, by the table; before tick 0 of the pads and after
    for q in 0..2 {
        for (from, to) in [(0, 40), (40, 70), (70, 100), (100, 131)] {
            let line: Vec<String> = [(1, 2), (3, 4), (5, 7), (8, 20)].iter().map(|(near, far)| {
                let v: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.songbird && b.ready <= ready && b.tiles[0] != b.tiles[1] && (from..to).contains(&(b.hp[0].min(b.hp[1]) as i32)) && (*near..=*far).contains(&chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1])))).collect();
                let n = v.len().max(1) as f64;
                format!("{near} to {far}: {:.2} {:.2} ({})", v.iter().map(|b| b.dealt[q] as f64).sum::<f64>() / n, v.iter().map(|b| of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])[q]).sum::<f64>() / n, v.len())
            }).collect();
            println!("  to the end off {}, the lower hp {from} to {to}; by how far apart, really and by the table: {}", ["songbird", "us"][q], line.join("; "));
        }
    }
    let has_calm = std::env::args().any(|x| x == "--calm");
    // by how far ahead: what is gone after so many ticks, really and by the table; what those that end or are stunned then took
    for q in 0..2 {
        for (near, far) in [(1, 2), (3, 4), (5, 7), (8, 20)] {
            for (from, to) in [(0, 0), (1, 3), (4, 6), (7, 9), (10, 12)] {
                let mut end = [0f64; 3];
                let line: Vec<String> = SOON.iter().enumerate().map(|(z, ticks)| {
                    let (mut s, mut lost) = ([0f64; 3], [0f64; 2]);
                    for b in real.iter().filter(|b| b.power == 0 && b.songbird && b.ready <= ready && b.tiles[0] != b.tiles[1] && b.hp[0].min(b.hp[1]) >= 70.0 && (b.calm || !has_calm) && !b.inside) {
                        let d = chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]));
                        let dash = m.waits[b.waits[1 - q]].dash as i32;
                        if d < near || d > far || dash < from || dash > to { continue }
                        let Some(then) = b.soon[z] else { lost[0] += 1.0; continue };
                        let later = match then.at { Some((t, x)) if t[0] != t[1] => of(t[0], t[1], x[0], x[1])[q], Some(_) => continue, None => 0.0 };
                        s = [s[0] + 1.0, s[1] + then.took[q] as f64, s[2] + of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])[q] - 0.98f64.powi(b.ticks[z] as i32) * later];
                        lost[1] += (then.at.is_none()) as u8 as f64;
                    }
                    if z == 0 {
                        end = real.iter().filter(|b| b.power == 0 && b.songbird && b.tiles[0] != b.tiles[1] && b.hp[0].min(b.hp[1]) >= 70.0 && !b.inside && b.when.0 >= 20 && b.when.0 <= 400).filter(|b| {
                            let d = chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]));
                            let dash = m.waits[b.waits[1 - q]].dash as i32;
                            d >= near && d <= far && dash >= from && dash <= to
                        }).fold([0.0; 3], |s, b| [s[0] + 1.0, s[1] + b.dealt[q] as f64, s[2] + of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])[q]]);
                    }
                    format!("{ticks}: {:.1} {:.1}{}", s[1] / s[0], s[2] / s[0], if z == 0 { format!(" ({})", s[0]) } else { String::new() })
                }).collect();
                println!("  off {} {near} to {far} apart, dash {from} to {to}; ticks: really, by the table: {}; from tick 20 on to the end {:.1} {:.1}", ["songbird", "us"][q], line.join("; "), end[1] / end[0], end[2] / end[0]);
            }
        }
    }
    for calm in [true, false] {
        for q in 0..2 {
            println!("{}, hp off {} in the next 12 ticks (and to the end), really and by the table:", if calm { "nothing in the air" } else { "all turns" }, ["songbird", "us"][q]);
            for (near, far) in [(1, 2), (3, 4), (5, 7), (8, 20)] {
                for (from, to) in [(0, 0), (1, 3), (4, 6), (7, 12)] {
                    let mut sum = [0f64; 6];
                    let mut games = std::collections::HashMap::new();
                    // (`songbird`: the other is songbird, we are the first)
                    for b in real.iter().filter(|b| b.power == 0 && b.songbird && b.ready <= ready && (b.calm || !calm) && b.tiles[0] != b.tiles[1]) {
                        let d = chebyshev(m.tile(b.tiles[0]), m.tile(b.tiles[1]));
                        // (the side that is hit: the other for what we take off it)
                        let hit = 1 - q;
                        let dash = m.waits[b.waits[hit]].dash as i32;
                        if d < near || d > far || dash < from || dash > to {
                            continue;
                        }
                        let Some(then) = b.soon[slot(12)] else { continue };
                        let now = of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])[q];
                        let later = match then.at { Some((t, x)) if t[0] != t[1] => of(t[0], t[1], x[0], x[1])[q], Some(_) => continue, None => 0.0 };
                        let off = [1.0, then.took[q] as f64, now - 0.98f64.powi(b.ticks[slot(12)] as i32) * later, b.dealt[q] as f64, now, 0.0];
                        (0..5).for_each(|i| sum[i] += off[i]);
                        let g = games.entry(b.game).or_insert([0f64; 2]);
                        (g[0], g[1]) = (g[0] + 1.0, g[1] + off[1]);
                    }
                    let mean = sum[1] / sum[0];
                    let err = games.values().map(|g: &[f64; 2]| (g[1] - g[0] * mean).powi(2)).sum::<f64>().sqrt() / sum[0];
                    println!("  {near} to {far} tiles, dash back in {from} to {to}: {:6} turns; {:5.2} (+-{err:.2}) by the table {:5.2}; to the end {:5.2} and {:5.2}", sum[0], mean, sum[2] / sum[0], sum[3] / sum[0], sum[4] / sum[0]);
                }
            }
        }
    }
}

#[derive(Clone)]
/// A real position as one side has it: both tiles, both waits, the power-ups (1 ours, 2 theirs); the hp each side took off the
/// other from then on, 0.98 of them for every tick later.
struct Board {
    tiles: [u16; 2],
    waits: [usize; 2],
    power: usize,
    dealt: [f32; 2],
    game: usize,
    /// the other is songbird; the moves both made; how long the longest wait for a weapon of either still is
    songbird: bool,
    made: [usize; 2],
    ready: i32,
    /// no shot and no frost is on its way
    calm: bool,
    /// the tick, and which of the two fighters the first is
    when: (usize, usize),
    /// what the first of the two attacked with in this turn (0 nothing)
    fired: usize,
    /// the weapons and power-ups a tick later
    arms: [Arms; 2],
    /// how long gun, push and frost of both still wait now
    cool: [[i32; 3]; 2],
    /// how many of the ticks to come were spent so far apart (`FAR`), 0.98 of one for every tick later
    far: [f32; 6],
    /// for each of `SOON`: what each took in so many ticks, and where both were then; None: it can't be told where (one was stunned)
    soon: [Option<Then>; SOON.len()],
    /// the hp of both
    hp: [f32; 2],
    /// how many ticks `soon` really is
    ticks: [u16; SOON.len()],
    /// a setup of either is under way (one that starts now is not)
    inside: bool,
    /// the pads that lie there, a bit each: the two health pads in the map's order, then the power-ups
    lies: u32,
    /// of the health pads that lie there: how many each will be the first to take, 0.98 of one for every tick until then
    first: [f32; 2],
}

const SOON: [usize; 6] = [1, 2, 4, 8, 12, 20];
#[derive(Clone, Copy, Default)]
struct Then {
    took: [f32; 2],
    /// None: the game was over
    at: Option<([u16; 2], [usize; 2])>,
}

const FAR: [i32; 6] = [2, 4, 6, 8, 12, 99];
fn far_class(d: i32) -> usize {
    FAR.iter().position(|x| d <= *x).unwrap()
}

fn boards(e: &Engine, m: &MoveMap, pack: &Pack, dir: &str, them: &str) -> Vec<Board> {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    let kinds = weapons(e);
    let (mut out, mut games) = (Vec::new(), 0);
    let mut dealt_in_all = 0.0;
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        games += 1;
        let mut s = r.engine.new_match(r.seed);
        let mut until = -1i32;
        let (mut events, mut picks) = (Vec::new(), Vec::<(usize, usize, usize)>::new());
        let order: Vec<usize> = [victris_engine::map::PadKind::Health, victris_engine::map::PadKind::Power].iter().flat_map(|k| r.engine.map.pads.iter().enumerate().filter(move |(_, d)| d.kind == *k).map(|(i, _)| i)).collect();
        let mut game: Vec<(Option<[Board; 2]>, [f32; 2], usize)> = Vec::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let tiles = [0, 1].map(|i| m.tile_at(s.fighters[i].pos));
            let cool = [0, 1].map(|i| { let (w, _) = waits(&s, i, &kinds); [w[3] as i32, w[4] as i32, w[5] as i32] });
            let arms = [0, 1].map(|i| { let (w, power) = waits(&s, i, &kinds); Arms { waits: [w[3] as i32, w[4] as i32, w[5] as i32], power }.after(1) });
            let made = [0, 1].map(|i| go_of(&turn.turns[i]));
            let lies = order.iter().enumerate().map(|(k, i)| (s.pads[*i].available as u32) << k).sum::<u32>();
            let inside = s.tick <= until;
            for i in (0..2).filter(|i| feet[*i].is_some() && !inside) {
                if let Some(win) = pack.on(&s, i).map(|on| pack.win(on)).filter(|w| w.net > 0.0) {
                    until = until.max(s.tick + win.ticks as i32);
                }
            }
            let ready = (0..2).map(|i| waits(&s, i, &kinds).0[3..6].iter().copied().max().unwrap() as i32).max().unwrap();
            let on = [0, 1].map(|i| (waits(&s, i, &kinds).1 > 0) as usize);
            let fires = [0, 1].map(|i| match turn.turns[i].attack { AttackIn::Named { attack, .. } => kinds.iter().position(|k| *k == attack as usize && s.fighters[i].cd_attack[*k] == 0).map_or(0, |k| k + 1), _ => 0 });
            let two = if let [Some(a), Some(b)] = feet {
                Some([0, 1].map(|x: usize| Board { tiles: [tiles[x], tiles[1 - x]], waits: [[a, b][x], [a, b][1 - x]], power: on[x] + 2 * on[1 - x], dealt: [0.0; 2], game: games, songbird: r.bots[1 - x].starts_with(them), made: [made[x], made[1 - x]], ready, calm: s.projectiles().is_empty() && s.areas().is_empty(), when: (game.len(), x), fired: fires[x], arms: [arms[x], arms[1 - x]], cool: [cool[x], cool[1 - x]], far: [0.0; 6], soon: [None; SOON.len()], hp: [s.fighters[x].hp as f32, s.fighters[1 - x].hp as f32], ticks: [0; SOON.len()], inside, lies, first: [0.0; 2] }))
            } else {
                None
            };
            let before = [0, 1].map(|i| s.fighters[i].hp as f32);
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            for x in &events {
                if let victris_engine::events::Event::Pickup { fighter, pad, .. } = x { picks.push((game.len(), order.iter().position(|i| *i == *pad as usize - 1).unwrap(), *fighter as usize - 1)); }
            }
            // (by side: what it took off the other)
            game.push((two, [1, 0].map(|i: usize| (before[i] - s.fighters[i].hp as f32).max(0.0)), far_class(chebyshev(m.tile(tiles[0]), m.tile(tiles[1])))));
        }
        let (mut sum, mut far) = ([0f32; 2], [0f32; 6]);
        let n = game.len();
        let (hits, places): (Vec<[f32; 2]>, Vec<_>) = (game.iter().map(|x| x.1).collect(), game.iter().map(|x| x.0.as_ref().map(|t| (t[0].tiles, t[0].waits))).collect());
        for (i, (two, _, _)) in game.iter_mut().enumerate() {
            let Some(two) = two else { continue };
            let lies = two[0].lies;
            for k in (0..2).filter(|k| lies >> k & 1 != 0) {
                if let Some((t, _, who)) = picks.iter().find(|x| x.0 >= i && x.1 == k) {
                    (0..2).for_each(|x| two[x].first[(*who != x) as usize] += 0.98f32.powi((t - i + 1) as i32));
                }
            }
            for (z, ticks) in SOON.iter().enumerate() {
                // (where one is stunned then: to the first tick after it)
                let ticks = &(*ticks..).find(|k| !matches!(places.get(i + k), Some(None))).unwrap();
                let took = hits[i..n.min(i + ticks)].iter().rev().fold([0f32; 2], |s, h| [0, 1].map(|k| h[k] + 0.98 * s[k]));
                let at = places.get(i + ticks).copied();
                for (k, b) in two.iter_mut().enumerate() {
                    b.ticks[z] = *ticks as u16;
                    b.soon[z] = (!matches!(at, Some(None))).then(|| Then { took: [took[k], took[1 - k]], at: at.flatten().map(|(t, w)| ([t[k], t[1 - k]], [w[k], w[1 - k]])) });
                }
            }
        }
        for (two, hit, apart) in game.into_iter().rev() {
            dealt_in_all += hit[0] + hit[1];
            sum = [0, 1].map(|i| hit[i] + 0.98 * sum[i]);
            far = far.map(|x| 0.98 * x);
            far[apart] += 1.0;
            if let Some([mut a, mut b]) = two {
                (a.far, b.far) = (far, far);
                (a.dealt, b.dealt) = (sum, [sum[1], sum[0]]);
                out.extend([a, b]);
            }
        }
    }
    println!("{games} real games, {} positions (each for both sides); {:.1} hp taken off a side a game", out.len(), dealt_in_all / games as f32 / 2.0);
    out
}

/// What each of our moves is worth on a real board by the table (what we get less what they get), and which was made: the other
/// moves by its odds from where we stand and `e` of the time as is worst for us. None: there was no choice.
fn worths(m: &MoveMap, odds: &Habits, b: &Board, e: f32, can: &impl Fn(usize) -> usize, of: &impl Fn(u16, u16, usize, usize) -> [f32; 2]) -> Option<(Vec<usize>, Vec<f64>, usize)> {
    worths_by(m, odds, b, e, can, of, &|_| 1.0)
}

/// `lean`: how much likelier than by its habits the other makes a move.
fn worths_by(m: &MoveMap, odds: &Habits, b: &Board, e: f32, can: &impl Fn(usize) -> usize, of: &impl Fn(u16, u16, usize, usize) -> [f32; 2], lean: &impl Fn(usize) -> f32) -> Option<(Vec<usize>, Vec<f64>, usize)> {
    let ([a, t], [wa, wb]) = (b.tiles, b.waits);
    let (from, to) = (m.place(a), m.place(t));
    let ours: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
    let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(t, wb, x)?))).collect();
    let made = ours.iter().position(|x| x.0 == b.made[0])?;
    let worth: Vec<f64> = ours.iter().map(|(x, wa2)| {
        let (mut sum, mut all, mut worst) = (0.0f64, 0.0f64, f64::MAX);
        for (y, wb2) in &theirs {
            let (a2, b2) = m.after(a, t, *x, *y);
            let [g, l] = of(a2, b2, *wa2, *wb2);
            let p = if can(wb) == 0 { 1.0 } else { odds.them(can(wa) | far_off(m, wa), from, can(wb), *y)[to] } as f64 * if g < 0.0 { clear_of(m, a, t, can(wb)) as f64 } else { 1.0 };
            let p = p * lean(*y) as f64;
            let v = ((get(g) - l) / PER_HP) as f64;
            (sum, all, worst) = (sum + p * v, all + p, worst.min(v));
        }
        0.98 * ((1.0 - e as f64) * sum / all + e as f64 * worst)
    }).collect();
    Some((ours.iter().map(|x| x.0).collect(), worth, made))
}

/// The moves the players of real games made themselves, against what the table says of them: of places alike (how far apart, both
/// dashes, whether they see each other, the game's own value as a second line) how many hp more came for every hp more the table gives
/// the move made. 1: it's right, 0: it knows nothing.
fn choices(e: &Engine, m: &MoveMap, odds: &Habits, real: &[Board], share: f32, of: impl Fn(u16, u16, usize, usize) -> [f32; 2] + Sync) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    let dash = |w: usize| match m.waits[w].dash { 0 => 0usize, 1..=6 => 1, _ => 2 };
    let boards: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.when.0 >= 60 && b.tiles[0] != b.tiles[1] && b.hp.iter().all(|h| *h >= 40.0) && b.soon[4].is_some()).collect();
    // (who chooses, our dash, theirs, how far, seen; the game; the move over the mean one, the mean one, best over the mean; hp in 12 ticks, to the end)
    let rows: Vec<([usize; 5], usize, [f64; 5])> = parallel(boards.len(), |i| {
        let b = boards[i];
        let on = of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])[0] < 0.0;
        let (goes, worth, made) = worths(m, odds, b, share, &can, &of)?;
        if goes.len() < 2 || on { return None }
        let mean = worth.iter().sum::<f64>() / worth.len() as f64;
        let best = worth.iter().copied().fold(f64::MIN, f64::max);
        let t = b.soon[4].unwrap();
        let (x, y) = (m.tile(b.tiles[0]), m.tile(b.tiles[1]));
        Some(([b.songbird as usize, dash(b.waits[0]), dash(b.waits[1]), band_of(chebyshev(x, y)), e.map.has_line_of_sight(x, y) as usize], b.game, [worth[made] - mean, mean, best - mean, (t.took[0] - t.took[1]) as f64, (b.dealt[0] - b.dealt[1]) as f64]))
    }).into_iter().flatten().collect();
    println!("the moves made in {} places, by the table: hp really more for every hp more, in 12 ticks and to the end", rows.len());
    for who in [1, 0] { for x in 0..3 { for bands in [0..2, 2..3, 3..5] {
        let mut cells = std::collections::BTreeMap::<[usize; 5], Vec<&([usize; 5], usize, [f64; 5])>>::new();
        rows.iter().filter(|r| r.0[0] == who && r.0[1] == x && bands.contains(&r.0[3])).for_each(|r| cells.entry(r.0).or_default().push(r));
        // (each about the mean of its cell; then two lines at once)
        let mut v: Vec<(usize, [f64; 4])> = Vec::new();
        let (mut up, mut top) = (0.0, 0.0);
        for c in cells.values().filter(|c| c.len() >= 50) {
            let mean: [f64; 5] = std::array::from_fn(|k| c.iter().map(|r| r.2[k]).sum::<f64>() / c.len() as f64);
            c.iter().for_each(|r| { v.push((r.1, [r.2[0] - mean[0], r.2[1] - mean[1], r.2[3] - mean[3], r.2[4] - mean[4]])); up += r.2[0]; top += r.2[2] });
        }
        if v.len() < 500 { continue }
        let s = |a: usize, b: usize| v.iter().map(|r| r.1[a] * r.1[b]).sum::<f64>();
        let det = s(0, 0) * s(1, 1) - s(0, 1) * s(0, 1);
        let line = |y: usize| {
            let (a, c) = ((s(0, y) * s(1, 1) - s(1, y) * s(0, 1)) / det, (s(1, y) * s(0, 0) - s(0, y) * s(0, 1)) / det);
            let mut by = std::collections::HashMap::<usize, f64>::new();
            v.iter().for_each(|r| { let d = r.1; *by.entry(r.0).or_default() += (d[0] * s(1, 1) - d[1] * s(0, 1)) / det * (d[y] - a * d[0] - c * d[1]) });
            (a, by.values().map(|x| x * x).sum::<f64>().sqrt(), c)
        };
        let (a, b) = (line(2), line(3));
        println!("  {}, own dash {}, {} tiles: {:6} moves, the made one {:+.2} over the mean one, the best {:+.2}; 12 ticks {:+.2} (+-{:.2}), to the end {:+.2} (+-{:.2}); the place itself {:+.2} and {:+.2}", if who == 1 { "songbird's opponents" } else { "songbird" },
            ["ready", "back in 1 to 6", "7 and more"][x], ["1 to 2", "3 to 4", "5 to 8"][if bands.start == 0 { 0 } else { bands.start - 1 }], v.len(), up / v.len() as f64, top / v.len() as f64, a.0, a.1, b.0, b.1, a.2, b.2);
    } } }
}

/// How well the odds foresee the moves the other really made: as good as choosing between so many moves (and between how many it
/// could choose), by the power-ups, by whether every weapon was as good as ready, and by how far apart they stood.
fn foresee(m: &MoveMap, odds: &[Habits], real: &[Board]) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    let mut rows: Vec<(usize, i32, usize, f64, f64, bool, bool)> = Vec::new();
    // (a stand-off: neither moved from 4 ticks before to 4 ticks after)
    let at: std::collections::HashMap<(usize, usize, usize), [u16; 2]> = real.iter().filter(|b| b.songbird).map(|b| ((b.game, b.when.1, b.when.0), b.tiles)).collect();
    let stands = |b: &Board| (1..=4).all(|k| at.get(&(b.game, b.when.1, b.when.0 + k)) == Some(&b.tiles) && at.get(&(b.game, b.when.1, b.when.0.wrapping_sub(k))) == Some(&b.tiles));
    for b in real.iter().filter(|b| b.songbird && b.tiles[0] != b.tiles[1]) {
        let ([a, t], [wa, wb]) = (b.tiles, b.waits);
        if can(wb) == 0 {
            continue;
        }
        let (from, to) = (m.place(a), m.place(t));
        let p: Vec<(usize, f32)> = (0..GOS).filter(|y| m.may(t, wb, *y).is_some()).map(|y| (y, odds[b.power].them(can(wa) | far_off(m, wa), from, can(wb), y)[to])).collect();
        let all: f32 = p.iter().map(|x| x.1).sum();
        let Some(made) = p.iter().find(|x| x.0 == b.made[1]) else { continue };
        let likeliest = p.iter().all(|x| x.1 <= made.1);
        rows.push((b.power, b.ready, far_class(chebyshev(m.tile(a), m.tile(t))), -((made.1 / all).max(1e-6) as f64).ln(), (p.len() as f64).ln(), likeliest, stands(b)));
    }
    let tell = |name: &str, of: &dyn Fn(&(usize, i32, usize, f64, f64, bool, bool)) -> bool| {
        let v: Vec<_> = rows.iter().filter(|x| of(x)).collect();
        let n = v.len().max(1) as f64;
        println!("  {name:<36} {:>7} moves: as good as choosing between {:.2} of {:.2}; the likeliest was made in {:.1}%", v.len(), (v.iter().map(|x| x.3).sum::<f64>() / n).exp(), (v.iter().map(|x| x.4).sum::<f64>() / n).exp(), 100.0 * v.iter().filter(|x| x.5).count() as f64 / n);
    };
    tell("all", &|_| true);
    tell("not in a stand-off", &|x| !x.6);
    tell("the same, weapons ready, nobody powered", &|x| !x.6 && x.1 <= 3 && x.0 == 0);
    tell("nobody powered", &|x| x.0 == 0);
    tell("weapons ready within 3 ticks", &|x| x.1 <= 3);
    tell("weapons ready, nobody powered", &|x| x.1 <= 3 && x.0 == 0);
    for k in 0..FAR.len() {
        tell(&format!("{} or less apart, not in a stand-off", FAR[k]), &|x| x.2 == k && !x.6);
    }
}

/// Does a bot that plays the table's moves get what the table says? Over stretches of 8 ticks of the real games against songbird:
/// what our bot's moves gave away by the table (the best move's worth less the one made, 0.98 of it for every tick later), and
/// what came of it: the hp both took and the table's worth at the end, less the table's worth at the start. If the table is right
/// the second is minus the first.
fn stretches(m: &MoveMap, odds: &Habits, real: &[Board], power: usize, ready: i32, e: f32, of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    const LONG: usize = 8;
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    let boards: std::collections::HashMap<(usize, usize, usize), &Board> = real.iter().filter(|b| b.songbird).map(|b| ((b.game, b.when.1, b.when.0), b)).collect();
    let z = SOON.iter().position(|x| *x == LONG).unwrap();
    let mut rows: Vec<(usize, f64, f64, f64, f64)> = Vec::new();
    for b in real.iter().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready) {
        let Some(Then { took, at: Some((t, w)) }) = b.soon[z] else { continue };
        if t[0] == t[1] || b.ticks[z] as usize != LONG {
            continue;
        }
        let mut lost = 0.0;
        let mut whole = true;
        for k in 0..LONG {
            let Some(c) = boards.get(&(b.game, b.when.1, b.when.0 + k)).filter(|c| c.tiles[0] != c.tiles[1] && c.power == power) else { whole = false; break };
            let Some((_, worth, made)) = worths(m, odds, c, e, &can, &of) else { whole = false; break };
            lost += 0.98f64.powi(k as i32) * (worth.iter().copied().fold(f64::MIN, f64::max) - worth[made]);
        }
        if !whole {
            continue;
        }
        let v = |t: [u16; 2], w: [usize; 2]| { let [g, l] = of(t[0], t[1], w[0], w[1]); ((get(g) - l) / PER_HP) as f64 };
        let end = v(t, w);
        rows.push((b.game, lost, (took[0] - took[1]) as f64 + 0.98f64.powi(LONG as i32) * end - v(b.tiles, b.waits), (took[0] - took[1]) as f64, end - v(b.tiles, b.waits)));
    }
    for half in 0..2 {
        let line: Vec<String> = [(0.0, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 6.0), (6.0, 9.0), (9.0, 13.0), (13.0, 99.0)].iter().map(|(from, to)| {
            let v: Vec<&(usize, f64, f64, f64, f64)> = rows.iter().filter(|x| x.0 % 2 == half && x.1 >= *from && x.1 < *to).collect();
            let n = v.len().max(1) as f64;
            let mean = |f: fn(&(usize, f64, f64, f64, f64)) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / n;
            let my = mean(|x| x.2);
            let mut by = std::collections::HashMap::<usize, f64>::new();
            v.iter().for_each(|x| *by.entry(x.0).or_default() += x.2 - my);
            format!("{:.1} hp ({}): {:.1} (+-{:.1}), hp taken {:+.1}, the table's worth {:+.1}", -mean(|x| x.1), v.len(), my, by.values().map(|x| x * x).sum::<f64>().sqrt() / n, mean(|x| x.3), mean(|x| x.4))
        }).collect();
        println!("  8 ticks of our bots, half {half}; by the table their moves cost, and really: {}", line.join(" | "));
    }
}

/// Is a move the table likes better really better? For real positions against songbird: how much more the move our bot really
/// made is worth by the table than its moves by habit are, against what came of it: the hp both took in the next `SOON` ticks
/// and the table's worth of where they then stood, less what the table said before; and against all that was taken from then on.
/// 1: a hp more in the table is a hp more in the game; 0: the table knows nothing.
fn judge(m: &MoveMap, odds: &Habits, real: &[Board], power: usize, ready: i32, e: f32, of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    let mut rows: Vec<(usize, f64, [Option<[f64; 5]>; SOON.len()], f64)> = Vec::new();
    // (not while a setup runs, and not where the game may soon be over: what comes is cut short there)
    for b in real.iter().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready && !b.inside && b.hp[0].min(b.hp[1]) >= 60.0) {
        let ([a, t], [wa, wb]) = (b.tiles, b.waits);
        let (from, to) = (m.place(a), m.place(t));
        let Some((ours, worth, made)) = worths(m, odds, b, e, &can, &of).filter(|x| x.0.len() > 1) else { continue };
        let ps: Vec<f64> = ours.iter().map(|x| odds.us(can(wb) | far_off(m, wb), to, can(wa), *x)[from] as f64).collect();
        let all: f64 = ps.iter().sum();
        let plain = worth.iter().zip(&ps).map(|(v, p)| v * p).sum::<f64>() / all;
        let came = std::array::from_fn(|z| b.soon[z].map(|x| {
            let end = x.at.filter(|x| x.0[0] != x.0[1]).map_or([0.0; 2], |(t, w)| { let [g, l] = of(t[0], t[1], w[0], w[1]); [get(g), l].map(|x| (x / PER_HP) as f64 * 0.98f64.powi(b.ticks[z] as i32)) });
            let took = x.took.map(|x| x as f64);
            [took[0] - took[1] + end[0] - end[1] - plain, took[0], took[1], end[0], end[1]]
        }));
        rows.push((b.game + (b.fired * 8 + far_class(chebyshev(m.tile(a), m.tile(t)))) * 100_000, worth[made] - plain, came, (b.dealt[0] - b.dealt[1]) as f64));
    }
    for half in 0..2 {
        slopes(half, &rows.iter().filter(|x| x.0 % 100_000 % 2 == half).copied().collect::<Vec<_>>());
    }
}

fn slopes(half: usize, rows: &[(usize, f64, [Option<[f64; 5]>; SOON.len()], f64)]) {
    let n = rows.len() as f64;
    let spread = (rows.iter().map(|x| x.1 * x.1).sum::<f64>() / n).sqrt();
    let slope = |f: &dyn Fn(&(usize, f64, [Option<[f64; 5]>; SOON.len()], f64)) -> Option<f64>| {
        let v: Vec<(usize, f64, f64)> = rows.iter().filter_map(|x| Some((x.0, x.1, f(x)?))).collect();
        // (only turns alike are held against each other: as far apart, and with the same weapon used in the turn or none)
        let mut alike = std::collections::HashMap::<usize, [f64; 3]>::new();
        v.iter().for_each(|x| { let a = alike.entry(x.0 / 100_000).or_default(); *a = [a[0] + 1.0, a[1] + x.1, a[2] + x.2]; });
        let v: Vec<(usize, f64, f64)> = v.iter().map(|x| { let a = alike[&(x.0 / 100_000)]; (x.0 % 100_000, x.1 - a[1] / a[0], x.2 - a[2] / a[0]) }).collect();
        let (mx, my) = (0.0, 0.0);
        let xx: f64 = v.iter().map(|x| (x.1 - mx).powi(2)).sum();
        let k = v.iter().map(|x| (x.1 - mx) * (x.2 - my)).sum::<f64>() / xx;
        // (turns of one game hang together)
        let mut by = std::collections::HashMap::<usize, f64>::new();
        v.iter().for_each(|x| *by.entry(x.0).or_default() += (x.1 - mx) * (x.2 - my - k * (x.1 - mx)));
        format!("{k:.2} (+-{:.2})", by.values().map(|x| x * x).sum::<f64>().sqrt() / xx)
    };
    let line: Vec<String> = (0..SOON.len()).map(|z| format!("{} ticks {}", SOON[z], slope(&|x| x.2[z].map(|y| y[0])))).collect();
    for (k, name) in [(1, "we take"), (2, "they take"), (3, "what we then can get"), (4, "what they then can get")] {
        println!("    {name}: {}", (0..SOON.len()).map(|z| format!("{} ticks {}", SOON[z], slope(&|x| x.2[z].map(|y| y[k])))).collect::<Vec<_>>().join(", "));
    }
    println!("  is what the table likes better really better? half {half}: {} real moves, {spread:.2} hp apart by the table; a hp more in the table is so much more in the game after {}; all that was taken after {}", rows.len(), line.join(", "), slope(&|x| Some(x.3)));
}

/// `block` the other way round.
fn from_block(m: &MoveMap, b: &[u8]) -> Vec<[f32; 2]> {
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let k = homes * w * w * n;
    assert_eq!(b.len(), 5 * k);
    let mut now = vec![[0.0; 2]; k];
    for i in 0..k {
        let (h, x, t) = (i / n / w / w, i / n % (w * w), i % n);
        let [g, l] = [0, 1].map(|z| u16::from_le_bytes([b[2 * (z * k + i)], b[2 * (z * k + i) + 1]]) as f32);
        now[(x * homes + h) * n + t] = [if b[4 * k + i] == 255 { -1.0 - g } else { g }, l];
    }
    now
}

/// The real moves against songbird by a table and the odds that go with it: how likely it made each move of both (habit alone, the
/// answers of 1 to 8 rounds), and whether a move of ours that is worth more by the table was worth more in the games.
#[allow(clippy::too_many_arguments)]
fn answered_well(m: &MoveMap, pack: &Pack, flat: &Habits, raw: &Habits, real: &[Board], ready: i32, answer: Answer, of: impl Fn(u16, u16, usize, usize) -> [f32; 2] + Sync) {
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let cans: Vec<usize> = (0..m.n_waits()).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let boards: Vec<&Board> = real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready && !b.inside && b.hp[0].min(b.hp[1]) >= 60.0).collect();
    const ROUNDS: [u32; 5] = [0, 1, 2, 3, 8];
    const FLATS: [f64; 5] = [0.4, 0.6, 0.8, 1.0, 1.2];
    const SLOPES: [f64; 6] = [0.0, 0.05, 0.1, 0.15, 0.2, 0.3];
    // for each board: what the move we made is worth more than ours by habit, that; and by whose move how unlikely it was: by habit,
    // even odds, then for `ROUNDS`; whether a setup is near
    let rows = parallel(boards.len(), |i| {
        let b = boards[i];
        let ([a, t], [wa, wb]) = (b.tiles, b.waits);
        let (from, to) = (m.place(a), m.place(t));
        let ours: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
        let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(t, wb, x)?))).collect();
        let (x, y) = (ours.iter().position(|x| x.0 == b.made[0])?, theirs.iter().position(|x| x.0 == b.made[1])?);
        let by = |h: &Habits| [ours.iter().map(|x| if cans[wa] == 0 { 1.0 } else { h.us(cans[wb] | far_off(m, wb), to, cans[wa], x.0)[from] as f64 }).collect::<Vec<f64>>(), theirs.iter().map(|x| if cans[wb] == 0 { 1.0 } else { h.them(cans[wa] | far_off(m, wa), from, cans[wb], x.0)[to] as f64 }).collect::<Vec<f64>>()];
        let ([ps, qs], [pr, qr]) = (by(flat), by(raw));
        let mut sure = vec![vec![1.0; theirs.len()]; ours.len()];
        let after: Vec<Vec<[f64; 2]>> = ours.iter().enumerate().map(|(i, (x, wa2))| theirs.iter().enumerate().map(|(j, (y, wb2))| {
            let (a2, b2) = m.after(a, t, *x, *y);
            let [g, l] = of(a2, b2, *wa2, *wb2);
            if g < 0.0 { sure[i][j] = clear_of(m, a, t, cans[wb]) as f64 }
            [(get(g) / PER_HP) as f64, (l / PER_HP) as f64]
        }).collect()).collect();
        let slope = answer.slope(PER_HP) * PER_HP as f64;
        let worth: Vec<f64> = match answer {
            Answer::Answers(_, n) => answering(&after, &ps, &qs, slope, n).each.iter().map(|v| 0.98 * (v[0] - v[1])).collect(),
            _ => after.iter().zip(&sure).map(|(row, s)| { let q: Vec<f64> = qs.iter().zip(s).map(|(q, s)| q * s).collect(); 0.98 * row.iter().zip(&q).map(|(v, q)| q * (v[0] - v[1])).sum::<f64>() / q.iter().sum::<f64>() }).collect(),
        };
        let plain = worth.iter().zip(&pr).map(|(v, p)| v * p).sum::<f64>() / pr.iter().sum::<f64>();
        let came = std::array::from_fn(|z| b.soon[z].map(|x| {
            let end = x.at.filter(|x| x.0[0] != x.0[1]).map_or([0.0; 2], |(t, w)| { let [g, l] = of(t[0], t[1], w[0], w[1]); [get(g), l].map(|x| (x / PER_HP) as f64 * 0.98f64.powi(b.ticks[z] as i32)) });
            let took = x.took.map(|x| x as f64);
            [took[0] - took[1] + end[0] - end[1] - plain, took[0], took[1], end[0], end[1]]
        }));
        let mut miss = [[f64::NAN; 2 + ROUNDS.len()]; 2];
        for (z, (h, k)) in [(&pr, x), (&qr, y)].into_iter().enumerate() {
            if h.len() > 1 { (miss[z][0], miss[z][1]) = (-(h[k] / h.iter().sum::<f64>()).ln(), (h.len() as f64).ln()) }
        }
        if slope > 0.0 {
            for (r, n) in ROUNDS.iter().enumerate() {
                let [p, q] = answering(&after, &ps, &qs, slope, *n).odds;
                for (z, (h, k)) in [(&p, x), (&q, y)].into_iter().enumerate() { if h.len() > 1 { miss[z][2 + r] = -h[k].ln() } }
            }
        }
        // (songbird's moves by other powers and slopes, two rounds)
        let mut grid = [[f64::NAN; SLOPES.len()]; FLATS.len()];
        let mut stake = 0.0;
        if qr.len() > 1 {
            for (i, f) in FLATS.iter().enumerate() {
                let [ps, qs] = [&pr, &qr].map(|h| h.iter().map(|x| x.powf(*f)).collect::<Vec<f64>>());
                for (j, s) in SLOPES.iter().enumerate() { grid[i][j] = -answering(&after, &ps, &qs, *s, 2).odds[1][y].ln() }
            }
            // (how far apart its moves are, by our habit and its own)
            let all: f64 = pr.iter().sum();
            let left: Vec<f64> = (0..qr.len()).map(|j| after.iter().zip(&pr).map(|(row, p)| p * (row[j][1] - row[j][0])).sum::<f64>() / all).collect();
            let every: f64 = qr.iter().sum();
            let mean = left.iter().zip(&qr).map(|(v, q)| q * v).sum::<f64>() / every;
            stake = (left.iter().zip(&qr).map(|(v, q)| q * (v - mean).powi(2)).sum::<f64>() / every).sqrt();
        }
        let set = { let ask = asks(m, b.arms.map(|a| Arms { waits: [0; 3], ..a }), wa, wb); [pack.best(a as usize, t as usize, ask[0]), pack.best(t as usize, a as usize, ask[1])].iter().flatten().any(|on| pack.win(*on).net > 0.0) };
        Some((b.game + (b.fired * 8 + far_class(chebyshev(m.tile(a), m.tile(t)))) * 100_000, worth[x] - plain, came, (b.dealt[0] - b.dealt[1]) as f64, ours.len() > 1, miss, set, grid, stake, b.calm))
    });
    let rows: Vec<_> = rows.into_iter().flatten().collect();
    for half in 0..2 {
        slopes(half, &rows.iter().filter(|x| x.4 && x.0 % 100_000 % 2 == half).map(|x| (x.0, x.1, x.2, x.3)).collect::<Vec<_>>());
    }
    for (z, who) in ["the others", "songbird"].iter().enumerate() {
        for (name, of) in [("all", None), ("2 or less apart", Some(0)), ("3 to 4", Some(1)), ("5 to 6", Some(2))] {
            let v: Vec<&[f64; 2 + ROUNDS.len()]> = rows.iter().filter(|x| of.is_none_or(|k| x.0 / 100_000 % 8 == k)).map(|x| &x.5[z]).filter(|x| !x[0].is_nan()).collect();
            let mean = |k: usize| v.iter().map(|x| x[k]).sum::<f64>() / v.len() as f64;
            println!("  {who}, {name}: {} moves; they miss by: habit {:.4}, even odds {:.4}; {}", v.len(), mean(0), mean(1), ROUNDS.iter().enumerate().map(|(r, n)| format!("{n} rounds {:.4}", mean(2 + r))).collect::<Vec<_>>().join(", "));
        }
    }
    let kinds: [(&str, &dyn Fn(bool, f64, bool, usize) -> bool); 8] = [("all", &|_, _, _, _| true), ("nothing on its way", &|calm, _, _, _| calm), ("a shot or a frost on its way", &|calm, _, _, _| !calm), ("a setup is on with every weapon ready", &|_, _, set, _| set),
        ("its moves under 0.5 hp apart", &|_, s, _, _| s < 0.5), ("0.5 to 1", &|_, s, _, _| (0.5..1.0).contains(&s)), ("1 to 2", &|_, s, _, _| (1.0..2.0).contains(&s)), ("2 and more", &|_, s, _, _| s >= 2.0)];
    for (name, of) in kinds {
        let v: Vec<_> = rows.iter().filter(|x| !x.5[1][0].is_nan() && of(x.9, x.8, x.6, x.0 / 100_000 % 8)).collect();
        let mean = |f: &dyn Fn(usize) -> f64| (0..v.len()).map(f).sum::<f64>() / v.len() as f64;
        println!("  songbird, {name}: {} moves, habit {:.4}, even odds {:.4}; habit to the power of {FLATS:?} (a line each), so much a hp {SLOPES:?}", v.len(), mean(&|i| v[i].5[1][0]), mean(&|i| v[i].5[1][1]));
        for i in 0..FLATS.len() { println!("      {:.4?}", [0, 1, 2, 3, 4, 5].map(|j| mean(&|k| v[k].7[i][j]))) }
    }
}

fn on_boards(real: &[Board], power: usize, ready: i32, of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    let v: Vec<([f32; 2], [f32; 2])> = real.iter().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready && b.game % 2 == 0).map(|b| (of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]), b.dealt)).collect();
    println!("  on {} real positions of the other half of the games, against songbird with these power-ups and no weapon to wait for longer than {ready} ticks:", v.len());
    println!("    we get   {}", spread(v.iter().map(|x| x.0[0]).collect()));
    println!("    they get {}", spread(v.iter().map(|x| x.0[1]).collect()));
    let mean = |f: &dyn Fn(&([f32; 2], [f32; 2])) -> f32| v.iter().map(|x| f(x) as f64).sum::<f64>() / v.len() as f64;
    let along = |f: &dyn Fn(&([f32; 2], [f32; 2])) -> f32, g: &dyn Fn(&([f32; 2], [f32; 2])) -> f32| {
        let (x, y) = (mean(f), mean(g));
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for z in &v {
            let (p, q) = (f(z) as f64 - x, g(z) as f64 - y);
            (a, b, c) = (a + p * q, b + p * p, c + q * q);
        }
        a / (b * c).sqrt()
    };
    println!("    what then happened in the games: we took {:.2}, they took {:.2}; how far the numbers go along with it (1: all the way): what we get {:.3}, what they get {:.3}, the difference {:.3}",
        mean(&|x| x.1[0]), mean(&|x| x.1[1]), along(&|x| x.0[0], &|x| x.1[0]), along(&|x| x.0[1], &|x| x.1[1]), along(&|x| x.0[0] - x.0[1], &|x| x.1[0] - x.1[1]));
}

/// What the zone alone takes from now on, going the cheapest way (as `unseen::zone_costs` of the engine, but 0.98 of it for every tick
/// later, as the table counts): by tick, then place * waits + wait. `toll` of a tick: what it takes from whoever ends the tick there.
struct Ring {
    costs: Vec<Vec<f32>>,
    /// where each move leads from place * waits + wait: place and wait
    ways: Vec<[Option<(usize, usize)>; GOS]>,
}
impl Ring {
    fn toll(e: &Engine, m: &MoveMap, tick: usize) -> Vec<f32> {
        let r = victris_engine::step::zone_radius_at(&e.rules, &e.map, tick as i32 - 1);
        m.tiles.iter().map(|t| if chebyshev(m.tile(*t), e.map.center) > r { e.rules.zone.damage_base as f32 } else { 0.0 }).collect()
    }
    fn new(e: &Engine, m: &MoveMap) -> Ring {
        let (w, last) = (m.n_waits(), e.rules.max_ticks as usize);
        let parts = m.parts();
        let ways: Vec<[Option<(usize, usize)>; GOS]> = (0..m.tiles.len() * w).map(|i| std::array::from_fn(|go| m.may(m.tiles[i / w], i % w, go).map(|to| (m.place(parts.solo[i / w][go].unwrap()), to)))).collect();
        let mut costs = vec![vec![0.0; ways.len()]];
        for tick in (0..last).rev() {
            let (toll, next) = (Ring::toll(e, m, tick), costs.last().unwrap());
            let now = ways.iter().map(|x| x.iter().flatten().map(|(q, to)| 0.98 * (toll[*q] + next[q * w + to])).fold(f32::MAX, f32::min)).collect();
            costs.push(now);
        }
        costs.reverse();
        Ring { costs, ways }
    }
    /// How many hp more than the cheapest way each move costs.
    fn more(&self, w: usize, toll: &[f32], tick: usize, i: usize) -> [Option<f32>; GOS] {
        self.ways[i].map(|x| x.map(|(q, to)| 0.98 * (toll[q] + self.costs[tick + 1][q * w + to]) - self.costs[tick][i]))
    }
}

/// The table of every tick from the last one back to `from`, with the ring in it. --lean K: a move that costs the other X hp more by the
/// ring is exp(-K X) times as likely as by its habits (without it: counted from the games first); --pushes A,B,C,D: how many
/// pushes land a tick, beside each other, that cost under 4, 8, 16 hp and more on top because of the ring; --moves TURNS OUT (--even); --at T,T,.. --out PREFIX: the blocks of these ticks.
#[allow(clippy::too_many_arguments)]
fn zone<'a>(e: &Engine, m: &MoveMap, pack: &Pack, g: &mut MoveGpu, odds: &Habits, hits: &(impl Fn(usize, usize, usize, usize) -> f32 + Sync), real: &[Board], answer: Answer, from: usize, word: &impl Fn(&str) -> Option<&'a str>) {
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let last = e.rules.max_ticks as usize;
    let ring = Ring::new(e, m);
    let radius = |tick: usize| victris_engine::step::zone_radius_at(&e.rules, &e.map, tick as i32 - 1);
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = |x: usize| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize;
    // how the real players weigh it: the K under which the moves they made are the likeliest
    let mut best = [0.0f32; 2];
    for (who, name) in ["songbird", "its opponents"].iter().enumerate() {
        let rows: Vec<([Option<(f32, f32)>; GOS], usize)> = real.iter().filter(|b| b.songbird == (who == 0) && b.when.0 >= 200 && b.when.0 < last && b.tiles[0] != b.tiles[1]).filter_map(|b| {
            let ([a, t], [wa, wb]) = (b.tiles.map(|t| m.place(t)), b.waits);
            let more = ring.more(w, &Ring::toll(e, m, b.when.0), b.when.0, t * w + wb);
            more[b.made[1]]?;
            if can(wb) == 0 || !more.iter().flatten().any(|x| *x > 0.05) { return None }
            let odds = |y: usize| if who == 0 { odds.them(can(wa) | far_off(m, wa), a, can(wb), y)[t] } else { odds.us(can(wa) | far_off(m, wa), a, can(wb), y)[t] };
            Some((std::array::from_fn(|y| more[y].map(|x| (odds(y), x))), b.made[1]))
        }).collect();
        let likely = |k: f32| rows.iter().map(|(row, made)| { let of = |x: (f32, f32)| (x.0.max(1e-6) * (-k * x.1).exp()) as f64; (of(row[*made].unwrap()) / row.iter().flatten().map(|x| of(*x)).sum::<f64>()).ln() }).sum::<f64>() / rows.len() as f64;
        let ks: Vec<f32> = (0..60).map(|i| if i == 0 { 0.0 } else { 0.01 * 1.12f32.powi(i) }).collect();
        let k = ks.iter().copied().max_by(|x, y| likely(*x).total_cmp(&likely(*y))).unwrap();
        let cost = |row: &([Option<(f32, f32)>; GOS], usize), k: f32| { let (s, all) = row.0.iter().flatten().fold((0.0, 0.0), |s, x| { let p = x.0 * (-k * x.1).exp(); (s.0 + p * x.1, s.1 + p) }); s / all };
        let mean = |f: &dyn Fn(&([Option<(f32, f32)>; GOS], usize)) -> f32| rows.iter().map(f).sum::<f32>() / rows.len() as f32;
        println!("{name}: {} moves of which some cost more by the ring: a hp more makes one {:.3} times as likely (K {k:.3}); their mean log odds {:.4}, {:.4} without; hp more than the cheapest: really {:.3}, by K {:.3}, by habit {:.3}",
            rows.len(), (-k).exp(), likely(k), likely(0.0), mean(&|r| r.0[r.1].unwrap().1), mean(&|r| cost(r, k)), mean(&|r| cost(r, 0.0)));
        best[who] = k;
    }
    let lean: f32 = word("--lean").map_or(best[0], |x| x.parse().unwrap());
    let pushes: [f32; 4] = word("--pushes").map_or([0.0; 4], |x| { let v: Vec<f32> = x.split(',').map(|x| x.parse().unwrap()).collect(); [v[0], v[1], v[2], v[3]] });
    let often = move |c: f32| if c <= 0.0 { 0.0 } else if c < 4.0 { pushes[0] } else if c < 8.0 { pushes[1] } else if c < 16.0 { pushes[2] } else { pushes[3] };
    // the turns whose moves are to be judged, by tick
    let args: Vec<String> = std::env::args().collect();
    let evens = args.iter().any(|a| a == "--even");
    let turns: Vec<serde_json::Value> = word("--moves").map_or(Vec::new(), |f| std::fs::read_to_string(f).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect());
    let mut said = vec![String::from("[]"); turns.len()];
    let at: Vec<usize> = word("--at").map_or(Vec::new(), |x| x.split(',').map(|x| x.parse().unwrap()).collect());
    // --settled TABLE: these turns by the table without a ring and what the cheapest way costs each by itself instead
    let settled = word("--settled").map(|f| from_block(m, &std::fs::read(f).unwrap()));
    let small_one = word("--small").map(Small::read);
    let share = match answer { Answer::SeesFor(x) => x, _ => 0.0 };
    let place = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
    // what comes after a setup: the mean over real places while the ring is as wide
    let typical = |r: i32| -> Vec<usize> { real.iter().filter(|b| b.power == 0 && b.tiles[0] != b.tiles[1] && radius(b.when.0) == r).map(|b| place(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])).collect() };
    let later = |now: &[[f32; 2]], v: &[usize]| v.iter().map(|i| now[*i]).fold([0f64; 2], |s, x| [s[0] + get(x[0]) as f64, s[1] + x[1] as f64]).map(|x| (x / v.len() as f64) as f32);
    // beside each other: where a push of 3 tiles ends
    let pushed: Vec<(usize, usize, usize)> = (0..n).flat_map(|a| (1..9).filter_map(move |d| {
        let v = victris_engine::geom::DIR_VEC[d - 1];
        let p = m.tile(m.tiles[a]);
        let mut to = [p[0] + v[0], p[1] + v[1]];
        if !m.is_floor(to) || e.map.step_blocked(p, d as u8 - 1) { return None }
        let b = m.place(m.tile_at(to));
        for _ in 0..3 { if e.map.step_blocked(to, d as u8 - 1) { break } to = [to[0] + v[0], to[1] + v[1]]; }
        Some((a, b, m.place(m.tile_at(to))))
    })).collect();
    // how often a push is used right beside the other, by what the ring costs it on top when it lands (from tick 240 on)
    for (who, name) in ["songbird", "its opponents"].iter().enumerate() {
        // (and the same over all ticks beside the other, the push ready or not: how many pushes a tick there really are)
        let (mut by, mut any) = ([[0usize; 2]; 5], [0usize; 5]);
        for b in real.iter().filter(|b| b.songbird == (who == 1) && b.when.0 >= 240 && b.when.0 < last) {
            let (p, q) = (m.place(b.tiles[0]), m.place(b.tiles[1]));
            if let Some(x) = pushed.iter().find(|x| x.0 == p && x.1 == q) {
                let toll = Ring::toll(e, m, b.when.0);
                let cost = |p: usize| 0.98 * (toll[p] + ring.costs[b.when.0 + 1][p * w + b.waits[1]]);
                let k = match cost(x.2) - cost(q) { c if c <= 0.01 => 0, c if c < 4.0 => 1, c if c < 8.0 => 2, c if c < 16.0 => 3, _ => 4 };
                any[k] += 1;
                if b.cool[0][1] > 0 { continue }
                by[k][0] += 1;
                by[k][1] += (b.fired == 2) as usize;
            }
        }
        println!("{name}, push ready and beside the other, by what the ring adds (nothing, under 4, 8, 16 hp, more): {}", by.map(|x| format!("{} of {} ({:.3})", x[1], x[0], x[1] as f64 / x[0].max(1) as f64)).join(", "));
        println!("{name}, beside the other, push ready or not: {}", (0..5).map(|k| format!("{} of {} ({:.3})", by[k][1], any[k], by[k][1] as f64 / any[k].max(1) as f64)).collect::<Vec<_>>().join(", "));
    }
    let mut ms = g.pass_begin(0).unwrap();
    let t0 = Instant::now();
    let (mut r, mut usual, mut after) = (i32::MIN, vec![], [0.0; 2]);
    let mut means = vec![[0f32; 2]; 4];
    // (--late FROM --out PREFIX: the end of the game in a small form, see `put_late`)
    let first: usize = word("--late").map_or(usize::MAX, |x| x.parse().unwrap());
    let mut late: Vec<(usize, Vec<u16>)> = Vec::new();
    // (--near R: the places at most so far from the middle; --keep T,T,..: only these ticks, --best N: which N would be the best, by a share of all)
    let wide = near(m, e, word("--near").map_or(NEAR, |x| x.parse().unwrap()));
    let keep: Option<Vec<usize>> = word("--keep").map(|x| x.split(',').map(|x| x.parse().unwrap()).collect());
    let best_of: Option<usize> = word("--best").map(|x| x.parse().unwrap());
    // (--real: the real places from there on, by who is outside of the ring: what each lost to the end, what the tables say)
    let hold = args.iter().any(|a| a == "--real");
    let mut held: Vec<(usize, usize, usize, [f64; 6], [Option<[f64; 3]>; 2])> = Vec::new();
    let mut then_: std::collections::HashMap<(usize, usize, usize), [f64; 2]> = Default::default();
    // (by who is outside: over 12 ticks what the ring took from it, by the cheapest way, what it lost in all, what it took from the other, what the tables have too much)
    let mut outs: std::collections::HashMap<(bool, usize), Vec<(usize, [f64; 6])>> = Default::default();
    let where_: std::collections::HashMap<(usize, usize, usize), (u16, usize)> = if hold { real.iter().map(|b| ((b.game, b.when.0, b.when.1), (b.tiles[1], b.waits[1]))).collect() } else { Default::default() };
    let check: Vec<usize> = word("--check").map_or(Vec::new(), |x| x.split(',').map(|x| x.parse().unwrap()).collect());
    for tick in (from..last).rev() {
        if radius(tick) != r {
            r = radius(tick);
            usual = typical(r);
            println!("tick {tick}: the ring is {r} wide; {} real places", usual.len());
        }
        let toll = Ring::toll(e, m, tick);
        g.toll(&toll);
        let moves: Vec<[Option<f32>; GOS]> = (0..n * w).map(|i| ring.more(w, &toll, tick, i)).collect();
        let leans: Vec<[f32; GOS]> = moves.iter().map(|x| x.map(|x| x.map_or(1.0, |x| (-lean * x).exp()))).collect();
        g.lean(&leans);
        for (k, v) in turns.iter().enumerate().filter(|(_, v)| v["tick"].as_u64() == Some(tick as u64)) {
            let who = |k: &str| { let x = &v[k]; let n = |k: &str| x[k].as_i64().unwrap() as i32; (m.tile_at([x["at"][0].as_i64().unwrap() as i32, x["at"][1].as_i64().unwrap() as i32]), m.wait(n("step"), n("dash"))) };
            let ((a, wa), (b, wb)) = (who("us"), who("them"));
            let (Some(wa), Some(wb)) = (wa, wb) else { continue };
            if a == b { continue }
            let board = Board { tiles: [a, b], waits: [wa, wb], made: [0, 0], ..real[0].clone() };
            let now = settled.as_deref().unwrap_or(g.both()[0]);
            let of = |a: u16, b: u16, wa: usize, wb: usize| {
                let costs = |t: u16, x: usize| if settled.is_some() { let p = m.place(t); (toll[p] + ring.costs[tick + 1][p * w + x]) * PER_HP } else { 0.0 };
                // (--small PREFIX: as the bot reads the small form, the table without a ring where it has no place)
                if let Some(x) = small_one.as_ref().and_then(|s| Some([s.at(m, tick + 1, a, b, wa, wb)? + toll[m.place(b)] * PER_HP, s.at(m, tick + 1, b, a, wb, wa)? + toll[m.place(a)] * PER_HP])) {
                    return if now[place(a, b, wa, wb)][0] < 0.0 { [-1.0 - x[0], x[1]] } else { x };
                }
                let read = |a: u16, b: u16, wa: usize, wb: usize| { let x = now[place(a, b, wa, wb)]; let c = costs(b, wb); [if x[0] < 0.0 { x[0] - c } else { x[0] + c }, x[1] + costs(a, wa)] };
                let x = read(a, b, wa, wb);
                if !evens || a == b { return x }
                let y = read(b, a, wb, wa);
                let (g, l) = ((get(x[0]) + y[1]) / 2.0, (x[1] + get(y[0])) / 2.0);
                [if x[0] < 0.0 { -1.0 - g } else { g }, l]
            };
            let from = m.place(b) * w + wb;
            if let Some((goes, worth, _)) = worths_by(m, odds, &board, share, &can, &of, &|y| leans[from][y]) {
                let rows: Vec<(i32, i32, bool, f64)> = goes.iter().zip(&worth).map(|(g, x)| { let d = if *g == 0 { [0, 0] } else { victris_engine::geom::DIR_VEC[(g - 1) % 8] }; (d[0], d[1], *g > 8, *x) }).collect();
                said[k] = serde_json::to_string(&rows).unwrap();
            }
        }
        // (a setup takes 3 ticks: what comes after it is what the table 3 ticks on says)
        let _ = &mut after;
        after = means[means.len() - 3];
        ms += g.pass(0, answer, 1, false, false, after).unwrap();
        // (--check T,T,..: these ticks worked out again on the cores)
        if check.contains(&tick) {
            *LEANS.write().unwrap() = Some(leans.clone());
            let [now, then] = g.both();
            println!("tick {tick}:");
            once_more(m, pack, odds, hits, now, then, g.best_goes(), g.answers(), 0, 0, answer, after);
        }
        if pushes != [0.0; 4] {
            // (hp more when pushed from here than when not, by place and wait of the one pushed)
            let cost = |p: usize, x: usize| 0.98 * (toll[p] + ring.costs[tick + 1][p * w + x]);
            g.pushed(&pushed, &|to: usize, at: usize, x: usize| { let c = cost(to, x) - cost(at, x); often(c) * c.max(0.0) });
        }
        means.push(later(g.both()[0], &usual));
        if tick >= first && tick <= LAST && keep.as_ref().is_none_or(|k| k.contains(&tick)) {
            let mut all = small(m, g.both()[0], &wide);
            // (--steps N: so many steps to a hp, for a file that packs well)
            if let Some(s) = word("--steps").map(|x| PER_HP / x.parse::<f32>().unwrap()) { all.iter_mut().for_each(|x| *x = ((*x as f32 / s).round() * s).min(65535.0 - 65535.0 % s) as u16) }
            late.push((tick, if best_of.is_some() { all.into_iter().step_by(17).collect() } else { all }));
        }
        if hold {
            let now = g.both()[0];
            for b in real.iter().filter(|b| b.power == 0 && b.when.0 == tick && b.tiles[0] != b.tiles[1]) {
                let read = |now: &[[f32; 2]], cost: &dyn Fn(usize, usize) -> f32| {
                    let (x, y) = (now[place(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1])], now[place(b.tiles[1], b.tiles[0], b.waits[1], b.waits[0])]);
                    [(get(x[0]) + y[1]) / 2.0 / PER_HP + cost(m.place(b.tiles[1]), b.waits[1]), (x[1] + get(y[0])) / 2.0 / PER_HP + cost(m.place(b.tiles[0]), b.waits[0])].map(|x| x as f64)
                };
                let a = read(now, &|_, _| 0.0);
                let s = settled.as_deref().map_or([0.0; 2], |t| read(t, &|p, x| ring.costs[tick][p * w + x]));
                let out = b.tiles.map(|t| (chebyshev(m.tile(t), e.map.center) - r).max(0) as usize);
                then_.insert((b.game, b.when.0, b.when.1), [a[0] - a[1], s[0] - s[1]]);
                // (what each table has too much on our side: now, less what came in 12 and 20 ticks and what it says then)
                let off = [4, 5].map(|z| {
                    let t = b.soon[z]?;
                    let g = 0.98f64.powi(b.ticks[z] as i32);
                    let later = match t.at { None => [0.0; 2], Some(_) => *then_.get(&(b.game, b.when.0 + b.ticks[z] as usize, b.when.1))? };
                    let came = (t.took[0] - t.took[1]) as f64;
                    Some([came, a[0] - a[1] - came - g * later[0], s[0] - s[1] - came - g * later[1]])
                });
                if out[0] == 0 && out[1] > 0 {
                    // (a tick that is missing: as the one before it, at most 4 of them, the last one there)
                    let mut path: Vec<Option<&(u16, usize)>> = (1..=12).map(|k| where_.get(&(b.game, tick + k, b.when.1))).collect();
                    if path[11].is_some() && path.iter().filter(|x| x.is_none()).count() <= 4 { for k in 0..12 { if path[k].is_none() { path[k] = if k == 0 { where_.get(&(b.game, tick, b.when.1)) } else { path[k - 1] } } } }
                    if let (true, Some(o), Some(z)) = (path.iter().all(|x| x.is_some()), off[0], b.soon[4]) {
                        let paid: f64 = path.iter().enumerate().map(|(k, x)| 0.98f64.powi(k as i32 + 1) * Ring::toll(e, m, tick + k)[m.place(x.unwrap().0)] as f64).sum();
                        let end = path[11].unwrap();
                        let least = (ring.costs[tick][m.place(b.tiles[1]) * w + b.waits[1]] - 0.98f32.powi(12) * ring.costs[tick + 12][m.place(end.0) * w + end.1]) as f64;
                        outs.entry((b.songbird, if out[1] == 1 { 1 } else { 2 })).or_default().push((b.game, [paid, least, z.took[0] as f64, z.took[1] as f64, o[1], o[2]]));
                    }
                }
                held.push((b.game, out[0], out[1], [b.dealt[0] as f64, b.dealt[1] as f64, a[0], a[1], s[0], s[1]], off));
            }
        }
        if at.contains(&tick) || tick == from {
            println!("  tick {tick}: at real places of this ring {:.2} and {:.2}; the zone takes {:.2} there by the cheapest way", means.last().unwrap()[0] / PER_HP, means.last().unwrap()[1] / PER_HP, 0.0);
            if let Some(to) = word("--out") {
                std::fs::write(format!("{to}-{tick}.still"), block(m, g.both()[0], g.best_goes(), g.answers(), word("--fine").map_or(1.0, |x| x.parse().unwrap()))).unwrap();
            }
        }
    }
    println!("{} ticks: {ms:.0} ms on the GPU, {:.1?} in all", last - from, t0.elapsed());
    if hold {
        for who in [true, false] { for far in [1, 2] {
            let Some(v) = outs.get(&(who, far)) else { continue };
            let n = v.len() as f64;
            let c: [f64; 6] = std::array::from_fn(|k| v.iter().map(|x| x.1[k]).sum::<f64>() / n);
            let err: [f64; 6] = std::array::from_fn(|k| { let mut by: std::collections::HashMap<usize, f64> = Default::default(); for x in v { *by.entry(x.0).or_default() += x.1[k] - c[k] } by.values().map(|s| s * s).sum::<f64>().sqrt() / n });
            println!("{} outside by {}, the other inside: {} places; in 12 ticks the ring took {:.1} (+-{:.1}), {:.1} more than it had to; it lost {:.1} (+-{:.1}) in all, the other {:.1} (+-{:.1}); the table has it too far behind by {:.1} (+-{:.1}), the settled one by {:.1} (+-{:.1})",
                if who { "songbird" } else { "its opponent" }, if far == 1 { "1" } else { "2 and more" }, v.len(), c[0], err[0], c[0] - c[1], c[2], err[2], c[3], err[3], c[4], err[4], c[5], err[5]);
        } }
        println!("real places from tick {from} on, by how far each is outside of the ring: how many, games; to the end the other loses, the first loses, less: really | by this table | by the settled one and the cheapest way in");
        for (us, a) in [("inside", 0..=0), ("1", 1..=1), ("2-3", 2..=3), ("4 and more", 4..=99usize)] {
            for (them, b) in [("inside", 0..=0), ("1", 1..=1), ("2-3", 2..=3), ("4 and more", 4..=99usize)] {
                let v: Vec<_> = held.iter().filter(|x| a.contains(&x.1) && b.contains(&x.2)).collect();
                if v.len() < 30 { continue }
                let n = v.len() as f64;
                let c: [f64; 6] = std::array::from_fn(|k| v.iter().map(|x| x.3[k]).sum::<f64>() / n);
                let mut by: std::collections::HashMap<usize, [f64; 3]> = Default::default();
                let d = |x: &[f64; 6], k: usize| x[2 * k] - x[2 * k + 1];
                for x in &v { let s = by.entry(x.0).or_default(); (0..3).for_each(|k| s[k] += d(&x.3, k) - d(&c, k)); }
                let err = by.values().map(|s| s[0] * s[0]).sum::<f64>().sqrt() / n;
                let along = |k: usize| { let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0); for x in &v { let (p, q) = (d(&x.3, k) - d(&c, k), d(&x.3, 0) - d(&c, 0)); xy += p * q; xx += p * p; yy += q * q } xy / (xx * yy).sqrt().max(1e-9) };
                for (z, ticks) in [(0, 12), (1, 20)] {
                    let u: Vec<(usize, [f64; 3])> = v.iter().filter_map(|x| Some((x.0, x.4[z]?))).collect();
                    let n = u.len().max(1) as f64;
                    let c: [f64; 3] = std::array::from_fn(|k| u.iter().map(|x| x.1[k]).sum::<f64>() / n);
                    let err: [f64; 3] = std::array::from_fn(|k| { let mut by: std::collections::HashMap<usize, f64> = Default::default(); for x in &u { *by.entry(x.0).or_default() += x.1[k] - c[k] } by.values().map(|s| s * s).sum::<f64>().sqrt() / n });
                    let root: [f64; 2] = [1, 2].map(|k: usize| (u.iter().map(|x| x.1[k].powi(2)).sum::<f64>() / n).sqrt());
                    println!("      {ticks} ticks ({}): came {:+.1} (+-{:.1}); has us too far ahead by {:+.1} (+-{:.1}), the settled one by {:+.1} (+-{:.1}); root of the mean square {:.1} and {:.1}", u.len(), c[0], err[0], c[1], err[1], c[2], err[2], root[0], root[1]);
                }
                println!("  we {us}, they {them}: {} of {} games; {:.1} {:.1} {:+.1} (+-{err:.1}) | {:.1} {:.1} {:+.1}, goes along {:.2} | {:.1} {:.1} {:+.1}, goes along {:.2}", v.len(), by.len(), c[0], c[1], c[0] - c[1], c[2], c[3], c[2] - c[3], along(1), c[4], c[5], c[4] - c[5], along(2));
            }
        }
    }
    if let Some(many) = best_of {
        late.reverse();
        best_ticks(&late, many);
    } else if !late.is_empty() {
        late.reverse();
        put_late(e, m, &late, &radius, word("--out"), &wide, keep.is_some());
    }
    if let Some(i) = args.iter().position(|a| a == "--moves") {
        std::fs::write(&args[i + 2], said.join("\n") + "\n").unwrap();
    }
}

/// The places at most `r` from the middle, in the order of the map.
fn near(m: &MoveMap, e: &Engine, r: i32) -> Vec<u16> {
    m.tiles.iter().copied().filter(|t| chebyshev(m.tile(*t), e.map.center) <= r).collect()
}

/// What we get, read from both sides (what they get is the same with the two swapped), 512 to 1 hp, to the nearest 1/32 hp: by our place (the homes among
/// `tiles`), our wait, their wait, their place (`tiles`).
fn small(m: &MoveMap, now: &[[f32; 2]], tiles: &[u16]) -> Vec<u16> {
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let place = |a: u16, b: u16, wa: usize, wb: usize| { let (h, by) = m.home_of(a); ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by)) };
    let ours: Vec<u16> = m.homes.iter().copied().filter(|h| tiles.contains(h)).collect();
    parallel(ours.len(), |h| (0..w * w).flat_map(|x| tiles.iter().map(move |b| (x, *b))).map(|(x, b)| {
        let a = ours[h];
        if a == b { return 0 }
        ((get(now[place(a, b, x / w, x % w)][0]) + now[place(b, a, x % w, x / w)][1]) / 32.0).round().clamp(0.0, 4095.0) as u16 * 16
    }).collect::<Vec<u16>>()).concat()
}

/// How far from the middle the small tables go.
const NEAR: i32 = 5;
const LAST: usize = 550;

/// The end of the game: of the tables of every tick those of some ticks, close together before the ring closes, one file and what is
/// in it. Between two of them a straight line; how far off it is, is said.
fn put_late(e: &Engine, m: &MoveMap, late: &[(usize, Vec<u16>)], radius: &(impl Fn(usize) -> i32 + Sync), out: Option<&str>, tiles: &[u16], every: bool) {
    // (the last ones of all: next to no game gets there)
    let late = &late[..late.iter().position(|x| x.0 > LAST).unwrap_or(late.len())];
    let last = late.last().unwrap().0;
    // (the first tick with the narrower ring counts as the next ring's)
    let kept: Vec<usize> = (0..late.len()).filter(|k| {
        let t = late[*k].0;
        let next = (t..=last).find(|x| radius(*x) < radius(t));
        let since = t - (0..=t).rev().take_while(|x| radius(*x) == radius(t)).last().unwrap();
        every || *k == 0 || t == last || since == 0 || match next.map(|x| x - t) { Some(0..=10) => true, Some(11..=20) => next.unwrap() % 4 == t % 4, Some(_) => since % 8 == 0, None => since % 16 == 8 }
    }).collect();
    let homes: Vec<u16> = m.homes.iter().copied().filter(|h| tiles.contains(h)).collect();
    let inside = |t: u16, tick: usize| chebyshev(m.tile(t), e.map.center) <= radius(tick);
    let w2 = m.n_waits() * m.n_waits();
    let mut far = parallel(late.len(), |y| {
        if kept.contains(&y) { return Vec::new() }
        let (x, z) = (*kept.iter().rfind(|k| **k < y).unwrap(), *kept.iter().find(|k| **k > y).unwrap());
        let part = (late[y].0 - late[x].0) as f32 / (late[z].0 - late[x].0) as f32;
        (0..late[y].1.len()).step_by(3).filter(|i| inside(homes[i / tiles.len() / w2], late[y].0) && inside(tiles[i % tiles.len()], late[y].0)).map(|i| {
            ((1.0 - part) * late[x].1[i] as f32 + part * late[z].1[i] as f32 - late[y].1[i] as f32).abs() / PER_HP
        }).collect()
    }).concat();
    far.sort_by(f32::total_cmp);
    let q = |q: f64| if far.is_empty() { 0.0 } else { far[((far.len() - 1) as f64 * q) as usize] };
    println!("the end of the game: {} of {} ticks kept, {} places, {} homes, {:.1} MB; both in the ring a straight line between them is {:.2} hp off in half the places, 9 of 10 {:.2}, 99 of 100 {:.2}, at most {:.2}: {:?}",
        kept.len(), late.len(), tiles.len(), homes.len(), kept.iter().map(|k| 2 * late[*k].1.len()).sum::<usize>() as f64 / 1e6, q(0.5), q(0.9), q(0.99), q(1.0), kept.iter().map(|k| late[*k].0).collect::<Vec<_>>());
    let Some(out) = out else { return };
    std::fs::write(format!("{out}.u16"), kept.iter().flat_map(|k| late[*k].1.iter().flat_map(|x| x.to_le_bytes())).collect::<Vec<u8>>()).unwrap();
    std::fs::write(format!("{out}.json"), serde_json::to_string(&serde_json::json!({ "map": e.map.name, "per_hp": PER_HP, "waits": m.waits.iter().map(|x| [x.step, x.dash, x.held]).collect::<Vec<_>>(), "ticks": kept.iter().map(|k| late[*k].0).collect::<Vec<_>>(),
        "homes": homes.iter().map(|t| m.tile(*t)).collect::<Vec<_>>(), "tiles": tiles.iter().map(|t| m.tile(*t)).collect::<Vec<_>>() })).unwrap()).unwrap();
}

/// Which `many` ticks to keep so that a straight line between them is the least off (in the mean of the squares, first and last kept).
fn best_ticks(late: &[(usize, Vec<u16>)], many: usize) {
    let n = late.len();
    let off = |x: usize, y: usize, z: usize| -> f64 {
        let part = (late[y].0 - late[x].0) as f32 / (late[z].0 - late[x].0) as f32;
        late[y].1.iter().zip(&late[x].1).zip(&late[z].1).map(|((c, a), b)| (((1.0 - part) * *a as f32 + part * *b as f32 - *c as f32) / PER_HP).powi(2) as f64).sum::<f64>() / late[y].1.len() as f64
    };
    // (a stretch of at most 40 ticks)
    let cost: Vec<Vec<f64>> = parallel(n, |x| vec![(x + 1..n.min(x + 41)).map(|z| (x + 1..z).map(|y| off(x, y, z)).sum::<f64>()).collect::<Vec<f64>>()]).into_iter().flatten().collect();
    let mut best = vec![vec![(f64::MAX, 0usize); n]; many];
    best[0][0].0 = 0.0;
    for k in 1..many { for z in 1..n { for x in z.saturating_sub(40)..z {
        let c = best[k - 1][x].0;
        if c < f64::MAX && c + cost[x][z - x - 1] < best[k][z].0 { best[k][z] = (c + cost[x][z - x - 1], x) }
    } } }
    for k in (4..many).step_by(4).chain([many - 1]) {
        if best[k][n - 1].0 == f64::MAX { continue }
        let (mut at, mut v) = (n - 1, vec![late[n - 1].0]);
        for j in (1..=k).rev() { at = best[j][at].1; v.push(late[at].0) }
        v.reverse();
        println!("{} ticks: {:.3} hp off in the root of the mean square over all ticks; {}", k + 1, (best[k][n - 1].0 / n as f64).sqrt(), v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
    }
}

/// What `put_late` wrote.
struct Small {
    ticks: Vec<usize>,
    /// by tile, its place among the homes and the tiles
    homes: std::collections::HashMap<[i32; 2], usize>,
    tiles: std::collections::HashMap<[i32; 2], usize>,
    of: Vec<u16>,
}
impl Small {
    fn read(f: &str) -> Small {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{f}.json")).unwrap()).unwrap();
        let list = |k: &str| serde_json::from_value::<Vec<[i32; 2]>>(v[k].clone()).unwrap().into_iter().enumerate().map(|(i, t)| (t, i)).collect();
        Small { ticks: serde_json::from_value(v["ticks"].clone()).unwrap(), homes: list("homes"), tiles: list("tiles"), of: std::fs::read(format!("{f}.u16")).unwrap().chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect() }
    }
    /// What the one on `a` gets, `tick` the one that begins then.
    fn at(&self, m: &MoveMap, tick: usize, a: u16, b: u16, wa: usize, wb: usize) -> Option<f32> {
        let (h, by) = m.home_of(a);
        let (h, b) = (*self.homes.get(&m.tile(h))?, *self.tiles.get(&m.tile(m.image(b, by)))?);
        let z = self.ticks.iter().position(|t| *t >= tick)?;
        let k = |t: usize| self.of[(((t * self.homes.len() + h) * m.n_waits() + wa) * m.n_waits() + wb) * self.tiles.len() + b] as f32;
        if self.ticks[z] == tick { return Some(k(z)) }
        if z == 0 { return None }
        let part = (tick - self.ticks[z - 1]) as f32 / (self.ticks[z] - self.ticks[z - 1]) as f32;
        Some((1.0 - part) * k(z - 1) + part * k(z))
    }
}

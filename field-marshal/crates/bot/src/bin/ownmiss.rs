//! ownmiss: which in-sight positions of the lesson games the store of solved positions does not have. Works on the
//! lesson files alone (`ownlog`): every position is there as its side believed it, so the games need log nothing.
//!   ownmiss scan MAP STORE OUT GENERATION...   one file OUT/GENERATION.met a folder of lesson files, once
//!   ownmiss table MAP OUT NEWEST               how many different positions, what the store has, what the most frequent cover
//!   ownmiss list MAP STORE OUT LESSONS FILE SENT MOST   the positions met in more than one game that it lacks and that SENT does not name yet
//!                                              (their names are added to SENT), whole but for the shots in the air (those stand
//!                                              beside them), most often met first, then most hp lost
//!                                              With GIVES=solved.store.gives: those it HAS, but without what the other moves give up (only
//!                                              with that does an answer narrow the search's choice), most turns times hp lost first
use marshal::solved::Book;
use marshal::window::Window;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::ownlog::{Game, SEEN, STORED};
use victris_engine::{Engine, State};

/// Ticks an answer must reach (as in `ownplay`; the environment's TICKS asks for another), the ticks the names are for,
/// the most looked for, and the ticks after a position whose hp is counted.
fn least() -> u32 {
    std::env::var("TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(6)
}
const D: u32 = 7;
const MOST: u32 = 8;
const AFTER: i32 = 7;
/// What is left out of the position.
const KINDS: [&str; N] = ["whole position", "without shots"];
const N: usize = 2;

/// One turn in sight.
#[derive(Clone, Copy)]
struct Met {
    /// the position's name whichever side looks, by what is left out
    key: [u128; N],
    game: u64,
    tick: i32,
    me: u8,
    /// bit k: the store answers it with that left out
    has: u8,
    /// hp this side lost and took off the other in the ticks after
    lost: u8,
    dealt: u8,
}
const SIZE: usize = 16 * N + 8 + 4 + 4;

impl Met {
    fn put(&self, o: &mut Vec<u8>) {
        self.key.iter().for_each(|k| o.extend(k.to_be_bytes()));
        o.extend(self.game.to_be_bytes());
        o.extend(self.tick.to_be_bytes());
        o.extend([self.me, self.has, self.lost, self.dealt]);
    }
    fn get(b: &[u8]) -> Met {
        Met {
            key: [0, 1].map(|k| u128::from_be_bytes(b[k * 16..k * 16 + 16].try_into().unwrap())),
            game: u64::from_be_bytes(b[16 * N..16 * N + 8].try_into().unwrap()),
            tick: i32::from_be_bytes(b[16 * N + 8..16 * N + 12].try_into().unwrap()),
            me: b[SIZE - 4], has: b[SIZE - 3], lost: b[SIZE - 2], dealt: b[SIZE - 1],
        }
    }
}

/// (the key without shots, as the store's threads settled it: the shots out, everything else in, frost too)
fn without(s: &State, k: usize) -> State {
    let mut t = *s;
    if k >= 1 { t.n_projectiles = 0; }
    t
}

fn games(dir: &Path) -> Vec<Game> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "own")).collect();
    l.sort();
    let mut once = HashSet::new();
    l.iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).filter(|g| once.insert(g.id)).collect()
}

fn scan(e: &Engine, store: &str, out: &Path, dirs: &[String]) {
    let book = Book::open(store, least(), MOST).unwrap();
    let kept: &'static Engine = Box::leak(Box::new(e.clone()));
    let win = Window::new(kept);
    for d in dirs {
        let d = Path::new(d);
        let to = out.join(format!("{}.met", d.file_name().unwrap().to_string_lossy()));
        if to.exists() { continue; }
        let all = games(d);
        if all.is_empty() { continue; }
        let next = AtomicUsize::new(0);
        let got: Mutex<Vec<(usize, Vec<Met>)>> = Default::default();
        std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
            let i = next.fetch_add(1, Relaxed);
            let Some(g) = all.get(i) else { break };
            assert!(g.map == e.map.name);
            let mut m = Vec::new();
            for me in 0..2usize {
                let own: Vec<_> = g.recs.iter().filter(|r| r.me as usize == me).collect();
                let end = own.last().map_or(0, |r| r.tick);
                // (the last blow is in no record: whoever lost before the clock ran out lost what it had left)
                let fell = (if me == 0 { g.z } else { -g.z }) < 0 && end + 1 < e.rules.max_ticks;
                let won = (if me == 0 { g.z } else { -g.z }) > 0 && end + 1 < e.rules.max_ticks;
                for (j, r) in own.iter().enumerate() {
                    if r.kind != SEEN && r.kind != STORED { continue; }
                    let (mut lost, mut last) = (0, r.s.fighters[me].hp);
                    let mut dealt = 0;
                    for q in own[j + 1..].iter().take_while(|q| q.tick <= r.tick + AFTER) {
                        let hp = q.s.fighters[me].hp;
                        lost += (last - hp).max(0);
                        last = hp;
                        dealt = q.s.fighters[me].damage_dealt - r.s.fighters[me].damage_dealt;
                    }
                    if end < r.tick + AFTER {
                        if fell { lost += last; }
                        if won { dealt += own.last().unwrap().s.fighters[1 - me].hp.max(0); }
                    }
                    let mut v = Met { key: [0; N], game: g.id, tick: r.tick, me: me as u8, has: 0, lost: lost.clamp(0, 255) as u8, dealt: dealt.clamp(0, 255) as u8 };
                    for k in 0..N {
                        let same = k == 1 && r.s.n_projectiles == 0;
                        if same {
                            v.key[k] = v.key[k - 1];
                            v.has |= (v.has >> (k - 1) & 1) << k;
                            continue;
                        }
                        let t = without(&r.s, k);
                        v.key[k] = win.key(&t, 0, D).0.min(win.key(&t, 1, D).0);
                        v.has |= (book.find(e, &t, me).is_some() as u8) << k;
                    }
                    m.push(v);
                }
            }
            got.lock().unwrap().push((i, m));
        }); });
        let mut got = got.into_inner().unwrap();
        got.sort_by_key(|g| g.0);
        let mut o = Vec::new();
        got.iter().flat_map(|g| &g.1).for_each(|m| m.put(&mut o));
        let n = o.len() / SIZE;
        let part = to.with_extension("part");
        std::fs::write(&part, &o).unwrap();
        std::fs::rename(&part, &to).unwrap();
        println!("{} {}: {} games, {n} turns in sight, the store has {}", e.map.name, d.file_name().unwrap().to_string_lossy(), all.len(), got.iter().flat_map(|g| &g.1).filter(|m| m.has & 1 != 0).count());
    }
}

/// Every generation counted, the oldest first.
fn met(out: &Path) -> Vec<(String, Vec<Met>)> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(out).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "met")).collect();
    l.sort();
    l.iter().map(|f| (f.file_stem().unwrap().to_string_lossy().to_string(), std::fs::read(f).unwrap().chunks_exact(SIZE).map(Met::get).collect())).collect()
}

fn pc(a: usize, b: usize) -> String { format!("{:.2}%", 100.0 * a as f64 / b.max(1) as f64) }

fn table(map: &str, out: &Path, newest: &str) {
    let all = met(out);
    let at = all.iter().position(|g| g.0 == newest).expect("that generation is not counted");
    let new = &all[at].1;
    println!("{map} {newest}: {} turns in sight; earlier generations counted: {} ({} turns)", new.len(), at, all[..at].iter().map(|g| g.1.len()).sum::<usize>());
    for k in 0..N {
        let mut own: HashMap<u128, u32> = HashMap::new();
        new.iter().for_each(|m| *own.entry(m.key[k]).or_default() += 1);
        // (a position two sides see, or that stands still for a few ticks, is met once a game)
        let mut in_games: HashMap<u128, (u64, u32)> = HashMap::new();
        new.iter().for_each(|m| { let v = in_games.entry(m.key[k]).or_insert((u64::MAX, 0)); if v.0 != m.game { *v = (m.game, v.1 + 1); } });
        let has = new.iter().filter(|m| m.has >> k & 1 != 0).count();
        let gone: HashSet<u128> = new.iter().filter(|m| m.has >> k & 1 == 0).map(|m| m.key[k]).collect();
        let again = gone.iter().filter(|q| in_games[*q].1 > 1).count();
        let mut before: HashMap<u128, (u64, u32)> = HashMap::new();
        all[..at].iter().flat_map(|g| &g.1).for_each(|m| { let v = before.entry(m.key[k]).or_insert((u64::MAX, 0)); if v.0 != m.game { *v = (m.game, v.1 + 1); } });
        let mut order: Vec<(u32, u128)> = before.iter().map(|(k, n)| (n.1, *k)).collect();
        order.sort_by(|a, b| b.cmp(a));
        let mut mine: Vec<u32> = own.values().copied().collect();
        mine.sort_by(|a, b| b.cmp(a));
        let cover = |n: usize| pc(order.iter().take(n).filter_map(|q| own.get(&q.1)).map(|n| *n as usize).sum(), new.len());
        println!("  {}: {} different; the store has {} ({}); missed {} different, {} of them in more than one game; the most frequent of the generations before: 1,000 cover {}, 10,000 {}, 100,000 {}, all {} of them {}; within this generation itself: 1,000 cover {}, 10,000 {}",
            KINDS[k], own.len(), has, pc(has, new.len()), gone.len(), again, cover(1000), cover(10_000), cover(100_000), order.len(), cover(usize::MAX),
            pc(mine.iter().take(1000).map(|n| *n as usize).sum(), new.len()), pc(mine.iter().take(10_000).map(|n| *n as usize).sum(), new.len()));
    }
}

fn list(e: &Engine, store: &str, out: &Path, lessons: &Path, file: &str, sent: &str, most: usize) {
    const K: usize = 1;
    let book = Book::open(store, least(), MOST).unwrap();
    let gives = std::env::var("GIVES").ok().map(|f| marshal::laidon::GivesBook::open(f).unwrap());
    let done: HashSet<u128> = std::fs::read_to_string(sent).unwrap_or_default().lines().filter_map(|l| u128::from_str_radix(l.trim(), 16).ok()).collect();
    struct Sum { n: u32, games: u32, game: u64, gens: u32, last: u32, lost: u32, dealt: u32, has: bool, first: (u32, u64, i32, u8), air: u32 }
    let all = met(out);
    let mut sum: HashMap<u128, Sum> = HashMap::new();
    for (g, (_, l)) in all.iter().enumerate() {
        for m in l {
            let v = sum.entry(m.key[K]).or_insert(Sum { n: 0, games: 0, game: u64::MAX, gens: 0, last: u32::MAX, lost: 0, dealt: 0, has: false, first: (g as u32, m.game, m.tick, m.me), air: 0 });
            v.n += 1;
            if v.game != m.game { (v.game, v.games) = (m.game, v.games + 1); }
            v.gens += (v.last != g as u32) as u32;
            v.last = g as u32;
            v.lost += m.lost as u32;
            v.dealt += m.dealt as u32;
            v.has |= m.has >> K & 1 != 0;
            v.air += (m.key[0] != m.key[K]) as u32;
        }
    }
    let known = sum.values().filter(|v| v.has).count();
    // (ONCE=1: those met in a single game too, after the others)
    let once = std::env::var_os("ONCE").is_some();
    let turns: u32 = sum.values().map(|v| v.n).sum();
    let mut l: Vec<(&u128, &Sum)> = sum.iter().filter(|v| v.1.has == gives.is_some() && (v.1.games > 1 || once) && !done.contains(v.0)).collect();
    l.sort_by_key(|(k, v)| (std::cmp::Reverse(if gives.is_some() { (v.lost, v.games) } else { (v.games, v.lost) }), **k));
    println!("{}: {} generations, {turns} turns in sight, {} different positions without what is in the air, {known} the store has; {} sent before; {} new ones it lacks came up{} ({} turns)",
        e.map.name, all.len(), sum.len(), done.len(), l.len(), if once { "" } else { " in more than one game" }, l.iter().map(|v| v.1.n).sum::<u32>());
    l.truncate(most);
    println!("  in the list: {} positions, {} turns, met in {} games to {}", l.len(), l.iter().map(|v| v.1.n).sum::<u32>(), l.first().map_or(0, |v| v.1.games), l.last().map_or(0, |v| v.1.games));
    // the whole positions, and what was in the air each time, from the lesson files
    let want: HashMap<u128, usize> = l.iter().enumerate().map(|(i, v)| (*v.0, i)).collect();
    let mut state: Vec<Option<(State, usize, u64)>> = vec![None; l.len()];
    let mut air: Vec<HashMap<String, u32>> = vec![HashMap::new(); l.len()];
    for (name, g) in &all {
        let mut at: HashMap<(u64, i32, u8), usize> = HashMap::new();
        for m in g { if let Some(i) = want.get(&m.key[K]) { at.insert((m.game, m.tick, m.me), *i); } }
        if at.is_empty() { continue; }
        for q in games(&lessons.join(name)) {
            for r in &q.recs {
                let Some(i) = at.get(&(q.id, r.tick, r.me)) else { continue };
                if state[*i].is_none() { state[*i] = Some((without(&r.s, K), r.me as usize, q.id)); }
                if r.s.n_projectiles + r.s.n_areas > 0 && air[*i].len() < 20 {
                    let j = marshal::situation::to_json(e, &r.s);
                    // (as seen in that game: the tick, where the two stood, and what flew)
                    let a = json!({ "tick": r.tick, "stand": [r.s.fighters[0].pos, r.s.fighters[1].pos], "projectiles": j["projectiles"], "areas": j["areas"] }).to_string();
                    *air[*i].entry(a).or_default() += 1;
                }
            }
        }
    }
    let (mut o, mut names, mut known) = (String::new(), String::new(), 0);
    for (i, (k, v)) in l.iter().enumerate() {
        let Some((s, x, id)) = &state[i] else { continue };
        names += &format!("{k:032x}\n");
        // (the store has grown since that generation was counted)
        let found = book.find(e, s, *x);
        let known_now = match (&gives, &found) {
            (Some(g), Some(f)) => g.find(e, s, *x, f.depth).is_some(),
            (Some(_), None) => true,
            (None, f) => f.is_some(),
        };
        if known_now { known += 1; continue; }
        let a: Vec<serde_json::Value> = air[i].keys().map(|a| serde_json::from_str(a).unwrap()).collect();
        o += &json!({ "map": e.map.name, "g": format!("own{id}"), "x": x, "n": v.games, "turns": v.n, "generations": v.gens, "lost": v.lost, "dealt": v.dealt, "with_shots": v.air, "key": format!("{k:032x}"),
            "state": marshal::situation::to_json(e, s), "in_the_air": a }).to_string();
        o.push('\n');
    }
    println!("  written: {}, the store has {known} of them by now", o.lines().count());
    std::fs::write(file, o).unwrap();
    use std::io::Write;
    std::fs::OpenOptions::new().create(true).append(true).open(sent).unwrap().write_all(names.as_bytes()).unwrap();
}

/// Of the turns in sight in a folder of lesson files: how many the store has whole, how many without the shots in the air, and how many
/// `laidon::ask` has a turn for, by the position it takes the answer from. (`liked`: none, so the turn differs from the game's where
/// others are as good.)
/// `narrow MAP STORE GIVES KIN DIR`: of the turns in sight of a generation, on how many the solved positions narrow the choice (`marshal::narrow`).
fn narrowed(e: &Engine, store: &str, gives: &str, kin: &str, dir: &Path) {
    use marshal::laidon::{GivesBook, Kin};
    use marshal::narrow::{ask, Says};
    let book = Book::open(store, least(), 8).expect("store");
    let (gives, kin) = (GivesBook::open(gives).ok(), marshal::family::FamilyBook::open(kin).ok());
    let (mut n, mut by, begun) = (0u32, [[0u32; 4]; 2], std::time::Instant::now());
    let mut spent = 0.0;
    for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "own")) {
        for g in Game::read_all(&std::fs::read(&f).unwrap()) {
            for r in g.recs.iter().filter(|r| r.kind == SEEN || r.kind == STORED) {
                n += 1;
                let t = begun.elapsed().as_secs_f64();
                let got = ask(e, &r.s, r.me as usize, &book, gives.as_ref(), kin.as_ref(), 0.5);
                spent += begun.elapsed().as_secs_f64() - t;
                let Some(a) = got else { continue };
                by[(a.kin != Kin::Same) as usize][if a.settles() { 1 } else if a.narrows() { 0 } else if matches!(a.says, Says::Noted(_)) { 3 } else { 2 }] += 1;
            }
        }
    }
    let pc = |v: u32| 100.0 * v as f64 / n.max(1) as f64;
    for (w, b) in ["own answers", "relatives"].iter().zip(by) {
        println!("  {w}: narrowed {:.2}%, settled {:.2}%, no move out {:.2}%, no numbers {:.2}%", pc(b[0]), pc(b[1]), pc(b[2]), pc(b[3]));
    }
    println!("  {n} turns in sight, {:.1} microseconds a turn", 1e6 * spent / n.max(1) as f64);
}

fn rate(e: &Engine, store: &str, gives: &str, kin: &str, dir: &Path) {
    use marshal::family::FamilyBook;
    use marshal::laidon::{ask, GivesBook, Kin, Of};
    let book = Book::open(store, least(), MOST).unwrap();
    let gives = GivesBook::open(gives).ok();
    let kin = FamilyBook::open(kin).ok();
    let (mut by, mut by_ticks, begun, mut spent) = ([0u32; 4], [0u32; 9], std::time::Instant::now(), 0.0f64);
    let (mut n, mut whole, mut bare, mut of, mut hp) = (0u32, 0u32, 0u32, [0u32; 3], 0.0f32);
    for g in games(dir) {
        for r in g.recs.iter().filter(|r| r.kind == SEEN || r.kind == STORED) {
            n += 1;
            let me = r.me as usize;
            let w = book.find(e, &r.s, me).is_some();
            whole += w as u32;
            bare += (!w && r.s.n_projectiles > 0 && book.find(e, &without(&r.s, 1), me).is_some()) as u32;
            let t = begun.elapsed().as_secs_f64();
            let got = ask(e, &r.s, me, &book, gives.as_ref(), kin.as_ref(), &[], 0.5);
            spent += begun.elapsed().as_secs_f64() - t;
            if let Some(l) = got {
                by[match l.kin { Kin::Same => 0, Kin::Theirs => 1, Kin::OursSettled => 2, Kin::Ours => 3 }] += 1;
                by_ticks[l.depth.min(8) as usize] += 1;
                if l.kin != Kin::Same { continue; }
                of[match l.of { Of::Whole => 0, Of::WithoutShots => 1, Of::WithoutShotsAndFrost => 2 }] += 1;
                if l.of != Of::Whole { hp += l.hp; }
            }
        }
    }
    let pc = |v: u32| 100.0 * v as f64 / n.max(1) as f64;
    println!("{} {}: {n} turns in sight; the store has {:.2}% whole, {:.2}% more without shots; a turn is played on {:.2}% whole, {:.2}% without shots, {:.2}% without shots and frost, together {:.2}%; hp the laid turns give up {:.2} a turn",
        e.map.name, dir.display(), pc(whole), pc(bare), pc(of[0]), pc(of[1]), pc(of[2]), pc(of.iter().sum()), hp / (of[1] + of[2]).max(1) as f32);
    println!("  its own answer {:.2}%, a relative's: only theirs differ {:.2}%, ours and settled {:.2}%, ours {:.2}%, all {:.2}%; by ticks {by_ticks:?}; {:.1} microseconds a turn",
        pc(by[0]), pc(by[1]), pc(by[2]), pc(by[3]), pc(by.iter().sum()), 1e6 * spent / n.max(1) as f64);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new().stack_size(1 << 28).spawn(move || {
        let e = Engine::shipped(&a[1]);
        match a[0].as_str() {
            "scan" => scan(&e, &a[2], Path::new(&a[3]), &a[4..]),
            "table" => table(&a[1], Path::new(&a[2]), &a[3]),
            "list" => list(&e, &a[2], Path::new(&a[3]), Path::new(&a[4]), &a[5], &a[6], a[7].parse().unwrap()),
            "narrow" => narrowed(&e, &a[2], &a[3], &a[4], Path::new(&a[5])),
        "rate" => rate(&e, &a[2], &a[3], &a[4], Path::new(&a[5])),
            _ => panic!("scan, table, list or rate"),
        }
    }).unwrap().join().unwrap();
}

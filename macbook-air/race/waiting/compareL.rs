//! Does a search on a chip choose as well as the same search one line after the other on the processor? The same positions for all, early and late in games, with
//! trees that go on for some ticks as in a match, and the choices held against a deep search on the processor with code of its own (`pvsearch::Search`).
//!   compare games NETS MAP FIRST GAMES LINES > GAMES.txt        whole games of that search with itself, LINES a move; each is one fighter's knowledge (`State::since`)
//!   compare look NETS MAP GAMES.txt FROM MANY WAY.. > SAID.txt  what each way says of MANY places (`places`) from number FROM on, every COMPARE_STEP=1st of them,
//!                                                               or only those whose numbers are in COMPARE_ONLY="3 17 20"
//!   compare play NETS MAP FIRST GAMES WAY WAY                   whole games of the first way against the second, each start twice with the seats swapped; both know all. A line
//!                                                               GAME for each: its number, the first way's points, hp of both, ticks, ms a move of both; the score at the end
//! WAY: `s330000` the processor, one line after the other, so many new lines a tick; `j2000000` the same with a new tree at the last tick, the judge; `g600000` the GPU as the live bots have it (2 batches out, 2,048 lines waiting);
//!      `e330000` the Neural Engine with five threads that make its batches (4 batches out, 2,048 waiting, up to 8 lines as one; models in the folder COMPARE_MODELS); `@450` in place of
//!      the lines: so many ms. Letters behind it: `o2` batches out, `w2048` lines waiting, `t8` lines as one, `b1024` boards a batch, `n512` thousand boards kept,
//!      `q1` a new tree at the last tick, as `j`;
//!      `f512` positions that a batch waits for, `i1` pairs worked out ahead for each position, `r800` thousand positions in a store.
//!      `k4` whole trees side by side (`many`), the lines shared out between them, each with batches out, lines waiting and a store as said; `a10` how far apart they pull, in
//!      hundredths (10); `v24` times in a search each tells the others what it knows near the root (0); `h1` the last of them with the Neural Engine.
//!      `p`: what the chip does is done on the processor by the chip's own code (any machine). An answer comes when no more lines can go meanwhile, as good as always
//!      so on a chip; with `l2` when it was asked for a third time.
//! A line PLACE for each: its number, game, tick, whose knowledge, whether the two see each other, how many ticks the game had. A line SAID for each way: new lines,
//! lines kept, ms, value for fighter 0, what the search did in this tick (lines whose result was there at once, lines stopped, positions asked for and worked out ahead,
//! the longest line, batches), then each fighter's turns: code, lines, mean.

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, Since};
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lead, Lost, Told, SLOTS};
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::many::{pulls, Many};
use victris_gpusearch::tops::TopsHow;
use victris_gpusearch::{cores, GAims, GPos, Tables};
/// The GPU, and how many positions a batch waits for while another is out
struct Fewest<'a>(Box<dyn Chip + Send + 'a>, usize);
impl Chip for Fewest<'_> {
    fn good(&self) -> usize { self.1 }
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.0.tree() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) { self.0.start(slot, n) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { self.0.done(slot, wait) }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
    fn look_up(&mut self, on: bool) { self.0.look_up(on) }
}

/// Ticks that a tree goes on for: the last one counts.
const TICKS: usize = 3;
/// Ticks from one place of a game to the next.
const EVERY: usize = 24;
static NEVER: AtomicBool = AtomicBool::new(false);
type Root = [Vec<(RawTurn, u32, f32)>; 2];

fn config(nodes: usize) -> PvConfig { PvConfig { lead_at: 256, corner: [2, 2], max_nodes: nodes, ..PvConfig::default() } }
/// The same position with the two fighters' numbers changed over: its value is the other's, so the two add up to 0.
fn swap(s: &mut State) {
    s.fighters.swap(0, 1);
    let n = s.n_projectiles as usize;
    for p in &mut s.projectiles[..n] { p.owner = 1 - p.owner; }
    let n = s.n_areas as usize;
    for a in &mut s.areas[..n] { a.owner = 1 - a.owner; }
    if s.since.who < 2 { s.since.who = 1 - s.since.who; }
}
fn can_act(s: &State) -> bool { (0..2).any(|x| s.fighters[x].alive && s.fighters[x].state == FState::Idle) }
fn start(e: &Engine, k: usize) -> State { State { since: Since::new(k % 2), ..e.new_match(4000 + k as i64) } }

struct Game {
    number: usize,
    states: Vec<State>,
}
/// (last tick of the place, game)
fn places(games: &[Game]) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    for (g, game) in games.iter().enumerate() {
        let mut t = TICKS - 1 + 5 * game.number % EVERY;
        while t < game.states.len() {
            if let Some(u) = (t..game.states.len().min(t + EVERY)).find(|u| can_act(&game.states[*u])) { all.push((u, g)); }
            t += EVERY;
        }
    }
    all
}

/// A letter's number in a way.
fn set(w: &str, c: char, or: u32) -> u32 { w[1..].split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number behind a letter of a way")) }

enum Side<'a> {
    Lines(Box<Lines<Fewest<'a>>>, usize),
    One(Box<Search<'a>>),
    Flow(Box<Flow<Box<dyn Chip + Send + 'a>>>, usize),
    Many(Box<Many<Box<dyn Chip + Send + 'a>>>, usize),
}
fn side<'a>(e: &'a Engine, net: &'a PvNet, w: &str, room: usize) -> Side<'a> {
    let kind = w.chars().next().expect("a way");
    if kind == 's' || kind == 'j' { return Side::One(Box::new(Search::new(e, net, config(room)))); }
    if kind == 'l' {
        let how = FlowHow { most: set(w, 'w', 2048), known: set(w, 'n', 512) * 1024, ..FlowHow::with_room(set(w, 'r', room as u32 / 1000) * 1000) };
        let chip = flow::open(vec![(net, Tables::new(e, true).expect("a map of today's"))], &how, set(w, 'b', 1024) as usize, false, &NEVER).expect("the GPU");
        let mut f = Lines::new(Fewest(chip, set(w, 'f', 0) as usize), &Rules::new(&config(0), how.most, how.max_nodes, how.max_acts));
        f.chip.look_up(how.known > 0);
        return Side::Lines(Box::new(f), set(w, 'o', 2) as usize);
    }
    let many = set(w, 'k', 1) as usize;
    let apart = pulls(many, set(w, 'a', 10) as f32 / 100.0);
    let mut trees = (0..many).map(|k| tree(e, net, w, room, kind == 'e' || many > 1 && k + 1 == many && set(w, 'h', 0) > 0, apart[k]));
    if many > 1 {
        let mut m = Many::new(trees.map(|t| t.0).collect());
        m.telling(Some(set(w, 'v', 0)).filter(|v| *v > 0).map(|times| TopsHow { times, ..TopsHow::default() }));
        return Side::Many(Box::new(m), set(w, 'o', 2) as usize);
    }
    let (f, out) = trees.next().expect("a tree");
    Side::Flow(Box::new(f), out)
}
/// A tree on a chip, and its batches out. `engine`: with the Neural Engine.
fn tree<'a>(e: &'a Engine, net: &'a PvNet, w: &str, room: usize, engine: bool, pull: f32) -> (Flow<Box<dyn Chip + Send + 'a>>, usize) {
    let room = set(w, 'r', room as u32 / 1000) as usize * 1000;
    let how = FlowHow { most: set(w, 'w', 2048), known: set(w, 'n', 512) * 1024, ..FlowHow::with_room(room as u32) };
    let size = set(w, 'b', if engine { 256 } else { 1024 }) as usize;
    let out = set(w, 'o', if engine { 4 } else { 2 }) as usize;
    let parts = || vec![(net, Tables::new(e, true).expect("a map of today's"))];
    let chip: Box<dyn Chip + Send + 'a> = if w.contains('p') {
        Box::new(flow::Slow::new(parts(), &how, size, set(w, 'l', 1 << 30) as usize))
    } else if engine {
        Box::new(cores::open(parts(), &how, std::env::var("COMPARE_MODELS").expect("COMPARE_MODELS").as_ref(), 5, 0, &NEVER).expect("the Neural Engine"))
    } else {
        flow::open(parts(), &how, size, false, &NEVER).expect("the GPU")
    };
    let mut f = Flow::new(chip, &how);
    f.ahead_of(set(w, 'i', 1));
    f.fewest = set(w, 'f', 0);
    f.under_way(how.most);
    f.together(set(w, 't', if engine { 8 } else { 1 }), 128);
    f.chip.look_up(how.known > 0);
    if pull != 1.0 { f.pulling(how.c * pull); }
    (f, out)
}

/// What a way did in one tick: lines, lines it had, and `Told` with the batches.
struct Did {
    root: Root,
    value: f32,
    lines: [u32; 2],
    told: Told,
    batches: u32,
}
fn think(side: &mut Side, e: &Engine, before: Option<&State>, s: &State, lines: u32, until: Option<Instant>) -> Did {
    match side {
        Side::One(t) => {
            if !before.is_some_and(|o| t.advance_to(o, s)) { t.clear(); }
            let had = t.visits();
            t.iterate(s, lines);
            Did { root: t.root(), value: t.value(), lines: [t.visits() - had, had], told: Told::default(), batches: 0 }
        }
        Side::Lines(f, out) => {
            let cfg = config(0);
            if before.is_some_and(|o| f.advance_to(e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap_or_else(|why| panic!("{why:?}")) }
            let (had, was) = (f.visits(), f.told());
            f.run(lines, until, *out, Some(&Lead { e, cfg: &cfg, root: s, net: None })).unwrap_or_else(|_| panic!("the chip gave no answer"));
            let now = f.told();
            let told = Told { lines: now.lines - was.lines, at_once: now.at_once - was.at_once, walks: now.walks - was.walks, stopped: now.stopped - was.stopped, asked: now.asked - was.asked, deep: now.deep, ..Told::default() };
            Did { root: f.root(), value: f.value(), lines: [f.visits() - had, had], told, batches: 0 }
        }
        Side::Flow(f, out) => {
            let cfg = config(0);
            if before.is_some_and(|o| f.advance_to(e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap_or_else(|why| panic!("{why:?}")) }
            let (had, was, batches) = (f.visits(), f.told().0, f.batches);
            f.run(lines, until, *out, Some(&Lead { e, cfg: &cfg, root: s, net: None })).unwrap_or_else(|_| panic!("the chip gave no answer"));
            let now = f.told().0;
            let more = |now: u32, was: u32| now.wrapping_sub(was);
            let told = Told { lines: more(now.lines, was.lines), at_once: more(now.at_once, was.at_once), walks: more(now.walks, was.walks), stopped: more(now.stopped, was.stopped), asked: more(now.asked, was.asked), ahead: more(now.ahead, was.ahead), ..now };
            Did { root: f.root(), value: f.value(), lines: [f.visits() - had, had], told, batches: more(f.batches as u32, batches as u32) }
        }
        Side::Many(m, out) => {
            let cfg = config(0);
            if before.is_some_and(|o| m.advance_to(e, o, s, &cfg)) { m.aim(s, &cfg) } else { m.plant_by(0, s, &cfg, None).unwrap_or_else(|why| panic!("{why:?}")) }
            let (had, batches) = (m.visits(), m.batches);
            m.run(lines, until, *out, &Lead { e, cfg: &cfg, root: s, net: None }).unwrap_or_else(|_| panic!("the chip gave no answer"));
            let deep = m.trees.iter().map(|f| f.told().0.deep).max().unwrap_or(0);
            Did { root: m.root(), value: m.value(), lines: [m.visits() - had, had], told: Told { deep, ..Told::default() }, batches: (m.batches - batches) as u32 }
        }
    }
}

/// The turn that a way sends as fighter `me`: by chance in the first ticks, so that no two games are alike, then the one most lines went through.
fn sent(root: &Root, me: usize, tick: i32, rng: &mut Rng) -> RawTurn {
    pick(&root[me].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), if tick < 12 { 1.0 } else { 0.0 }, rng)
}
/// Whole games of the first way against the second. Returns the first one's points, a game each.
pub fn play(e: &Engine, net: &PvNet, first: usize, games: usize, ways: &[String]) -> Vec<f64> {
    let lines = ways.iter().map(|w| w[1..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().expect("lines")).collect::<Vec<_>>();
    let mut sides: Vec<Side> = ways.iter().zip(&lines).map(|(w, l)| side(e, net, w, (3 * *l as usize).clamp(60_000, 1_200_000))).collect();
    let mut points = Vec::new();
    for k in first..first + games {
        let mut s = start(e, k / 2);
        let mut rng = [0, 1].map(|x| Rng::new((k / 2 * 2 + x) as u64 + 77));
        let (mut before, mut ms, mut moves) = (None, [0.0; 2], 0);
        while s.result.is_none() {
            let mut pair = [RawTurn::IDLE; 2];
            if can_act(&s) {
                moves += 1;
                for (w, side) in sides.iter_mut().enumerate() {
                    let (me, begun) = ((w + k) % 2, Instant::now());
                    let did = think(side, e, before.as_ref(), &s, lines[w], None);
                    ms[w] += begun.elapsed().as_secs_f64() * 1e3;
                    pair[me] = sent(&did.root, me, s.tick, &mut rng[me]);
                }
            }
            before = can_act(&s).then_some(s);
            e.step(&mut s, &pair);
        }
        let me = k % 2;
        points.push(match s.result.unwrap().winner { Some(w) if w as usize == me + 1 => 1.0, Some(_) => 0.0, None => 0.5 });
        let each = ms.map(|t| t / moves.max(1) as f64);
        println!("GAME {k} {} hp {} {} ticks {} ms {:.0} {:.0}", points[points.len() - 1], s.fighters[me].hp, s.fighters[1 - me].hp, s.tick, each[0], each[1]);
    }
    let (many, sum) = (points.len() as f64, points.iter().sum::<f64>());
    let off = (points.iter().map(|p| (p - sum / many).powi(2)).sum::<f64>() / many).sqrt() * 1.96 / many.sqrt();
    println!("SCORE {} against {}: {:.1}% +-{:.1} of {many} games", ways[0], ways[1], 100.0 * sum / many, 100.0 * off);
    points
}

fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let e = Engine::shipped(&a[2]);
    let net = PvNet::load(&std::path::Path::new(&a[1]).join(format!("{}.json", a[2]))).expect("the map's network").widened();
    if a[0] == "games" {
        for k in n(3)..n(3) + n(4) {
            let (mut s, mut rng) = (start(&e, k), Rng::new(77 + k as u64));
            let mut t = Search::new(&e, &net, config(400_000));
            print!("GAME {k} ");
            while s.result.is_none() {
                let mut pair = [RawTurn::IDLE; 2];
                if can_act(&s) {
                    t.iterate(&s, n(5) as u32);
                    pair = t.root().map(|l| pick(&l.iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng));
                }
                print!(" {},{}", pair[0].pack().expect("a turn of the list"), pair[1].pack().expect("a turn of the list"));
                let old = s;
                e.step(&mut s, &pair);
                if !t.advance_to(&old, &s) { t.clear(); }
            }
            println!();
        }
        return;
    }
    if a[0] == "play" {
        play(&e, &net, n(3), n(4), &a[5..7]);
        return;
    }
    let games: Vec<Game> = std::fs::read_to_string(&a[3]).expect("the games").lines().filter_map(|l| {
        let mut l = l.strip_prefix("GAME ")?.split_whitespace();
        let number = l.next()?.parse().ok()?;
        let (mut s, mut states) = (start(&e, number), Vec::new());
        for t in l {
            states.push(s);
            let (x, y) = t.split_once(',')?;
            e.step(&mut s, &[RawTurn::unpack(x.parse().ok()?), RawTurn::unpack(y.parse().ok()?)]);
        }
        if std::env::var_os("COMPARE_SWAP").is_some() { for s in &mut states { swap(s); } }
        Some(Game { number, states })
    }).collect();
    let all = places(&games);
    println!("PLACES {} in {} games", all.len(), games.len());
    let ways = &a[6..];
    let step = std::env::var("COMPARE_STEP").map_or(1, |v| v.parse().expect("COMPARE_STEP: a number"));
    // (a way's store stays: to make it anew takes longer than the search)
    let mut sides: Vec<Side> = ways.iter().map(|w| {
        let lines: usize = w[1..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap_or(600_000);
        // (the chips' stores as large as the live bots')
        side(&e, &net, w, if w.starts_with(['s', 'j']) { (lines * (TICKS + 1)).max(800_000) } else { 800_000 })
    }).collect();
    let only: Option<Vec<usize>> = std::env::var("COMPARE_ONLY").ok().map(|v| v.split_whitespace().map(|k| k.parse().expect("COMPARE_ONLY: numbers")).collect());
    for (i, &(last, g)) in all.iter().enumerate().filter(|p| only.as_ref().is_none_or(|o| o.contains(&p.0))).skip(n(4)).step_by(step).take(n(5)) {
        let states = &games[g].states;
        let s = &states[last];
        let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
        println!("PLACE {i} {} {} {} {} {}", games[g].number, s.tick, s.since.who, if sees { "seen" } else { "hidden" }, states.len());
        for (w, side) in ways.iter().zip(&mut sides) {
            let mut before = None;
            for t in if w.starts_with('j') || set(w, 'q', 0) > 0 { last } else { last + 1 - TICKS }..=last {
                let s = &states[t];
                let begun = Instant::now();
                if !can_act(s) {
                    // (nothing to decide: the tree only goes on)
                    match side {
                        Side::One(q) => if !before.is_some_and(|o| q.advance_to(o, s)) { q.clear(); },
                        Side::Many(q, _) => { let cfg = config(0); if !before.is_some_and(|o| q.advance_to(&e, o, s, &cfg)) { q.plant_by(0, s, &cfg, None).unwrap_or_else(|why| panic!("{why:?}")) } }
                        Side::Lines(q, _) => { let cfg = config(0); if !before.is_some_and(|o| q.advance_to(&e, o, s, &cfg)) { q.plant(0, s, &cfg).unwrap_or_else(|why| panic!("{why:?}")) } }
                        Side::Flow(q, _) => { let cfg = config(0); if !before.is_some_and(|o| q.advance_to(&e, o, s, &cfg)) { q.plant(0, s, &cfg).unwrap_or_else(|why| panic!("{why:?}")) } }
                    }
                    before = Some(s);
                    continue;
                }
                let (lines, until) = match w[1..].strip_prefix('@') {
                    Some(ms) => (u32::MAX, Some(begun + Duration::from_millis(ms.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("ms")))),
                    None => (w[1..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("lines"), None),
                };
                let d = think(side, &e, before, s, lines, until);
                let ms = begun.elapsed().as_secs_f64() * 1e3;
                before = Some(s);
                if t < last { continue; }
                print!("SAID {i} {w} {} {} {ms:.0} {:.4} {} {} {} {} {} {}", d.lines[0], d.lines[1], d.value, d.told.at_once, d.told.stopped, d.told.asked, d.told.ahead, d.told.deep, d.batches);
                for x in 0..2 {
                    let mut l = d.root[x].clone();
                    l.sort_by_key(|t| std::cmp::Reverse(t.1));
                    print!(" |");
                    for t in l.iter().filter(|t| t.1 > 0) { print!(" {}:{}:{:.4}", t.0.pack().expect("a turn of the list"), t.1, t.2); }
                }
                println!();
            }
        }
    }
}

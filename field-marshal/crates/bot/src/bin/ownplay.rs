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
//! ROOT/nets/nNNNN.json: the networks; every game takes the newest. ROOT/lines.txt: lines a move. ROOT/steady.txt: so many of 100
//! games have stretches in which a side plays no drawn turns (after the first 12 ticks).
//! Lessons go to ROOT/lessons/nNNNN/wWORKER-ID.own, with a line about each game beside them (.txt).
//! --scramble is the leak check: everything a fighter is not told is made up anew before each of
//! its decisions; the lessons must come out byte for byte the same. With --control on both runs the
//! search is told the hidden position, and they must not.

use marshal::policy::{decide, pv_forget, pv_sent, Decision, Playbook, RootSeen, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::family::FamilyBook;
use marshal::laidon::{GivesBook, Kin};
use marshal::narrow::{self, Says};
use marshal::solved::Book;
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Instant, SystemTime};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::{can_see, move_options, View};
use victris_engine::ownlog::{plain, Game, Rec, NO_TURN, SEEN, STORED, UNSEEN};
use victris_engine::pvnet::{class_of, CLASSES};
use victris_engine::state::FState;
use victris_engine::pvsearch::on_ground;
use victris_engine::{azdata, turn::RawTurn, Engine, State};
use victris_forest::forest::{Forest, How};

/// The live bot's search, with the learned search on every tick and all of its shots.
fn book(dir: &Path, lines: u32, seat: usize, carry: bool) -> Playbook {
    let v = json!({
        "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
        "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
        "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
        "tree_pv_open": true, "tree_pv_carry": carry, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
        "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
        "tree_iters": lines, "tree_pv_wide": 0.25, "tree_pv_wander": 0.25, "tree_pv_wander_seed": seat + 1,
    });
    let mut b = Playbook::from_json("own", &v);
    b.name = "own".into();
    b.track_heard_shot = !UNHEARD.load(Relaxed);
    b.tree_pv_unseen_frost = !NO_FROST.load(Relaxed);
    b.tree_pv_unseen_lanes = !NO_LANES.load(Relaxed);
    b.tree_pv_unseen_odds = ODDS.load(Relaxed);
    b.tree_pv_dodge = DODGE.load(Relaxed);
    (b.tree_pv_habit, b.tree_pv_habits) = { let h = HABIT.load(Relaxed); ((h >> 4) as f64 / 1000.0, (h & 15) as u64) };
    b.tree_pv_frost_reach = REACH.load(Relaxed);
    b.tree_pv_whole_list = WHOLE.load(Relaxed);
    b.tree_pv_wander_dash_kept = KEEP.load(Relaxed);
    b.tree_pv_unseen_group = GROUP.load(Relaxed);
    b.tree_pv_rays = RAYS.load(Relaxed);
    b.tree_pv_frosts = SIDE.load(Relaxed);
    picture(b, PICTURE.load(Relaxed))
}

/// What the hidden opponent's shots in view tell (version 24 on; `--no-picture`: not): every guess at it keeps the reload times known,
/// and a shot names the tile it was fired from. In a match `--picture`: only the new side.
/// `--no-heard` (version 25 on without it): a shot we are told of as the other steps into view, but do not see, is forgotten. `--heard`, in a
/// match: only the new side keeps it.
static UNHEARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `--no-frost` (version 28 on without it): no frost at a fighter out of sight, for either side. `--frost`, in a match: only the new side has it.
static NO_FROST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `--no-lanes` (version 33 on without it): no shots into the lanes an opponent out of sight can step into, however far off, for either side.
/// `--lanes`, in a match: only the new side has them.
static NO_LANES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The shots at an opponent out of sight are first shared out by their odds to hit (version 41 on, `PvConfig::odds`), for both sides: 0 not, 1 the opponent
/// never learning of the shot, 2 getting out of its way once it sees it. ROOT/odds.txt, or `--both-odds N`; in a match `--odds N`: the new side has it so.
static ODDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// In the whole search, for either fighter: who sees a shot that would hit it where it stands has its shares on the turns that get it out (version 42 on,
/// `PvConfig::dodge`). A file ROOT/dodge, or `--both-dodge`; in a match `--dodge`: the new side's search only.
static DODGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Stretches of 24 ticks in which a side keeps to one habit (`tree_pv_habit`, version 50 on): the share of them in thousandths and which habits. ROOT/habit.txt or `--both-habit SHARE,WHICH`
/// for both sides of the lesson games; in a match `--habit SHARE,WHICH`: the new side only.
static HABIT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn habit_of(t: &str) -> Option<(f64, u64)> {
    let (share, which) = t.trim().split_once([',', ' '])?;
    Some((share.parse().ok()?, which.trim().parse().ok()?))
}
/// A frost burst is on offer where the rules take it, seen from the tile the turn ends on (version 45 on, `PvConfig::reach`), in the whole search, for either
/// fighter. A file ROOT/reach, or `--both-reach`; in a match `--reach`: the new side's search only.
static REACH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The two kinds of turn the lists left out are on offer (version 47 on, `PvConfig::whole`). A file ROOT/whole, or `--both-whole`; in a match `--whole`: the new side only.
static WHOLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// In the drawn first 12 ticks a dash is played only where it is the search's own first choice (version 44 on, `tree_pv_wander_dash_kept`). A file
/// ROOT/keepdash, or `--keep-dash`: both sides.
static KEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `--group`: out of sight, the same move with the same attack counts together over the guesses, whatever tile each guess aims it at; in a match only for
/// the new side.
static GROUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// More aims for each of the most searched shots, along any line, and the frost throws that are on offer at the tiles around the opponent too, for
/// both sides: off, they won nothing (Dec 23). `--rays N`, `--frosts N`, in a match: the new side has so many, the other none.
static RAYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static SIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// `--check`: what the lessons say of how long ago each thing was seen is what the search was told; and in a tenth of the turns with a shot in the air, what the shots cost each move is worked out the slow way too.
static CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `--learn-solved`, or a file ROOT/learn-solved: where a solved turn was played in place of the search's own, the lesson says so too (without it: the score only).
static LEARN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PICTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn picture(mut b: Playbook, on: bool) -> Playbook {
    (b.tree_pv_fog_timers, b.track_shot_origin) = (on, on);
    b
}

/// `book` as it plays a match: no wandering but for the draws of the first 12 ticks, no widened root.
fn match_book(dir: &Path, lines: u32, seat: usize) -> Playbook {
    let mut b = book(dir, lines, seat, true);
    (b.tree_pv_wide, b.tree_pv_wander) = (0.0, 1e-6);
    b
}

/// The live bot: the same search, but hand rules before the first sight and after 10 ticks out of sight.
fn live_book(dir: &Path, lines: u32) -> Playbook {
    let mut b = book(dir, lines, 0, false);
    (b.tree_pv_wide, b.tree_pv_wander, b.tree_pv_open, b.tree_pv_unseen_lead, b.tree_pv_fog_ticks) = (0.0, 0.0, false, false, 10);
    (b.tree_pv_unseen_frost, b.tree_pv_rays, b.tree_pv_frosts, b.tree_pv_unseen_odds, b.tree_pv_dodge, b.tree_pv_frost_reach, b.tree_pv_whole_list) = (false, 0, 0, 0, false, false, false);
    b.tree_pv_habit = 0.0;
    b.name = "live".into();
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

/// A run ends after this many games and run.sh starts the next: every network a run has met stays in memory (4 MB).
const FRESH_AFTER: u64 = 4000;

/// The solved positions. (What the games miss is counted from the lesson files: `ownmiss`.)
struct Solved {
    book: Book,
    /// what each move gives up beside the best one, where it was worked out
    gives: Option<GivesBook>,
    /// the solved positions by what they have in common, for those that nobody solved
    kin: Option<FamilyBook>,
}

/// Fewest and most ticks an answer may be solved for. (A frost lands 6 ticks after the throw: a shorter
/// answer sees neither one thrown now nor one still in the air. Up to program version 6 it was 5, from 7 to 12
/// it was 7; `--ticks N` asks for another.)
const STORE: (u32, u32) = (6, 8);

impl Solved {
    fn line(&self) -> String {
        format!("{} answers; {} answers held back because one can die and hp alone was counted\n", self.book.len(), self.book.left_out.load(Relaxed))
    }
}

/// The hp fighter `x` loses at least in `ticks` ticks when it begins with `first` and the other does nothing: what falls on it from
/// the air and the zone, less what it heals, dodging as well as can be; dying costs 130 more. (`least_loss` of solved-store/no-shots, Dec 22.)
fn least_loss(e: &Engine, s: &State, x: usize, first: RawTurn, ticks: u32) -> i32 {
    let play = |s: &State, t: RawTurn| {
        let mut c = *s;
        let mut pair = [RawTurn::IDLE; 2];
        pair[x] = t;
        e.step(&mut c, &pair);
        c
    };
    let dead = |s: &State| if s.fighters[x].hp <= 0 { 130 } else { 0 };
    let one = play(s, first);
    // by where it stands and what it has ready: the hp it has at best
    let mut l: HashMap<([i32; 2], i32, i32), (i32, State)> = HashMap::new();
    l.insert((one.fighters[x].pos, 0, 0), (one.fighters[x].hp - dead(&one), one));
    for _ in 1..ticks {
        let mut to: HashMap<([i32; 2], i32, i32), (i32, State)> = HashMap::new();
        for (had, s) in l.into_values() {
            let f = &s.fighters[x];
            if s.result.is_some() || f.hp <= 0 {
                let q = to.entry((f.pos, -1, -1)).or_insert((had, s));
                if q.0 < had { *q = (had, s); }
                continue;
            }
            let paid = f.hp - had;
            let mut go = |t: RawTurn| {
                let c = play(&s, t);
                let g = &c.fighters[x];
                let left = g.hp - paid - dead(&c);
                let k = (g.pos, g.cd_move + if g.state == FState::Idle { 0 } else { 8 }, (g.cd_dash > 0) as i32);
                let q = to.entry(k).or_insert((left, c));
                if q.0 < left { *q = (left, c); }
            };
            go(RawTurn::IDLE);
            if f.state == FState::Idle && f.cd_move <= 0 { (0..8).for_each(|d| go(RawTurn::step(d))); }
            if f.state == FState::Idle && f.cd_dash <= 0 { (0..8).for_each(|d| go(RawTurn::dash(d))); }
        }
        l = to;
    }
    s.fighters[x].hp - l.values().map(|q| q.0).max().unwrap()
}

/// The same by playing every way out, for the check of `least_loss` (`--check`, 4 ticks).
fn least_loss_slow(e: &Engine, s: &State, x: usize, first: RawTurn, ticks: u32) -> i32 {
    fn best(e: &Engine, s: &State, x: usize, t: RawTurn, left: u32) -> i32 {
        let mut c = *s;
        let mut pair = [RawTurn::IDLE; 2];
        pair[x] = t;
        e.step(&mut c, &pair);
        let hp = c.fighters[x].hp;
        if hp <= 0 { return hp - 130; }
        if left == 1 || c.result.is_some() { return hp; }
        moves().map(|t| best(e, &c, x, t, left - 1)).max().unwrap()
    }
    s.fighters[x].hp - best(e, s, x, first, ticks)
}

/// Standing still, the 8 steps, the 8 dashes.
fn moves() -> impl Iterator<Item = RawTurn> {
    std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash))
}

struct Played {
    game: Game,
    line: String,
}

/// Ticks of a stretch (`calm`).
const STRETCH: u64 = 120;

thread_local! {
    static PAST: std::cell::RefCell<std::collections::VecDeque<(i32, [[i32; 2]; 2], Vec<String>)>> = Default::default();
}

/// Whether fighter `i` plays its best turns in the stretch that `tick` lies in, in a game played in stretches. By chance, for each fighter and
/// stretch anew, so that neither is the stronger one for a whole game: what a position is worth must not depend on who draws his turns.
fn calm(id: u64, i: usize, tick: i32) -> bool {
    let mix = |x: u64| {
        let x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ x >> 31
    };
    let of = mix(id.wrapping_add(0x9e37_79b9_7f4a_7c15));
    mix(of ^ ((tick as u64 + of % STRETCH) / STRETCH * 2 + i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)) & 1 == 1
}

/// `calmer`: the playbooks without drawn turns, for the stretches in which a fighter plays its best ones.
/// `on`: where each side's searches are (`--forest`), None: on this thread. With the second side's elsewhere it thinks on a thread of its own,
/// at the same time as the first; what it goes by is what it is given (`Ask`), as here.
#[allow(clippy::too_many_arguments)]
fn play(engine: &Engine, id: u64, seed: i64, books: [&Playbook; 2], calmer: Option<&[Playbook; 2]>, solved: Option<&Solved>, scramble: bool, control: bool, on: &[Option<Arc<Forest>>; 2]) -> Played {
    let ground = |x: usize| on[x].as_ref().map(|f| f.ground((id * 2 + x as u64) as usize));
    std::thread::scope(|sc| {
        let other = on[1].is_some().then(|| {
            let ((ask, asked), (tell, told)) = (mpsc::channel::<Ask>(), mpsc::channel());
            std::thread::Builder::new().stack_size(4 << 20).spawn_scoped(sc, move || {
                on_ground(ground(1));
                for a in asked {
                    let _ = tell.send(think(a));
                }
                pv_forget();
            }).unwrap();
            (ask, told)
        });
        play_out(engine, id, seed, books, calmer, solved, scramble, control, &|| on_ground(ground(0)), other)
    })
}
/// games played since the program began
static OVER: AtomicU64 = AtomicU64::new(0);
/// and turns thought about
static TURNS: AtomicU64 = AtomicU64::new(0);
/// Bytes of memory that this program has now, the GPU's with it, and whether the whole machine is short of memory (macOS says so itself).
fn memory() -> (u64, bool) {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32;
            fn sysctlbyname(name: *const std::ffi::c_char, old: *mut i32, len: *mut usize, new: *const u8, new_len: usize) -> i32;
        }
        // (`rusage_info_v0`: 16 bytes of a name, then numbers of 8 bytes; the eighth of them is the footprint)
        let mut u = [0u64; 64];
        let ok = unsafe { proc_pid_rusage(std::process::id() as i32, 0, u.as_mut_ptr()) } == 0;
        // 1: all is well, 2: a warning, 4: critical
        let (mut level, mut len) = (0i32, 4usize);
        let told = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), &mut level, &mut len, std::ptr::null(), 0) } == 0;
        // (what can not be read counts as too much: without a look there is no limit)
        (if ok { u[9] } else { u64::MAX }, !told || level > 1)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let kb = t.lines().find_map(|l| l.strip_prefix("VmRSS:")?.trim().strip_suffix(" kB")?.parse::<u64>().ok());
        (kb.map_or(u64::MAX, |k| k * 1024), false)
    }
}
/// Ends the program as soon as it has more than `most` bytes, or the machine is short of memory: looks 20 times a second.
fn watch_memory(most: u64) {
    std::thread::spawn(move || loop {
        let (has, short) = memory();
        if has > most || short {
            eprintln!("ENDED: {} MB in use, the limit is {} MB{}", has >> 20, most >> 20, if short { "; this machine is short of memory" } else { "" });
            std::process::exit(3);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    });
}
/// Seconds that processor cores worked for this program so far.
fn cpu_seconds() -> f64 {
    extern "C" { fn getrusage(who: i32, to: *mut i64) -> i32; }
    // (the times spent in the program and in the system come first: seconds and, in the next 8 bytes, microseconds)
    let mut u = [0i64; 64];
    unsafe { getrusage(0, u.as_mut_ptr()) };
    (u[0] + u[2]) as f64 + (u[1] as i32 as f64 + u[3] as i32 as f64) * 1e-6
}
/// One side's thinking, for the thread that does it: its tracker and what it sees; the book; where a search that is told the truth has it from;
/// what was played last in place of its own turn.
struct Ask<'a> { t: Box<Tracker>, view: View, book: &'a Playbook, oracle: Option<State>, sent: Option<RawTurn> }
struct Thought { t: Box<Tracker>, d: Decision, root: Option<RootSeen> }
fn think(a: Ask) -> Thought {
    if let Some(turn) = a.sent {
        pv_sent(&a.t, turn);
    }
    LAST_ROOT.with(|l| *l.borrow_mut() = None);
    PV_ORACLE.with(|o| *o.borrow_mut() = a.oracle);
    PV_TRUTH.with(|o| *o.borrow_mut() = None);
    let d = decide(&a.t, &a.view, a.book);
    TURNS.fetch_add((d.sims > 0) as u64, Relaxed);
    Thought { t: a.t, d, root: LAST_ROOT.with(|l| l.borrow_mut().take()) }
}
type Other<'a> = (mpsc::Sender<Ask<'a>>, mpsc::Receiver<Thought>);

#[allow(clippy::too_many_arguments)]
fn play_out<'a>(engine: &Engine, id: u64, seed: i64, books: [&'a Playbook; 2], calmer: Option<&'a [Playbook; 2]>, solved: Option<&Solved>, scramble: bool, control: bool, here: &dyn Fn(), other: Option<Other<'a>>) -> Played {
    here();
    let begun = Instant::now();
    PV_ORACLE.with(|o| *o.borrow_mut() = None);
    PV_TRUTH.with(|o| *o.borrow_mut() = None);
    let mut s = engine.new_match(seed);
    let mut trackers = [0, 1].map(|i| Box::new(Tracker::for_engine(engine.clone(), i, seed)));
    let mut sent: [Option<RawTurn>; 2] = [None; 2];
    // (what the other did out of sight, worked out from what is shown afterwards; the live bot does not do it yet)
    [0, 1].iter().for_each(|i| trackers[*i].unseen_deeds = books[*i].name.starts_with("own"));
    // (what a pad gives an opponent out of sight; "own-plain": a match against the way it was before)
    [0, 1].iter().for_each(|i| trackers[*i].healing = books[*i].name == "own");
    // (a shot in view names the tile it was fired from)
    [0, 1].iter().for_each(|i| trackers[*i].shot_origin = books[*i].track_shot_origin);
    // (a shot told of but not in view, fired as the other stepped into view)
    [0, 1].iter().for_each(|i| trackers[*i].heard_shot = books[*i].track_heard_shot);
    // (each is away while its side thinks)
    let mut trackers = trackers.map(Some);
    let mut prev: [Option<RawTurn>; 2] = [None; 2];
    let mut events: Vec<Event> = Vec::new();
    let mut recs = Vec::new();
    let (mut kinds, mut off, mut lost) = ([0u32; 8], [[0u32; 3]; 4], 0u32);
    // shots, of them unseen; frosts; bursts; dashes; pads (health, power); damage dealt
    let mut did = [[0u32; 8]; 2];
    // turns in sight looked up, found, and played as solved in place of the search's; answered without the shots in the air; without
    // those or without those and the frost
    let mut held = [0u32; 5];
    // turns by what the answer (its own, a relative's) said: some moves are out, one is left, all the same
    let mut by = [[0u32; 3]; 2];
    // thrown or fired at a fighter out of sight: frosts, of them that hit, of them at a dash that is not back within 6 ticks; shots, of them that hit
    let mut dark = [[0u32; 5]; 2];
    let (mut dark_area, mut dark_shot, mut burst_of) = (std::collections::HashSet::new(), std::collections::HashSet::new(), None);
    // hp and ticks each fighter gave the closing zone
    let mut zone = [[0u32; 2]; 2];
    // the longest each has stood on one tile, and since when it stands on this one
    let mut stay = [[0i32; 2]; 2];
    while s.result.is_none() {
        let mut turns = [RawTurn::IDLE; 2];
        // both sides look, then both think, then what each does is written down
        let mut asks: Vec<Ask> = Vec::with_capacity(2);
        for i in 0..2 {
            // all this fighter is told: made here, and nothing else of `s` goes any further
            let shown = if scramble { scrambled(engine, &s, i, id ^ (i as u64) << 40) } else { s };
            let view = View::from_state(engine, &shown, i);
            let told: Vec<Value> = visible_events(engine, &shown, i, &events).iter().map(|e| e.to_json(engine)).collect();
            let t = trackers[i].as_mut().unwrap();
            if t.observe(&view, &told, prev[i]) == marshal::tracker::Sync::Mismatch {
                lost += 1;
                eprintln!("game {id} tick {} fighter {i} mismatch: {}", s.tick, t.last_mismatch.clone().unwrap_or_default());
                if std::env::var("WHYLOST").is_ok() {
                    eprintln!("  told {told:?}");
                    for (k, f, ev) in PAST.with(|p| p.borrow().iter().cloned().collect::<Vec<_>>()) {
                        eprintln!("  true, turn of tick {k}: tiles {f:?} events {ev:?}");
                    }
                }
            }
            if std::env::var("WHYLOST").is_ok() {
                PAST.with(|p| {
                    let mut p = p.borrow_mut();
                    p.push_back((s.tick, [s.fighters[0].pos, s.fighters[1].pos], vec![format!("SEEN BY {i}: enemy {:?} shots {:?} told {told:?} | BELIEVES shots {:?} | TRUE shots {:?}", view.enemy, view.projectiles,
                        t.belief.as_ref().map(|b| format!("{:?}", View::from_state(engine, b, i).projectiles)), s.projectiles.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>())]));
                });
            }
            // (`control`, the leak check checked: a search that IS told the hidden position must give the leak away)
            asks.push(Ask { t: trackers[i].take().unwrap(), view, book: calmer.filter(|_| calm(id, i, s.tick)).map_or(books[i], |c| &c[i]), oracle: control.then_some(shown), sent: sent[i].take() });
        }
        let views = [0, 1].map(|i| asks[i].view.clone());
        let (second, first) = (asks.pop().unwrap(), asks.pop().unwrap());
        let thoughts = match &other {
            Some((ask, told)) => {
                ask.send(second).ok().expect("the other side's thread ended");
                [think(first), told.recv().expect("the other side's thread ended")]
            }
            None => [think(first), think(second)],
        };
        for (i, Thought { t: back, d, root }) in thoughts.into_iter().enumerate() {
            let (t, view) = (trackers[i].insert(back), &views[i]);
            LAST_ROOT.with(|l| *l.borrow_mut() = root);
            // The other in sight, and the position as this side believes it is a solved one: the solved turn is
            // played. Where the answer names turns that are as good, or says that nothing is at stake, the
            // search's own turn stands if it is one of them. (The search runs either way: the guesses need its
            // view of the other's next turn if that hides now.)
            let mut turn = d.turn;
            let mut as_solved = false;
            // the solved turns with their odds, where one of them was played in place of the search's
            let mut mix: Vec<(RawTurn, f32)> = Vec::new();
            if let (Some(b), Some(s0), "pv", Some(_)) = (solved.filter(|_| books[i].name == "own"), &t.belief, d.note, &view.enemy) {
                held[0] += 1;
                // (where what is shown leaves two cases, the other one too)
                let draw = || {
                    let mut x = (id ^ (s.tick as u64) << 44 ^ (i as u64) << 60).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
                    (0..3).for_each(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; });
                    (x >> 11) as f64 / (1u64 << 53) as f64
                };
                if CHECK.load(Relaxed) && s0.n_projectiles > 0 && draw() < 0.1 {
                    for t in moves() {
                        let (fast, slow) = (least_loss(engine, s0, i, t, 4), least_loss_slow(engine, s0, i, t, 4));
                        println!("mask {id} {} {i} {t:?} {fast} {slow}{}", s.tick, if fast == slow { "" } else { " DIFFER" });
                    }
                    let mut bare = *s0;
                    bare.n_projectiles = 0;
                    let theirs = marshal::shotmask::costs(engine, s0, i, STORE.0);
                    let ours: Vec<i32> = moves().map(|t| least_loss(engine, s0, i, t, STORE.0) - least_loss(engine, &bare, i, t, STORE.0)).collect();
                    println!("seven {id} {} {i} {}{ours:?} {theirs:?}", s.tick, if ours == theirs { "" } else { "OTHER " });
                }
                let ask = |s: &State| narrow::ask(engine, s, i, &b.book, b.gives.as_ref(), b.kin.as_ref(), draw());
                if let Some(n) = ask(s0).or_else(|| ask(&t.other_case()?)) {
                    held[1] += !matches!(n.says, Says::Noted(_)) as u32;
                    let k = (n.kin != Kin::Same) as usize;
                    by[k][if n.settles() { 1 } else if n.narrows() { 0 } else { 2 }] += 1;
                    if let Some(to) = LAST_ROOT.with(|r| n.play(&d.turn, r.borrow().as_ref().map_or(&[], |r| &r.acts[i]))) {
                        let none = RawTurn::IDLE.attack;
                        held[2] += 1;
                        held[3] += (d.turn.attack != none && to.attack == none) as u32;
                        held[4] += (to == RawTurn::IDLE) as u32;
                        turn = to;
                        mix = vec![(to, 1.0)];
                        sent[i] = Some(to);
                        as_solved = true;
                    }
                }
            }
            turns[i] = turn;
            prev[i] = Some(turn);
            let Some(belief) = t.belief else { continue };
            let mut rec = Rec { tick: s.tick, me: i as u8, kind: NO_TURN, last_seen: t.enemy_last_seen, q: None, pol: [0; CLASSES], offer: [false; CLASSES], s: plain(&belief) };
            rec.kind = match d.note {
                "pv" => SEEN,
                "pv-guess" => UNSEEN,
                "cannot act" => NO_TURN,
                _ if books[i].name == "live" => NO_TURN, // (its hand rules may decide)
                other => panic!("game {id} tick {} fighter {i}: '{other}' decided, not the search", s.tick),
            };
            if books[i].name == "live" {
                // (another network's turns are no lesson in moves; how the game ends from here is one, for both sides alike)
                rec.kind = NO_TURN;
            }
            if rec.kind == NO_TURN {
                // (the guess moved on by the short search, when there was one)
                LAST_ROOT.with(|l| l.borrow().iter().for_each(|r| rec.s = plain(&r.root)));
            } else {
                LAST_ROOT.with(|l| {
                    let l = l.borrow();
                    let r = l.as_ref().expect("a search without a root");
                    rec.s = plain(&r.root);
                    rec.pol = azdata::shares_earned(&r.earned[i]);
                    rec.q = Some(r.value as f32);
                    r.acts[i].iter().for_each(|a| rec.offer[class_of(&a.0)] = true);
                });
                if as_solved {
                    // (a solved turn teaches the score only)
                    (rec.kind, rec.pol, rec.offer) = (STORED, [0; CLASSES], [false; CLASSES]);
                    if LEARN.load(Relaxed) {
                        // (`--learn-solved`: the solved turns too, by their odds)
                        let all: f32 = mix.iter().map(|m| m.1).sum();
                        let mut by = [0f32; CLASSES];
                        mix.iter().for_each(|m| by[class_of(&m.0)] += m.1 / all.max(1e-6));
                        (0..CLASSES).for_each(|c| (rec.pol[c], rec.offer[c]) = ((by[c] * 255.0).round() as u8, by[c] > 0.0));
                    }
                }
                if rec.kind == UNSEEN {
                    // (for the game's line only: how far the likeliest guess was off, by ticks since the last sight)
                    let (a, b) = (rec.s.fighters[1 - i].pos, s.fighters[1 - i].pos);
                    let far = (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) as u32;
                    let o = &mut off[match t.enemy_last_seen { None => 0, Some((k, _)) if s.tick - k <= 3 => 1, Some((k, _)) if s.tick - k <= 10 => 2, _ => 3 }];
                    *o = [o[0] + 1, o[1] + far, o[2] + (far == 0) as u32];
                }
            }
            kinds[rec.kind as usize] += 1;
            recs.push(rec);
        }
        let seen = can_see(&engine.rules, &engine.map, s.fighters[0].pos, s.fighters[1].pos);
        let at = [s.fighters[0].pos, s.fighters[1].pos];
        let (at, tick) = ([s.fighters[0].pos, s.fighters[1].pos], s.tick);
        let away = [s.fighters[0].cd_dash > 6, s.fighters[1].cd_dash > 6];
        engine.step_events(&mut s, &turns, &mut events);
        if std::env::var("WHYLOST").is_ok() {
            PAST.with(|p| {
                let mut p = p.borrow_mut();
                p.push_back((tick, at, events.iter().map(|e| format!("{e:?}")).collect()));
                while p.len() > 9 { p.pop_front(); }
            });
        }
        for i in 0..2 {
            if s.fighters[i].pos != at[i] {
                stay[i][1] = s.tick;
            }
            stay[i][0] = stay[i][0].max(s.tick - stay[i][1]);
        }
        for (n, ev) in events.iter().enumerate() {
            match ev {
                Event::ProjectileSpawn { owner, projectile, .. } if !seen => {
                    dark[*owner as usize - 1][3] += 1;
                    dark_shot.insert(*projectile);
                }
                Event::AreaSpawn { owner, area, .. } if !seen => {
                    dark[*owner as usize - 1][0] += 1;
                    dark[*owner as usize - 1][2] += away[2 - *owner as usize] as u32;
                    dark_area.insert(*area);
                }
                Event::AreaExplode { area, .. } => burst_of = Some(*area),
                Event::Hit { attack, target, .. } => {
                    let by = 2 - *target as usize;
                    if engine.rules.attacks[*attack as usize].name == "frostburst" {
                        dark[by][1] += burst_of.is_some_and(|a| dark_area.contains(&a)) as u32;
                    } else if let Some(Event::ProjectileEnd { projectile, .. }) = events.get(n + 1) {
                        dark[by][4] += dark_shot.contains(projectile) as u32;
                    }
                }
                _ => {}
            }
        }
        for ev in &events {
            match ev {
                Event::ProjectileSpawn { owner, .. } => {
                    did[*owner as usize - 1][0] += 1;
                    did[*owner as usize - 1][1] += !seen as u32;
                }
                Event::AreaSpawn { owner, .. } => did[*owner as usize - 1][2] += 1,
                Event::Repulse { owner, .. } => did[*owner as usize - 1][3] += 1,
                Event::Dash { fighter, .. } => did[*fighter as usize - 1][4] += 1,
                Event::ZoneDamage { fighter, damage } => {
                    zone[*fighter as usize - 1][0] += *damage as u32;
                    zone[*fighter as usize - 1][1] += 1;
                }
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
        "{id} result {z} ticks {} seen {} unseen {} no-turn {} looked-up {} found {} as-solved {} off {} shot-lost {} idled {} narrowed {} settled {} level {} kin-narrowed {} kin-settled {} kin-level {} mismatch {lost} shots {} unseen-shots {} frost {} burst {} dash {} health {} power {} zone {},{}/{},{} stay {}/{} pads {},{}/{},{} dealt {} {} dark {}/{} secs {:.1} end {}",
        s.tick, kinds[1] + kinds[3], kinds[2], kinds[0], held[0], held[1], held[2], off.map(|o| format!("{},{},{}", o[0], o[1], o[2])).join("/"), held[3], held[4], by[0][0], by[0][1], by[0][2], by[1][0], by[1][1], by[1][2], sum(0), sum(1), sum(2), sum(3), sum(4), sum(5), sum(6), zone[0][0], zone[0][1], zone[1][0], zone[1][1], stay[0][0], stay[1][0], did[0][5], did[0][6], did[1][5], did[1][6], did[0][7], did[1][7], dark[0].map(|n| n.to_string()).join(","), dark[1].map(|n| n.to_string()).join(","),
        begun.elapsed().as_secs_f64(), s.result.unwrap().reason.name()
    );
    let game = Game { map: engine.map.name.clone(), id, seed, z, recs };
    OVER.fetch_add(1, Relaxed);
    if CHECK.load(Relaxed) {
        // what the search was told of how long ago each thing was seen, and what the trainer works out from the lessons
        let mut again = game.clone();
        again.with_since(engine);
        let told = |r: &Rec| (r.s.since.who, r.s.since.other, r.s.since.pads);
        let differ: Vec<_> = game.recs.iter().zip(&again.recs).filter(|(a, b)| told(a) != told(b)).map(|(a, b)| (a.tick, a.me, a.kind, told(a), told(b))).collect();
        println!("since {id}: {} lessons, {} differ {:?}", game.recs.len(), differ.len(), &differ[..differ.len().min(3)]);
    }
    Played { game, line }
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
    // `--forest STORE_GB,SLICE`: the searches of all games lie together, on a Mac on its GPU (crate `forest`), each with SLICE lines at a time.
    // THREADS is the number of games at once then: some hundreds.
    let forest: Option<How> = opt("--forest").map(|v| {
        let (gb, most) = v.split_once(',').expect("--forest STORE_GB,SLICE");
        let how = How { store: (gb.parse::<f64>().unwrap() * 1e9) as usize & !0xffff, most: most.parse().unwrap(), trees: 8 * threads.max(8), ..How::default() };
        How { streams: opt("--streams").map_or(how.streams, |v| v.parse().unwrap()), lines: opt("--wave").map_or(how.lines, |v| v.parse().unwrap()), ring: opt("--ring").map_or(how.ring, |v| 1 << v.parse::<u32>().unwrap()), waves: opt("--waves").map_or(how.waves, |v| v.parse().unwrap()), out: opt("--out-at-once").map_or(how.out, |v| v.parse().unwrap()), share: opt("--share").map_or(how.share, |v| v.parse().unwrap()), time: opt("--time").map_or(0, |v| v.parse().unwrap()), ..how }
    });
    // the clock is not what ends a think here: the lines are
    engine.rules.limits.tick_ms *= 1000;
    engine.rules.limits.match_budget_ms *= 1000;
    let scramble = a.iter().any(|x| x == "--scramble");
    LEARN.store(a.iter().any(|x| x == "--learn-solved") || root.join("learn-solved").exists(), Relaxed);
    CHECK.store(a.iter().any(|x| x == "--check"), Relaxed);
    UNHEARD.store(a.iter().any(|x| x == "--no-heard"), Relaxed);
    // the network's second layer in whole numbers of 16 bits (version 30 on; `--no-short`: as before): the same scores to about 0.0001, in half the time
    victris_engine::pvnet::SHORT.store(!a.iter().any(|x| x == "--no-short"), Relaxed);
    NO_FROST.store(a.iter().any(|x| x == "--no-frost"), Relaxed);
    NO_LANES.store(a.iter().any(|x| x == "--no-lanes"), Relaxed);
    GROUP.store(a.iter().any(|x| x == "--group"), Relaxed);
    PICTURE.store(!a.iter().any(|x| x == "--no-picture"), Relaxed);
    let carry = !a.iter().any(|x| x == "--no-carry");
    let control = a.iter().any(|x| x == "--control");
    let alike = a.iter().any(|x| x == "--alike");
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
    // `--memory GB`: the most this program may have, the GPU's store with it. A forest does not start without it.
    if forest.is_some() {
        let gb: f64 = opt("--memory").expect("--forest needs --memory GB, the most this program may have").parse().unwrap();
        watch_memory((gb * 1e9) as u64);
    }
    // the forest for a folder's network: the newest two stay
    let grounds: Arc<Mutex<Vec<(PathBuf, Arc<Forest>)>>> = Default::default();
    let ground_of = |dir: &Path| -> Option<Arc<Forest>> {
        let how = forest?;
        let mut all = grounds.lock().unwrap();
        if let Some(f) = all.iter().find(|f| f.0 == dir) {
            return Some(f.1.clone());
        }
        let net = victris_engine::pvnet::PvNet::load(&dir.join(format!("{map}.json"))).expect("a network that does not read");
        let c = victris_engine::pvsearch::PvConfig::default();
        let f = victris_forest::open(how, &engine, &net, c.c, c.fpu, c.even).expect("no forest");
        all.push((dir.to_path_buf(), f.clone()));
        Some(f)
    };
    // what the forests do, every 10 seconds
    // (`--seconds N`: the program ends after so long, for measuring)
    let seconds: f64 = opt("--seconds").map_or(f64::INFINITY, |v| v.parse().unwrap());
    let told = grounds.clone();
    let speak = move || {
        let mut last: Vec<[u64; 7]> = vec![[0; 7]; 8];
        let (mut t, mut cores, begun) = (Instant::now(), cpu_seconds(), Instant::now());
        loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            for (f, last) in told.lock().unwrap().iter().zip(&mut last) {
                eprintln!("forest, {:.0} s: {} games over, {} turns; {} MB in use; {:.1} cores busy; {}", begun.elapsed().as_secs_f64(), OVER.load(Relaxed), TURNS.load(Relaxed), memory().0 >> 20, (cpu_seconds() - cores) / t.elapsed().as_secs_f64(), f.1.say(last, t.elapsed().as_secs_f64()));
            }
            (t, cores) = (Instant::now(), cpu_seconds());
            if begun.elapsed().as_secs_f64() > seconds {
                std::process::exit(0);
            }
        }
    };
    if forest.is_some() {
        std::thread::spawn(speak);
    }
    let fixed: Option<u32> = opt("--lines").map(|v| v.parse().unwrap());
    let lines = || fixed.or_else(|| std::fs::read_to_string(root.join("lines.txt")).ok()?.trim().parse().ok()).unwrap_or(800);
    let both_odds: Option<u32> = opt("--both-odds").map(|v| v.parse().unwrap());
    let both_dodge = a.iter().any(|x| x == "--both-dodge");
    let both_reach = a.iter().any(|x| x == "--both-reach");
    let both_whole = a.iter().any(|x| x == "--both-whole");
    let keep_dash = a.iter().any(|x| x == "--keep-dash");
    let both_habit = opt("--both-habit");
    let set_odds = || { HABIT.store(both_habit.clone().or_else(|| std::fs::read_to_string(root.join("habit.txt")).ok()).and_then(|t| habit_of(&t)).map_or(0, |(s, w)| ((s * 1000.0) as u32) << 4 | w as u32 & 15), Relaxed); REACH.store(both_reach || root.join("reach").exists(), Relaxed); WHOLE.store(both_whole || root.join("whole").exists(), Relaxed); KEEP.store(keep_dash || root.join("keepdash").exists(), Relaxed); DODGE.store(both_dodge || root.join("dodge").exists(), Relaxed); ODDS.store(both_odds.or_else(|| std::fs::read_to_string(root.join("odds.txt")).ok()?.trim().parse().ok()).unwrap_or(0), Relaxed); };
    set_odds();
    // a file of this machine's own that ends the run after the games under way
    let stop = std::env::var_os("OWNPLAY_STOP").map(PathBuf::from);
    let next = AtomicU64::new(0);
    // So many of 100 games are played in stretches of 120 ticks: in each a side plays either its best turn every time, as in a match, or
    // draws a quarter of its turns as in the other games, by chance (`calm`). ROOT/steady.txt or --steady N (none without them). Where turns
    // are drawn nobody ever stands on one tile for long, so nothing teaches what that costs; in a match it happens.
    let steady: Option<u64> = opt("--steady").map(|v| v.parse().unwrap());
    let share = || steady.or_else(|| std::fs::read_to_string(root.join("steady.txt")).ok()?.trim().parse().ok()).unwrap_or(0);
    // `--rival SHARE,LINES`, or ROOT/rival.txt with the two: so many games in a hundred are against ROOT/../live's network with so many lines a move
    // (more than ours has, so that both are equally strong: else everything the stronger side does looks good). One machine reads its file once.
    let live_net = root.join(format!("../live/{}-small3-plain.json", map.trim_end_matches("-21")));
    let rival = || -> Option<(u64, u32)> {
        let t = opt("--rival").or_else(|| std::fs::read_to_string(root.join("rival.txt")).ok())?;
        let (share, lines) = t.trim().split_once([',', ' '])?;
        let at = here.join("live");
        let mine = at.join(format!("{map}.json"));
        static ONCE: Mutex<()> = Mutex::new(());
        let _one = ONCE.lock().unwrap();
        if !mine.exists() {
            std::fs::create_dir_all(&at).ok()?;
            let part = at.join("part");
            std::fs::copy(&live_net, &part).ok()?;
            std::fs::rename(&part, &mine).ok()?;
        }
        Some((share.parse().ok()?, lines.trim().parse().ok()?))
    };
    // --versus LIVE.json --net NEW.json --games PAIRS: a match against the live bot, each start twice with the seats swapped
    // (--alike: the other network plays as the new one does, to compare two generations)
    if let Some(f) = opt("--versus") {
        let dir = here.join("live");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&f, dir.join(format!("{map}.json"))).expect("--versus does not read");
        let ours = nets.newest().expect("--net").1;
        let n = lines();
        // --other-lines N: the other network (with --alike) searches this many instead
        let theirs: u32 = opt("--other-lines").map_or(n, |v| v.parse().unwrap());
        // the other side without the healing and the reload times (`--other-plain`), or without the latter only (`--picture`)
        let (plain_other, only_new) = (a.iter().any(|x| x == "--other-plain"), a.iter().any(|x| x == "--picture"));
        let only_heard = a.iter().any(|x| x == "--heard");
        let a_new = a.iter().any(|x| x == "--forest-new");
        // only the new side (and its picture of the other) throws frost at a fighter out of sight
        let frost = a.iter().any(|x| x == "--frost");
        // `--known`, with `--frost` or `--lanes`: the other side does not use them, but its search expects them of the new side
        let known = a.iter().any(|x| x == "--known");
        // only the new side (and its picture of the other) shoots into the lanes
        let lanes = a.iter().any(|x| x == "--lanes");
        // the new side's search with another pull of the shares or another worth of untried turns (0: as the other side)
        // the new side aims its shots along any line (`--rays N`: so many more aims for a shot)
        // (`--frosts N`: so many of its frost throws also at the tiles around the opponent)
        let frosts: Option<u32> = opt("--frosts").map(|v| v.parse().unwrap());
        let dodge = a.iter().any(|x| x == "--dodge");
        let habit = opt("--habit").and_then(|t| habit_of(&t));
        let reach = a.iter().any(|x| x == "--reach");
        let whole = a.iter().any(|x| x == "--whole");
        let by_odds: Option<u32> = opt("--odds").map(|v| v.parse().unwrap());
        let rays: Option<u32> = opt("--rays").map(|v| v.parse().unwrap());
        let (pull, untried): (f64, f64) = (opt("--pull").map_or(0.0, |v| v.parse().unwrap()), opt("--untried").map_or(0.0, |v| v.parse().unwrap()));
        // by pair: points of the new network (win 1, draw a half), hp dealt less hp taken
        let pairs: Mutex<BTreeMap<u64, (f64, i32, u32)>> = Mutex::new(BTreeMap::new());
        let wdl = Mutex::new([0u32; 3]);
        // hp the new network and the other gave the zone, sides that gave it 20 or more
        let burnt = Mutex::new([[0u32; 2]; 2]);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| loop {
                    let k = next.fetch_add(1, Relaxed);
                    if k >= 2 * games.unwrap_or(100) {
                        break;
                    }
                    let (seed, seat) = (first + k / 2, (k % 2) as usize);
                    let (a, b) = ({ let mut b = match_book(&ours, n, seat); b.tree_pv_pull = pull; b.tree_pv_untried = untried; if let Some(n) = by_odds { b.tree_pv_unseen_odds = n; } if reach { b.tree_pv_frost_reach = true; } if whole { b.tree_pv_whole_list = true; } if dodge { b.tree_pv_dodge = true; } if let Some((s, w)) = habit { (b.tree_pv_habit, b.tree_pv_habits) = (s, w); } if let Some(n) = rays { b.tree_pv_rays = n; } if let Some(n) = frosts { b.tree_pv_frosts = n; } b }, if alike { let mut b = match_book(&dir, theirs, 1 - seat); if rays.is_some() { b.tree_pv_rays = 0; } if frosts.is_some() { b.tree_pv_frosts = 0; } if frost { b.tree_pv_unseen_frost = false; b.tree_pv_frost_theirs = known; } if lanes { b.tree_pv_unseen_lanes = false; b.tree_pv_lanes_theirs = known; } b.tree_pv_unseen_group = false; if plain_other { b.name = "own-plain".into(); } if plain_other || only_heard { b.track_heard_shot = false; } if plain_other || only_new { picture(b, false) } else { b } } else { picture(live_book(&dir, theirs), false) });
                    // (`--forest-new`: only the new side's searches are there, the other's on the processor as ever)
                    let mut on = [ground_of(&ours), if a_new { None } else { ground_of(&dir) }];
                    if seat == 1 { on.swap(0, 1); }
                    let was = (std::time::Instant::now(), victris_engine::pvsearch::LINES.load(Relaxed));
                    let p = play(&engine, seed, seed as i64, if seat == 0 { [&a, &b] } else { [&b, &a] }, None, None, false, false, &on);
                    if std::env::var("SPEED").is_ok() {
                        let l = victris_engine::pvsearch::LINES.load(Relaxed) - was.1;
                        eprintln!("SPEED {l} lines, {:.2} us a line", was.0.elapsed().as_secs_f64() * 1e6 / l as f64);
                    }
                    let z = p.game.z as i32 * if seat == 0 { 1 } else { -1 };
                    let hp: Vec<i32> = p.line.split(" dealt ").nth(1).unwrap().split(' ').take(2).map(|v| v.parse().unwrap()).collect();
                    wdl.lock().unwrap()[(1 - z) as usize] += 1;
                    let zone: Vec<u32> = p.line.split(" zone ").nth(1).unwrap().split(' ').next().unwrap().split('/').map(|v| v.split(',').next().unwrap().parse().unwrap()).collect();
                    if let Some(f) = opt("--out") {
                        use std::io::Write;
                        let line = format!("new {seat} {}\n", p.line);
                        std::fs::OpenOptions::new().create(true).append(true).open(f).unwrap().write_all(line.as_bytes()).unwrap();
                    }
                    // --keep FILE: the games themselves, as lessons are written, in FILE.0 where the new network is fighter 0, else in FILE.1
                    if let Some(f) = opt("--keep") {
                        use std::io::Write;
                        let mut o = Vec::new();
                        p.game.write(&mut o);
                        std::fs::OpenOptions::new().create(true).append(true).open(format!("{f}.{seat}")).unwrap().write_all(&o).unwrap();
                    }
                    for (w, hp) in burnt.lock().unwrap().iter_mut().zip([zone[seat], zone[1 - seat]]) {
                        w[0] += hp;
                        w[1] += (hp >= 20) as u32;
                    }
                    let mut m = pairs.lock().unwrap();
                    let e = m.entry(seed).or_default();
                    *e = (e.0 + (z + 1) as f64 / 2.0, e.1 + if seat == 0 { hp[0] - hp[1] } else { hp[1] - hp[0] }, e.2 + 1);
                });
            }
        });
        let m = pairs.into_inner().unwrap();
        let b = burnt.into_inner().unwrap();
        let (n2, w) = (m.len() as f64, wdl.into_inner().unwrap());
        let mean = m.values().map(|v| v.0 / 2.0).sum::<f64>() / n2;
        let sd = (m.values().map(|v| (v.0 / 2.0 - mean).powi(2)).sum::<f64>() / (n2 - 1.0).max(1.0)).sqrt();
        println!("{:.1}% +-{:.1} over {} games ({} won, {} drawn, {} lost), hp {:+.1} a game, {n} lines, to the zone {:.1} a game (20 or more in {}) v {:.1} ({})", 100.0 * mean, 196.0 * sd / n2.sqrt(), 2 * m.len(), w[0], w[1], w[2], m.values().map(|v| v.1 as f64).sum::<f64>() / (2.0 * n2), b[0][0] as f64 / (2.0 * n2), b[0][1], b[1][0] as f64 / (2.0 * n2), b[1][1]);
        let _ = std::fs::remove_dir_all(&here);
        return;
    }
    // The solved positions: ROOT/../store/solved.store (or --store FILE; --no-store: none), read from a copy on this
    // machine's own disk, which a thread keeps up to date.
    let far = opt("--store").map(PathBuf::from).unwrap_or(root.join("../store/solved.store"));
    let near = here.join("solved.store");
    let far_gives = opt("--gives").map(PathBuf::from).unwrap_or(root.join("../../solved-store/solved.store.gives"));
    let near_gives = here.join("solved.store.gives");
    let far_kin = opt("--kin").map(PathBuf::from).unwrap_or(root.join("../../solved-store/solved.store.kin"));
    let near_kin = here.join("solved.store.kin");
    let mark = |p: &Path| std::fs::metadata(p).and_then(|m| Ok((m.modified()?, m.len()))).ok();
    let fetch = || -> bool {
        let part = here.join("solved.part");
        for (no, from, to) in [("--no-gives", &far_gives, &near_gives), ("--no-kin", &far_kin, &near_kin)] {
            if !a.iter().any(|x| x == no) && std::fs::create_dir_all(&here).is_ok() && std::fs::copy(from, &part).is_ok_and(|n| Some(n) == mark(from).map(|m| m.1)) {
                let _ = std::fs::rename(&part, to);
            }
        }
        std::fs::create_dir_all(&here).is_ok() && std::fs::copy(&far, &part).is_ok_and(|n| Some(n) == mark(&far).map(|m| m.1)) && std::fs::rename(&part, &near).is_ok()
    };
    let marks = || mark(&far).map(|m| (m, mark(&far_gives), mark(&far_kin)));
    let mut have = marks();
    let solved = (!a.iter().any(|x| x == "--no-store") && have.is_some() && fetch()).then(|| Solved { book: Book::open(&near, opt("--ticks").and_then(|v| v.parse().ok()).unwrap_or(STORE.0), STORE.1).expect("the store does not open"), gives: GivesBook::open(&near_gives).ok(), kin: FamilyBook::open(&near_kin).ok() });
    if let Some(b) = &solved {
        eprintln!("store: {} answers; relatives: {}; what the other moves give up: {}", b.book.len(), b.kin.as_ref().map_or(0, |k| k.len()), b.gives.as_ref().map_or("not at hand".to_string(), |g| format!("{} fighters", g.len())));
    }
    // --look FILE: positions known to be solved, a line each ("state", "x", "worth" by ticks): how many the lookup finds
    if let (Some(f), Some(b)) = (opt("--look"), &solved) {
        let (mut n, mut found, mut same) = (0, 0, 0);
        let mut deep: BTreeMap<u32, u32> = BTreeMap::new();
        for v in std::fs::read_to_string(f).expect("--look does not read").lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["map"] == json!(map)) {
            let (Some(s), Some(x)) = (marshal::situation::from_json(&engine, &v["state"]), v["x"].as_u64()) else { continue };
            n += 1;
            if let Some(f) = b.book.find(&engine, &s, x as usize) {
                found += 1;
                *deep.entry(f.depth).or_default() += 1;
                same += v["worth"][f.depth.to_string()].as_f64().is_some_and(|w| (w - f.worth as f64).abs() < 0.01) as u32;
            }
        }
        println!("{n} solved positions of {map}: {found} found, {same} with the listed worth; {} held back (one can die, hp alone counted); found by ticks: {deep:?}", b.book.left_out.load(Relaxed));
        let _ = std::fs::remove_dir_all(&here);
        return;
    }
    let done = std::sync::atomic::AtomicBool::new(false);
    // games not yet written, by network
    let waiting: Mutex<BTreeMap<u32, (Instant, Vec<Played>)>> = Mutex::new(BTreeMap::new());
    let flush = |all: bool| {
        let mut out = Vec::new();
        {
            let mut w = waiting.lock().unwrap();
            let due: Vec<u32> = w.iter().filter(|(_, v)| all || v.1.len() % 25 == 0 || v.0.elapsed().as_secs() >= 60).map(|(g, _)| *g).collect();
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
            // a full shared folder loses no game: what does not save waits for the next round, a minute later (at the end: 5 minutes)
            let mut saved = false;
            for i in 0..if all { 60 } else { 1 } {
                if i > 0 {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
                match put(&to.with_extension("txt"), text.as_bytes()).and_then(|_| put(&to, &b)) {
                    Ok(()) => {
                        saved = true;
                        break;
                    }
                    Err(e) => eprintln!("NOT saved, {} games of network {g} wait: {e}", v.len()),
                }
            }
            if !saved {
                let mut w = waiting.lock().unwrap();
                let e = w.entry(g).or_insert_with(|| (Instant::now(), Vec::new()));
                e.0 = Instant::now();
                e.1.extend(v);
            }
        }
    };
    std::thread::scope(|sc| {
        // a newer store, and the list of misses, every five minutes
        let keep = solved.as_ref().filter(|_| games.is_none()).map(|b| {
            let (engine, root, mark, fetch, done) = (&engine, &root, &mark, &fetch, &done);
            let marks = &marks;
            sc.spawn(move || {
                let mut last = Instant::now();
                loop {
                    let end = done.load(Relaxed);
                    if end || last.elapsed().as_secs() >= 300 {
                        last = Instant::now();
                        let _ = put(&root.join(format!("misses/w{worker}-{first}.txt")), b.line().as_bytes());
                        let now = marks();
                        if !end && now.is_some() && now != have && fetch() {
                            have = now;
                        }
                    }
                    if end {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
            })
        });
        let players: Vec<_> = (0..threads).map(|_| {
            sc.spawn(|| loop {
                if games.is_none() && (root.join("STOP").exists() || stop.as_ref().is_some_and(|s| s.exists())) {
                    break;
                }
                let Some((g, dir)) = nets.newest() else {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                };
                let k = next.fetch_add(1, Relaxed);
                if games.is_some_and(|n| k >= n) || (games.is_none() && k >= FRESH_AFTER) {
                    break;
                }
                let id = first + k;
                let n = lines();
                set_odds();
                let mut books = [book(&dir, n, 0, carry), book(&dir, n, 1, carry)];
                // some games against today's live network, which sees no more than it would in a match either
                let against = rival().filter(|r| id * 61 % 100 < r.0).map(|r| ((id / 100 + id) as usize % 2, r.1));
                if let Some((seat, lines)) = against {
                    books[seat] = live_book(&here.join("live"), lines);
                }
                let calmer = books.clone().map(|b| if b.name == "live" { b } else { Playbook { tree_pv_wander: 1e-6, ..b } });
                let steady = id * 37 % 100 < share(); // (spread evenly over the numbers)
                let mut p = play(&engine, id, id as i64, [&books[0], &books[1]], steady.then_some(&calmer), solved.as_ref(), scramble, control, &[0, 1].map(|x| if against.is_some_and(|r| r.0 == x) { None } else { ground_of(&dir) }));
                let h = HABIT.load(Relaxed);
                p.line = format!("{} net {g} lines {n} steady {} set odds{}{}{}{} habit{}.{}", p.line, if steady { "both" } else { "-" }, ODDS.load(Relaxed), if REACH.load(Relaxed) { "+reach" } else { "" }, if WHOLE.load(Relaxed) { "+whole" } else { "" }, if DODGE.load(Relaxed) { "+dodge" } else { "" }, h >> 4, h & 15);
                if let Some((seat, lines)) = against {
                    p.line += &format!(" rival live {seat} {lines}");
                }
                // the game's last trees go, then the readings of all networks but the newest (0.5 GB a network over four threads)
                pv_forget();
                victris_engine::pvsearch::forget_reads();
                if games.is_some() {
                    println!("{}", p.line);
                }
                waiting.lock().unwrap().entry(g).or_insert_with(|| (Instant::now(), Vec::new())).1.push(p);
                if opt("--out").is_none() {
                    flush(false);
                }
            })
        }).collect();
        let died = players.into_iter().filter_map(|p| p.join().err()).count();
        done.store(true, Relaxed);
        assert!(died == 0, "{died} threads died in a game");
        drop(keep);
    });
    flush(true);
    if let Some(b) = solved.as_ref().filter(|_| games.is_some()) {
        eprint!("store: {}", b.line());
    }
    let _ = std::fs::remove_dir_all(&here);
}

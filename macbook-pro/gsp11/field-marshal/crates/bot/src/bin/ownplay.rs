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
use std::sync::{mpsc, Arc, Mutex, OnceLock, Weak};
use std::time::{Instant, SystemTime};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::{can_see, move_options, View};
use victris_engine::ownlog::{plain, Game, Rec, BEFORE, NO_TURN, SEEN, STORED, UNSEEN};
use victris_engine::pvnet::{class_of, CLASSES};
use victris_engine::state::FState;
use victris_engine::pvsearch::on_ground;
use victris_engine::{azdata, turn::RawTurn, Engine, State};
use victris_forest::forest::{Forest, How, Mind};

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
    b.tree_pv_dodge_into = INTO.load(Relaxed);
    b.tree_pv_sum_aims = SUMS.load(Relaxed);
    (b.tree_pv_shake, b.tree_pv_shake_from, b.tree_pv_settle) = *SHAKE.lock().unwrap();
    b.tree_pv_by_table = BY_TABLE.load(Relaxed);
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
/// With it: nor does one step into the line of a shot one sees (`PvConfig::dodge_into`). A file ROOT/dodge_into, or `--both-dodge-into`; in a match `--dodge-into`: the new side only.
static INTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A lesson's value is that of the turn's table solved, not the mean of its lines (`Playbook::tree_pv_by_table`, version 69 on). ROOT/by_table (a file) or `--both-by-table`. It changes no turn.
static BY_TABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// In a share of the lines through a position each side takes one of its usual turns by chance (`PvConfig::shake`, version 69 on). "c0.5@100": in half of them, at positions with 100 lines or more, from each
/// side's counts; "t0.5@256": from the position's solved table. ROOT/shake.txt or `--both-shake RULE`; in a match `--shake RULE`: the new side only.
type Shake = (f64, u32, bool);
static SHAKE: std::sync::Mutex<Shake> = std::sync::Mutex::new((0.0, 2, false));
fn shake_of(s: &str) -> Shake {
    let s = s.trim();
    let (share, from) = s[1..].split_once('@').expect("a rule such as c0.5@100");
    assert!(s.starts_with(['c', 't']), "a rule such as c0.5@100");
    (share.parse().unwrap(), from.parse().unwrap(), s.starts_with('t'))
}
/// What a shot at a hidden opponent starts with (`PvConfig::sum_aims`). A file ROOT/sum_aims.txt with the number, or `--both-sum-aims N`; in a match `--sum-aims N`: the new side only.
static SUMS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Both sides of the lesson games send the mixed final move, as the bot does on the ladder (`tree_pv_mix`, version 65 on): with the other in sight the turn is drawn where one that is always
/// sent could be read. At most so many lines more for the pairs of turns (about 2,000 a turn in sight are spent), in the move's own tree once its shares and its value are read off; 0: not. A second number: how far to count on being read (`tree_pv_mix_read`, 1 without it). ROOT/mix.txt with the numbers, or `--both-mix N`.
/// The lessons hold the search's own shares as before; the odds the turn was drawn by stand in the game's line (`drawn-at`), and `owntrain --mix-odds 1` teaches those.
static MIX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static MIX_READ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);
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

/// ROOT/attack.txt, in a folder where an attacker is taught: words `frozen=FILE` (the network it is taught to beat, which plays as in a match and teaches
/// nothing; several with commas: one a game), `lines=N` or `N-M` (its lines a move), `follow=F sharp=S` (`Search::attack`: the attacker's search has it do
/// what its network says in a share F of the lines, its shares raised to the power S; follow below 0: the attacker's own network for both), `wander=W`
/// `wide=E` (the attacker's drawn turns and the even part of its root). Paths go from ROOT.
struct Attack {
    /// folders on this machine's disk with each network as MAP.json
    frozen: Vec<PathBuf>,
    lines: (u32, u32),
    follow: f64,
    sharp: f64,
    /// `read=N`: with the other in sight, first N lines by the frozen network alone for what it plays now (`Search::expect`), sharpened by `readsharp`
    read: (u32, f64),
    wander: f64,
    wide: f64,
    /// `starts=FILE kinds=power,close share=N`: so many games in a hundred begin on such a board, the attacker on the side it was picked for
    starts: Option<(PathBuf, Vec<String>, u64)>,
}

fn attack(root: &Path, here: &Path, map: &str) -> Option<Attack> {
    attack_of(&std::fs::read_to_string(root.join("attack.txt")).ok()?, root, here, map)
}

/// A line of ROOT/rivals.txt: an attacker that plays so many of 100 lesson games as the other side of ours (none without the file). Words: `share=N` `name=NAME`
/// `net=FILE` (the attacker's own network; `newest`: the one our side plays with, as for `frozen`) and those of `Attack`: `frozen=FILE` (the network it knows its opponent by), `lines=`, `follow=`, `sharp=`, and, for games
/// that begin on boards of real games, `starts=FILE kinds=K board=N` (so many of 100 of its games) and `turned=N` (in so many of 100 of these our side has the
/// seat the board was picked for). Its turns are no lesson in moves; how the game ends is one in value for both sides, as with ROOT/rival.txt.
struct Rival {
    share: u64,
    name: String,
    net: PathBuf,
    how: Attack,
    turned: u64,
    /// `mix=N`: in its games our side draws its turn where it could be read (`tree_pv_mix`), worked out by a search of its own with N lines more for the pairs of
    /// turns, thrown away afterwards: the lesson's shares and the kept tree stay as they are
    mix: u32,
}

fn rivals(root: &Path, here: &Path, map: &str) -> Vec<Rival> {
    let Ok(t) = std::fs::read_to_string(root.join("rivals.txt")) else { return Vec::new() };
    t.lines().filter(|l| l.contains("net=") && !l.starts_with('#')).map(|l| {
        let word = |k: &str| l.split_whitespace().find_map(|w| w.strip_prefix(k)?.strip_prefix('=')).map(str::to_string);
        // (`share` is this line's, the boards' is `board`)
        let as_attack = l.split_whitespace().filter(|w| !w.starts_with("share=")).map(|w| w.replace("board=", "share=")).collect::<Vec<_>>().join(" ");
        // the attacker's own network goes to this machine's disk the way a frozen one does
        let net = attack_of(&format!("frozen={}", word("net").unwrap()), root, here, map).unwrap().frozen.remove(0);
        Rival { share: word("share").expect("rivals.txt: share=").parse().unwrap(), name: word("name").expect("rivals.txt: name="), net, how: attack_of(&as_attack, root, here, map).expect("rivals.txt: frozen="), turned: word("turned").map_or(0, |v| v.parse().unwrap()), mix: word("mix").map_or(0, |v| v.parse().unwrap()) }
    }).collect()
}

fn attack_of(t: &str, root: &Path, here: &Path, map: &str) -> Option<Attack> {
    static ONCE: Mutex<()> = Mutex::new(());
    let _one = ONCE.lock().unwrap();
    let word = |k: &str| t.split_whitespace().find_map(|w| w.strip_prefix(k)?.strip_prefix('=')).map(str::to_string);
    let num = |k: &str, d: f64| word(k).map_or(d, |v| v.parse().expect("attack.txt: a number"));
    let frozen = word("frozen")?.split(',').map(|f| {
        // (whichever our side plays with, where the game is made)
        if f == "newest" {
            return PathBuf::new();
        }
        let dir = here.join(format!("frozen-{}", f.replace(['/', '.'], "_")));
        let to = dir.join(format!("{map}.json"));
        if !to.exists() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(root.join(f), dir.join("part")).unwrap_or_else(|e| panic!("attack.txt: {f}: {e}"));
            std::fs::rename(dir.join("part"), &to).unwrap();
        }
        dir
    }).collect();
    let l = word("lines").unwrap_or("800".into());
    let (a, b) = l.split_once('-').unwrap_or((&l, &l));
    Some(Attack { frozen, lines: (a.parse().unwrap(), b.parse().unwrap()), follow: num("follow", 1.0), sharp: num("sharp", 1.0), read: (num("read", 0.0) as u32, num("readsharp", 2.0)), wander: num("wander", 0.25), wide: num("wide", 0.25),
        starts: word("starts").map(|f| (root.join(f), word("kinds").unwrap_or("power".into()).split(',').map(str::to_string).collect(), num("share", 50.0) as u64)) })
}

/// A board of a real game (`startpack`): its turns up to `tick`, which both trackers live through as they were; from there on the two play. `seat`: the side
/// the board was picked for.
struct Start {
    kind: String,
    tick: i32,
    seat: usize,
    seed: i64,
    turns: Vec<[RawTurn; 2]>,
}

fn starts(file: &Path) -> &'static [Start] {
    static READ: Mutex<BTreeMap<PathBuf, &'static [Start]>> = Mutex::new(BTreeMap::new());
    READ.lock().unwrap().entry(file.to_path_buf()).or_insert_with(|| {
        let t = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
        let turn = |h: &str| RawTurn::unpack(u32::from_str_radix(h, 16).expect("a turn"));
        Vec::leak(t.lines().map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            let turns = w[5..].iter().filter(|x| !x.is_empty()).map(|x| { let (a, b) = x.split_once(',').unwrap(); [turn(a), turn(b)] }).collect();
            Start { kind: w[0].into(), tick: w[1].parse().unwrap(), seat: w[2].parse().unwrap(), seed: w[3].parse().unwrap(), turns }
        }).collect())
    })
}

/// Games of the network against itself that begin on boards of our OWN games: ROOT/starts.txt, "share=N file=F kinds=K,K": so many in 100 of the games without
/// an attacker. Both sides live through the game up to there, each from its own view, and only what comes after is a lesson.
fn begins(root: &Path) -> Option<(PathBuf, Vec<String>, u64)> {
    let t = std::fs::read_to_string(root.join("starts.txt")).ok()?;
    let word = |k: &str| t.split_whitespace().find_map(|w| w.strip_prefix(k)?.strip_prefix('=')).map(str::to_string);
    Some((root.join(word("file")?), word("kinds")?.split(',').map(str::to_string).collect(), word("share")?.parse().ok()?))
}

/// The book of a side whose search goes by the network of `dir` for the other's turns and its view (`Search::attack`).
fn knowing(mut b: Playbook, dir: &Path, follow: f64, sharp: f64, read: (u32, f64)) -> Playbook {
    (b.tree_pv_model_read, b.tree_pv_model_read_sharp) = read;
    (b.tree_pv_model_dir, b.tree_pv_model_follow, b.tree_pv_model_sharp) = (dir.to_string_lossy().into(), follow, sharp);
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
fn play(engine: &Engine, id: u64, seed: i64, books: [&Playbook; 2], calmer: Option<&[Playbook; 2]>, solved: Option<&Solved>, scramble: bool, control: bool, start: Option<&Start>, stop: Option<i32>, on: &[Option<Arc<Mind>>; 2], under: &Mutex<Under>) -> Played {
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
        let p = play_out(engine, id, seed, books, calmer, solved, scramble, control, start, stop, &|| on_ground(ground(0)), other, under);
        on_ground(None);
        p
    })
}
/// A game under way: its network, every turn played and every lesson so far. What a stop would lose is kept in a file (`save`) and goes on
/// at the next start: a game's boards and what each side knows follow from its turns. Without that the long games would be missing among
/// the lessons, because those are what a stop meets.
#[derive(Clone, Default)]
struct Under {
    id: u64,
    net: u32,
    turns: Vec<[RawTurn; 2]>,
    recs: Vec<Rec>,
    /// the engine's seed, and the ticks before the board that the game began on (`begins`), which are played already and no lesson
    seed: i64,
    from: i32,
    /// what the game's line says of that board
    begun: String,
    /// where the mixed final move was drawn, and by which odds, for the game's line
    drawn: Vec<String>,
    /// so many ticks were played before this start
    lived: usize,
    /// and from this one of them on both sides think again, and play what they played: a tree and a side's picture of a hidden opponent
    /// are kept nowhere, and come from the searches since it was last in sight
    think: i32,
}
impl Under {
    /// (a turn that does not pack: the game is left out; there is none of them)
    fn write(&self, map: &str, o: &mut impl std::io::Write) -> std::io::Result<bool> {
        // (one that has not come to its board yet begins anew)
        if (self.turns.len() as i32) < self.from { return Ok(false) }
        let Some(turns) = self.turns.iter().map(|t| Some([t[0].pack()?, t[1].pack()?])).collect::<Option<Vec<_>>>() else { return Ok(false) };
        let mut b = Vec::new();
        Game { map: map.into(), id: self.id, seed: self.seed, z: 0, recs: self.recs.clone() }.write(&mut b);
        o.write_all(&self.net.to_le_bytes())?;
        o.write_all(&(turns.len() as u32).to_le_bytes())?;
        for t in turns.as_flattened() { o.write_all(&t.to_le_bytes())?; }
        o.write_all(&(b.len() as u32).to_le_bytes())?;
        o.write_all(&b)?;
        // (no network has these numbers: a file from before there were any reads as it did)
        for (mark, d) in [(u32::MAX, self.drawn.join(";")), (u32::MAX - 1, format!("{}{}", self.from, self.begun))] {
            if d.is_empty() || d == "0" { continue }
            o.write_all(&mark.to_le_bytes())?;
            o.write_all(&(d.len() as u32).to_le_bytes())?;
            o.write_all(d.as_bytes())?;
        }
        Ok(true)
    }
    fn read_all(map: &str, b: &[u8]) -> Vec<Under> {
        fn number(b: &mut &[u8]) -> Option<u32> {
            let (n, rest) = b.split_first_chunk::<4>()?;
            *b = rest;
            Some(u32::from_le_bytes(*n))
        }
        fn one(map: &str, b: &mut &[u8]) -> Option<Under> {
            let (net, n) = (number(b)?, number(b)?);
            let turns = (0..n).map(|_| Some([RawTurn::unpack(number(b)?), RawTurn::unpack(number(b)?)])).collect::<Option<Vec<_>>>()?;
            let long = number(b)? as usize;
            let (game, rest) = b.split_at_checked(long)?;
            *b = rest;
            let mut text = |mark: u32| {
                if !b.starts_with(&mark.to_le_bytes()) { return Some("") }
                let long = (number(b), number(b)?).1 as usize;
                let (d, rest) = b.split_at_checked(long)?;
                *b = rest;
                std::str::from_utf8(d).ok()
            };
            let (drawn, begun) = (text(u32::MAX)?, text(u32::MAX - 1)?);
            let drawn = if drawn.is_empty() { Vec::new() } else { drawn.split(';').map(String::from).collect() };
            let (from, begun) = begun.split_once(' ').map_or((0, String::new()), |(n, t)| (n.parse().unwrap_or(0), format!(" {t}")));
            let g = Game::read_all(game).pop().filter(|g| g.map == map)?;
            // a side that sees the other thinks from two ticks before, one that does not from two before it last did
            let sight = |x: u8| g.recs.iter().rev().find(|r| r.me == x).and_then(|r| r.last_seen).map_or(0, |l| l.0);
            let think = if std::env::var("FROM_THE_FIRST").is_ok() { 0 } else { sight(0).min(sight(1)) - 2 };
            Some(Under { id: g.id, seed: g.seed, from, begun, net, lived: turns.len(), think: think.max(from), turns, recs: g.recs, drawn })
        }
        let mut b = b;
        std::iter::from_fn(|| one(map, &mut b)).collect()
    }
}
/// 1 and up: the program ends with this code as soon as its games are kept, or, where nobody keeps them (`KEEPS`), at once.
static ENDING: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static KEEPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// games played since the program began
static OVER: AtomicU64 = AtomicU64::new(0);
/// and turns thought about
static TURNS: AtomicU64 = AtomicU64::new(0);
/// Bytes of memory that this program has now, the GPU's with it, and how short of memory the whole machine is, as macOS says it: 1 not at all, 2 a
/// warning, 4 critical. (Elsewhere the file OWNPLAY_LEVEL may say it, for a test.)
fn memory() -> (u64, i32) {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32;
            fn sysctlbyname(name: *const std::ffi::c_char, old: *mut i32, len: *mut usize, new: *const u8, new_len: usize) -> i32;
        }
        // (`rusage_info_v0`: 16 bytes of a name, then numbers of 8 bytes; the eighth of them is the footprint)
        let mut u = [0u64; 64];
        let ok = unsafe { proc_pid_rusage(std::process::id() as i32, 0, u.as_mut_ptr()) } == 0;
        let (mut level, mut len) = (0i32, 4usize);
        let told = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), &mut level, &mut len, std::ptr::null(), 0) } == 0;
        // (what can not be read counts as too much: without a look there is no limit)
        (if ok { u[9] } else { u64::MAX }, if told { level } else { 4 })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let kb = t.lines().find_map(|l| l.strip_prefix("VmRSS:")?.trim().strip_suffix(" kB")?.parse::<u64>().ok());
        (kb.map_or(u64::MAX, |k| k * 1024), std::env::var_os("OWNPLAY_LEVEL").and_then(|f| std::fs::read_to_string(f).ok()?.trim().parse().ok()).unwrap_or(1))
    }
}
/// No side thinks while this is set: the machine is short of memory.
static HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Ends the program as soon as it has more than `most` bytes, or the machine is critically short of memory, or short of it for 3 seconds without a
/// break (macOS warns for a tenth of a second now and then with half of the memory free); until then nobody thinks. Looks 20 times a second.
fn watch_memory(most: u64) {
    std::thread::spawn(move || {
        let mut since: Option<Instant> = None;
        loop {
            let (has, level) = memory();
            since = if level > 1 { since.or_else(|| Some(Instant::now())) } else { None };
            HOLD.store(since.is_some(), Relaxed);
            let long = since.is_some_and(|t| t.elapsed().as_secs() >= 3);
            if has > most || level > 2 || long {
                eprintln!("ENDED: {} MB in use, the limit is {} MB{}", has >> 20, most >> 20, if level > 1 { format!("; this machine is short of memory (level {level})") } else { String::new() });
                ENDING.store(3, Relaxed);
                // (a second is enough)
                if KEEPS.load(Relaxed) { std::thread::sleep(std::time::Duration::from_secs(15)); }
                std::process::exit(3);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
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
    while HOLD.load(Relaxed) { std::thread::sleep(std::time::Duration::from_millis(100)); }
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
fn play_out<'a>(engine: &Engine, id: u64, seed: i64, books: [&'a Playbook; 2], calmer: Option<&'a [Playbook; 2]>, solved: Option<&Solved>, scramble: bool, control: bool, start: Option<&Start>, stop: Option<i32>, here: &dyn Fn(), other: Option<Other<'a>>, under: &Mutex<Under>) -> Played {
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
    [0, 1].iter().for_each(|i| trackers[*i].healing = books[*i].name == "own" || books[*i].name == "own-frozen" || books[*i].name == "own-rival");
    // (a shot in view names the tile it was fired from)
    [0, 1].iter().for_each(|i| trackers[*i].shot_origin = books[*i].track_shot_origin);
    // (a shot told of but not in view, fired as the other stepped into view)
    [0, 1].iter().for_each(|i| trackers[*i].heard_shot = books[*i].track_heard_shot);
    // (each is away while its side thinks)
    let mut trackers = trackers.map(Some);
    let mut prev: [Option<RawTurn>; 2] = [None; 2];
    let mut events: Vec<Event> = Vec::new();
    let (lived, think_from, from) = { let u = under.lock().unwrap(); (u.lived as i32, u.think, start.map_or(u.from, |b| b.tick)) };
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
    // damage dealt up to the board a game begins on
    let mut dealt = [0; 2];
    while s.result.is_none() && stop.is_none_or(|t| s.tick < t) {
        if from == s.tick {
            dealt = [s.fighters[0].damage_dealt, s.fighters[1].damage_dealt];
        }
        let mut turns = [RawTurn::IDLE; 2];
        // this tick's lessons, and, of a game that goes on after a stop, what was played
        let mut recs: Vec<Rec> = Vec::with_capacity(2);
        let mut drawn_at: Vec<String> = Vec::new();
        let was = (s.tick < lived).then(|| under.lock().unwrap().turns[s.tick as usize]);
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
            // (a real game up to the board this one begins on)
            if let Some(turns_were) = start.filter(|b| s.tick < b.tick).map(|b| b.turns[s.tick as usize][i]) {
                (turns[i], prev[i]) = (turns_were, Some(turns_were));
                // (no lesson, but the trainer works out from it when this side last saw each pad)
                if let Some(b) = t.belief.filter(|_| books[i].name != "own-frozen") {
                    recs.push(Rec { tick: s.tick, me: i as u8, kind: BEFORE, last_seen: t.enemy_last_seen, q: None, pol: [0; CLASSES], offer: [false; CLASSES], s: plain(&b) });
                }
                continue;
            }
            if let Some(was) = was.filter(|_| s.tick < think_from) {
                (turns[i], prev[i]) = (was[i], Some(was[i]));
                continue;
            }
            // (`control`, the leak check checked: a search that IS told the hidden position must give the leak away)
            asks.push(Ask { t: trackers[i].take().unwrap(), view, book: calmer.filter(|_| calm(id, i, s.tick)).map_or(books[i], |c| &c[i]), oracle: control.then_some(shown), sent: sent[i].take() });
        }
        let views: Vec<View> = asks.iter().map(|a| a.view.clone()).collect();
        // (both think, or, on the way to a board that the game begins on, neither)
        let thoughts = match (asks.pop(), asks.pop(), &other) {
            (Some(second), Some(first), Some((ask, told))) => {
                ask.send(second).ok().expect("the other side's thread ended");
                vec![think(first), told.recv().expect("the other side's thread ended")]
            }
            (Some(second), Some(first), None) => vec![think(first), think(second)],
            _ => Vec::new(),
        };
        for (i, Thought { t: back, d, root }) in thoughts.into_iter().enumerate() {
            let (t, view) = (trackers[i].insert(back), &views[i]);
            if let Some(was) = was {
                (turns[i], prev[i], sent[i]) = (was[i], Some(was[i]), Some(was[i]));
                continue;
            }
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
            // (the side an attacker is taught to beat teaches nothing)
            if books[i].name == "own-frozen" { continue }
            let mut rec = Rec { tick: s.tick, me: i as u8, kind: NO_TURN, last_seen: t.enemy_last_seen, q: None, pol: [0; CLASSES], offer: [false; CLASSES], s: plain(&belief) };
            rec.kind = match d.note {
                "pv" => SEEN,
                "pv-guess" => UNSEEN,
                "cannot act" => NO_TURN,
                _ if books[i].name == "live" || books[i].name == "own-rival" => NO_TURN, // (its hand rules may decide)
                other => panic!("game {id} tick {} fighter {i}: '{other}' decided, not the search", s.tick),
            };
            if books[i].name == "live" || books[i].name == "own-rival" {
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
                if rec.kind == SEEN && !as_solved {
                    // the odds the mixed final move was drawn by, where it was
                    LAST_ROOT.with(|l| if let Some(m) = l.borrow().as_ref().and_then(|r| Some((r.mixed.as_ref().filter(|m| m.shares.len() > 1)?, &r.acts[i]))) {
                        let mut by = [0f32; CLASSES];
                        m.0.shares.iter().for_each(|x| by[class_of(&m.1[x.0].0)] += x.1);
                        let all: f32 = by.iter().sum();
                        let odds: Vec<String> = (0..CLASSES).filter(|c| by[*c] > 0.0).map(|c| format!("{c}={}", (by[c] / all * 255.0).round())).collect();
                        drawn_at.push(format!("{}.{i}:{}", s.tick, odds.join(",")));
                    });
                }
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
            }
            recs.push(rec);
        }
        {
            let mut u = under.lock().unwrap();
            if was.is_none() {
                u.recs.append(&mut recs);
                u.drawn.append(&mut drawn_at);
                u.turns.push(turns);
            }
            let from = u.recs.partition_point(|r| r.tick < s.tick);
            for r in u.recs[from..].iter().take_while(|r| r.tick == s.tick && r.kind != BEFORE) {
                kinds[r.kind as usize] += 1;
                if r.kind == UNSEEN {
                    // (for the game's line only: how far the likeliest guess was off, by ticks since the last sight)
                    let (a, b) = (r.s.fighters[1 - r.me as usize].pos, s.fighters[1 - r.me as usize].pos);
                    let far = (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) as u32;
                    let o = &mut off[match r.last_seen { None => 0, Some((k, _)) if s.tick - k <= 3 => 1, Some((k, _)) if s.tick - k <= 10 => 2, _ => 3 }];
                    *o = [o[0] + 1, o[1] + far, o[2] + (far == 0) as u32];
                }
            }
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
        did[i][7] = (s.fighters[i].damage_dealt - dealt[i]) as u32;
    }
    // (0 too where the game was stopped)
    let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as i8;
    let sum = |k: usize| did[0][k] + did[1][k];
    let line = format!(
        "{id} result {z} ticks {} seen {} unseen {} no-turn {} looked-up {} found {} as-solved {} off {} shot-lost {} idled {} narrowed {} settled {} level {} kin-narrowed {} kin-settled {} kin-level {} mismatch {lost} shots {} unseen-shots {} frost {} burst {} dash {} health {} power {} zone {},{}/{},{} stay {}/{} pads {},{}/{},{} dealt {} {} dark {}/{} secs {:.1} end {}",
        s.tick, kinds[1] + kinds[3], kinds[2], kinds[0], held[0], held[1], held[2], off.map(|o| format!("{},{},{}", o[0], o[1], o[2])).join("/"), held[3], held[4], by[0][0], by[0][1], by[0][2], by[1][0], by[1][1], by[1][2], sum(0), sum(1), sum(2), sum(3), sum(4), sum(5), sum(6), zone[0][0], zone[0][1], zone[1][0], zone[1][1], stay[0][0], stay[1][0], did[0][5], did[0][6], did[1][5], did[1][6], did[0][7], did[1][7], dark[0].map(|n| n.to_string()).join(","), dark[1].map(|n| n.to_string()).join(","),
        begun.elapsed().as_secs_f64(), s.result.map_or("stopped", |r| r.reason.name())
    );
    let mut u = under.lock().unwrap().clone();
    let line = if u.drawn.is_empty() { line } else { format!("{line} drawn-at {}", u.drawn.join(";")) };
    let game = Game { map: engine.map.name.clone(), id, seed, z, recs: std::mem::take(&mut u.recs) };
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
    /// The network of that number, if it is still there.
    fn at(&self, g: u32) -> Option<(u32, PathBuf)> {
        let dir = self.here.join(format!("n{g:04}"));
        let to = dir.join(format!("{}.json", self.map));
        // (one at a time, so that nobody reads half a file)
        let _one = self.at.lock().unwrap();
        (to.exists() || std::fs::create_dir_all(&dir).is_ok() && std::fs::copy(self.root.join(format!("nets/n{g:04}.json")), &to).is_ok()
            && victris_engine::pvnet::PvNet::load(&to).is_some_and(|n| n.map == self.map)).then_some((g, dir))
    }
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
        // (hundreds of threads, whose searches fly their shots elsewhere)
        victris_engine::geom::SWEEP_BITS.store(9, Relaxed);
    }
    // the forest, and the networks it searches with now, by their folder: one goes when the last game that plays with it is over
    let ground: Arc<OnceLock<Arc<Forest>>> = Default::default();
    let minds: Mutex<Vec<(PathBuf, Weak<Mind>)>> = Default::default();
    let ground_of = |dir: &Path| -> Option<Arc<Mind>> {
        let how = forest?;
        let mut all = minds.lock().unwrap();
        all.retain(|m| m.1.strong_count() > 0);
        if let Some(m) = all.iter().find(|m| m.0 == dir).and_then(|m| m.1.upgrade()) {
            return Some(m);
        }
        let net = victris_engine::pvnet::PvNet::load(&dir.join(format!("{map}.json"))).expect("a network that does not read");
        let c = victris_engine::pvsearch::PvConfig::default();
        let f = ground.get_or_init(|| victris_forest::open(how, &engine, c.c, c.fpu, c.even).expect("no forest"));
        let m = f.mind(&net).expect("no place for a network");
        all.push((dir.to_path_buf(), Arc::downgrade(&m)));
        Some(m)
    };
    // what the forest does, every 10 seconds (`--say N`: every N)
    // (`--seconds N`: the program ends after so long, for measuring)
    let seconds: f64 = opt("--seconds").map_or(f64::INFINITY, |v| v.parse().unwrap());
    let (told, pause) = (ground.clone(), std::time::Duration::from_secs(opt("--say").map_or(10, |v| v.parse().unwrap())));
    let speak = move || {
        let mut last = [0; 7];
        let (mut t, mut cores, begun) = (Instant::now(), cpu_seconds(), Instant::now());
        loop {
            std::thread::sleep(pause);
            if let Some(f) = told.get() {
                eprintln!("forest, {:.0} s: {} games over, {} turns; {} MB in use; {:.1} cores busy; {}", begun.elapsed().as_secs_f64(), OVER.load(Relaxed), TURNS.load(Relaxed), memory().0 >> 20, (cpu_seconds() - cores) / t.elapsed().as_secs_f64(), f.say(&mut last, t.elapsed().as_secs_f64()));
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
    let both_into = a.iter().any(|x| x == "--both-dodge-into");
    let both_sums: Option<u8> = opt("--both-sum-aims").map(|v| v.parse().unwrap());
    let both_reach = a.iter().any(|x| x == "--both-reach");
    let both_whole = a.iter().any(|x| x == "--both-whole");
    let keep_dash = a.iter().any(|x| x == "--keep-dash");
    let both_habit = opt("--both-habit");
    let mix_of = |t: &str| { let mut w = t.split_whitespace().flat_map(|w| w.split(',')); (w.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0), w.next().map_or(1000, |v| (v.parse::<f64>().unwrap() * 1000.0) as u32)) };
    let both_mix: Option<(u32, u32)> = opt("--both-mix").map(|v| mix_of(&v));
    let both_by_table = a.iter().any(|x| x == "--both-by-table");
    let both_shake: Option<Shake> = opt("--both-shake").map(|v| shake_of(&v));
    let set_odds = || { BY_TABLE.store(both_by_table || root.join("by_table").exists(), Relaxed); *SHAKE.lock().unwrap() = both_shake.or_else(|| Some(shake_of(&std::fs::read_to_string(root.join("shake.txt")).ok()?))).unwrap_or((0.0, 2, false)); { let m = both_mix.or_else(|| Some(mix_of(&std::fs::read_to_string(root.join("mix.txt")).ok()?))).unwrap_or((0, 1000)); MIX.store(m.0, Relaxed); MIX_READ.store(m.1, Relaxed) }; HABIT.store(both_habit.clone().or_else(|| std::fs::read_to_string(root.join("habit.txt")).ok()).and_then(|t| habit_of(&t)).map_or(0, |(s, w)| ((s * 1000.0) as u32) << 4 | w as u32 & 15), Relaxed); REACH.store(both_reach || root.join("reach").exists(), Relaxed); WHOLE.store(both_whole || root.join("whole").exists(), Relaxed); KEEP.store(keep_dash || root.join("keepdash").exists(), Relaxed); DODGE.store(both_dodge || root.join("dodge").exists(), Relaxed); INTO.store(both_into || root.join("dodge_into").exists(), Relaxed); SUMS.store(both_sums.or_else(|| std::fs::read_to_string(root.join("sum_aims.txt")).ok()?.trim().parse().ok()).unwrap_or(0), Relaxed); ODDS.store(both_odds.or_else(|| std::fs::read_to_string(root.join("odds.txt")).ok()?.trim().parse().ok()).unwrap_or(0), Relaxed); };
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
        let into = a.iter().any(|x| x == "--dodge-into");
        let sums: Option<u8> = opt("--sum-aims").map(|v| v.parse().unwrap());
        let shake: Option<Shake> = opt("--shake").map(|v| shake_of(&v));
        // (`--aim X`: the new side's shots at a hidden opponent take the aim most likely to hit, and none under X; `Playbook::tree_pv_unseen_aim`)
        let aim: f32 = opt("--aim").map_or(0.0, |v| v.parse().unwrap());
        let habit = opt("--habit").and_then(|t| habit_of(&t));
        let reach = a.iter().any(|x| x == "--reach");
        let whole = a.iter().any(|x| x == "--whole");
        // `--follow F [--sharp S]`: the new side's search has the other do what the other's network says in a share F of its lines
        let follow: Option<f64> = opt("--follow").map(|v| v.parse().unwrap());
        let sharp: f64 = opt("--sharp").map_or(1.0, |v| v.parse().unwrap());
        let read: (u32, f64) = (opt("--read").map_or(0, |v| v.parse().unwrap()), opt("--read-sharp").map_or(2.0, |v| v.parse().unwrap()));
        let by_odds: Option<u32> = opt("--odds").map(|v| v.parse().unwrap());
        let rays: Option<u32> = opt("--rays").map(|v| v.parse().unwrap());
        let (pull, untried): (f64, f64) = (opt("--pull").map_or(0.0, |v| v.parse().unwrap()), opt("--untried").map_or(0.0, |v| v.parse().unwrap()));
        // `--boards FILE --kind K [--ticks 24]`: in place of a match, boards of real games played on for so many ticks: once with the new side in the seat the board
        // was picked for and once with the other network in both, the other side the same. What each deals and takes.
        if let Some(f) = opt("--boards") {
            let kind = opt("--kind").unwrap_or("power".into());
            let ticks: i32 = opt("--ticks").map_or(24, |v| v.parse().unwrap());
            let all: Vec<&Start> = starts(Path::new(&f)).iter().filter(|b| b.kind == kind).collect();
            let step = (all.len() as u64 / games.unwrap_or(60)).max(1) as usize;
            let all: Vec<&Start> = all.into_iter().skip(first as usize % step).step_by(step).take(games.unwrap_or(60) as usize).collect();
            // by board: [new, other] in the seat: dealt, taken
            let got: Mutex<Vec<[[f64; 2]; 2]>> = Mutex::new(vec![[[0.0; 2]; 2]; all.len()]);
            std::thread::scope(|sc| for _ in 0..threads {
                sc.spawn(|| loop {
                    let k = next.fetch_add(1, Relaxed) as usize;
                    if k >= 2 * all.len() { break }
                    let (b, who) = (all[k / 2], k % 2);
                    let seat = b.seat;
                    let mut new = if who == 0 { match_book(&ours, n, seat) } else { match_book(&dir, theirs, seat) };
                    if let (Some(f), 0) = (follow, who) { new = knowing(new, &dir, f, sharp, read); }
                    let old = match_book(&dir, theirs, 1 - seat);
                    let p = play(&engine, k as u64, b.seed, if seat == 0 { [&new, &old] } else { [&old, &new] }, None, None, false, false, Some(b), Some(b.tick + ticks), &[None, None], &Default::default());
                    let hp: Vec<f64> = p.line.split(" dealt ").nth(1).unwrap().split(' ').take(2).map(|v| v.parse().unwrap()).collect();
                    got.lock().unwrap()[k / 2][who] = [hp[seat], hp[1 - seat]];
                    marshal::policy::pv_forget();
                });
            });
            let got = got.into_inner().unwrap();
            let show = |f: &dyn Fn(&[[f64; 2]; 2]) -> f64| {
                let m = got.iter().map(f).sum::<f64>() / got.len() as f64;
                let sd = (got.iter().map(|g| (f(g) - m).powi(2)).sum::<f64>() / (got.len() as f64 - 1.0)).sqrt();
                format!("{m:.1} +-{:.1}", 1.96 * sd / (got.len() as f64).sqrt())
            };
            println!("{} boards '{kind}', {ticks} ticks, {n} lines: in the seat the new side deals {}, takes {}; the other network there deals {}, takes {}; new less other, dealt less taken: {}", got.len(),
                show(&|g| g[0][0]), show(&|g| g[0][1]), show(&|g| g[1][0]), show(&|g| g[1][1]), show(&|g| g[0][0] - g[0][1] - g[1][0] + g[1][1]));
            let _ = std::fs::remove_dir_all(&here);
            return;
        }
        // `--mix SHARE`: the new side draws its turn where it could be read, with so much of its lines for the pairs of turns; `--mix-gain G`: from that gain on
        let mix: (f64, f64) = (opt("--mix").map_or(0.0, |v| v.parse().unwrap()), opt("--mix-gain").map_or(victris_engine::mixturn::How::default().gain as f64, |v| v.parse().unwrap()));
        // `--other-mix-more N`: the other side draws its turn where it could be read, with N lines more for the pairs; `--read-mix N`: a reading side works that mix out too
        let (mix_more, read_mix): (u32, u32) = (opt("--other-mix-more").map_or(0, |v| v.parse().unwrap()), opt("--read-mix").map_or(0, |v| v.parse().unwrap()));
        // `--model FILE`: the network the new side takes the other for, in place of the one the other plays with
        let model = opt("--model").map_or(dir.clone(), |f| {
            let to = here.join("model");
            std::fs::create_dir_all(&to).unwrap();
            std::fs::copy(&f, to.join(format!("{map}.json"))).expect("--model does not read");
            to
        });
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
                    let (a, b) = ({ let mut b = match_book(&ours, n, seat); b.tree_pv_pull = pull; b.tree_pv_untried = untried; (b.tree_pv_mix, b.tree_pv_mix_gain) = mix; if let Some(f) = follow { b = knowing(b, &model, f, sharp, read); b.tree_pv_model_mix = read_mix; } if let Some(n) = by_odds { b.tree_pv_unseen_odds = n; } if reach { b.tree_pv_frost_reach = true; } if whole { b.tree_pv_whole_list = true; } if dodge { b.tree_pv_dodge = true; } if into { b.tree_pv_dodge_into = true; } if let Some(n) = sums { b.tree_pv_sum_aims = n; } if let Some(n) = shake { (b.tree_pv_shake, b.tree_pv_shake_from, b.tree_pv_settle) = n; } b.tree_pv_unseen_aim = aim; if let Some((s, w)) = habit { (b.tree_pv_habit, b.tree_pv_habits) = (s, w); } if let Some(n) = rays { b.tree_pv_rays = n; } if let Some(n) = frosts { b.tree_pv_frosts = n; } b }, if alike { let mut b = match_book(&dir, theirs, 1 - seat); if rays.is_some() { b.tree_pv_rays = 0; } if frosts.is_some() { b.tree_pv_frosts = 0; } if frost { b.tree_pv_unseen_frost = false; b.tree_pv_frost_theirs = known; } if lanes { b.tree_pv_unseen_lanes = false; b.tree_pv_lanes_theirs = known; } b.tree_pv_unseen_group = false; if mix_more > 0 { (b.tree_pv_mix, b.tree_pv_mix_more, b.tree_pv_mix_gain) = (0.5, mix_more, mix.1); } if plain_other { b.name = "own-plain".into(); } if plain_other || only_heard { b.track_heard_shot = false; } if plain_other || only_new { picture(b, false) } else { b } } else { picture(live_book(&dir, theirs), false) });
                    // (`--forest-new`: only the new side's searches are there, the other's on the processor as ever)
                    let mut on = [ground_of(&ours), if a_new { None } else { ground_of(&dir) }];
                    if seat == 1 { on.swap(0, 1); }
                    let was = (std::time::Instant::now(), victris_engine::pvsearch::LINES.load(Relaxed));
                    let p = play(&engine, seed, seed as i64, if seat == 0 { [&a, &b] } else { [&b, &a] }, None, None, false, false, None, None, &on, &Default::default());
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
        if mix.0 > 0.0 || mix_more > 0 {
            let n = [0, 1, 2].map(|i| marshal::policy::PV_MIX_STATS[i].load(Relaxed));
            println!("mix: of {} turns in sight {} were drawn, {} of them not the most visited one", n[0], n[1], n[2]);
        }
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
    // Those under way (`Under`), and those of the last run, which go on first. ROOT/under/wW.games has them, wW.over the numbers of those that
    // are written: after a crash a game of the file may be over long ago.
    let under: Mutex<BTreeMap<u64, Arc<Mutex<Under>>>> = Default::default();
    let (kept, over) = (root.join(format!("under/w{worker}.games")), root.join(format!("under/w{worker}.over")));
    let keeps = games.is_none() && forest.is_some();
    let again: Mutex<Vec<Under>> = Mutex::new(if keeps {
        let over = std::fs::read_to_string(&over).unwrap_or_default();
        let over: std::collections::HashSet<u64> = over.lines().filter_map(|l| l.parse().ok()).collect();
        let was = std::fs::read(&kept).unwrap_or_default();
        let mut l = Under::read_all(&map, &was);
        if l.is_empty() && !was.is_empty() { eprintln!("{kept:?} does not read"); }
        l.retain(|u| !over.contains(&u.id));
        if !l.is_empty() {
            eprintln!("{} games of the last run go on, {} ticks were played", l.len(), l.iter().map(|u| u.lived).sum::<usize>());
        }
        l
    } else { Vec::new() });
    // (held while games go to their files: the program does not end in the middle)
    let writing: Mutex<()> = Mutex::new(());
    let save = || -> std::io::Result<()> {
        // (games that wait for a thread are under way too)
        let all: Vec<Arc<Mutex<Under>>> = {
            let wait = again.lock().unwrap();
            under.lock().unwrap().values().cloned().chain(wait.iter().map(|u| Arc::new(Mutex::new(u.clone())))).collect()
        };
        std::fs::create_dir_all(kept.parent().unwrap())?;
        let part = kept.with_extension("part");
        let mut o = std::io::BufWriter::new(std::fs::File::create(&part)?);
        for u in all {
            let u = u.lock().unwrap();
            if !u.turns.is_empty() { u.write(&map, &mut o)?; }
        }
        o.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&part, &kept)
    };
    let flush = |all: bool| {
        let _one = writing.lock().unwrap();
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
                        if keeps {
                            let numbers: String = v.iter().map(|p| format!("{}\n", p.game.id)).collect();
                            let _ = std::fs::create_dir_all(over.parent().unwrap());
                            let _ = std::fs::OpenOptions::new().create(true).append(true).open(&over).and_then(|mut f| std::io::Write::write_all(&mut f, numbers.as_bytes()));
                        }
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
        // `now` in the file that ends the run: at once. Those that are over are written, those under way are kept for the next start; the same when
        // memory runs out (`ENDING`), and every ten minutes in case of a crash.
        if keeps {
            KEEPS.store(true, Relaxed);
            let (flush, save, done, here, stop) = (&flush, &save, &done, &here, &stop);
            sc.spawn(move || {
                let mut last = Instant::now();
                while !done.load(Relaxed) {
                    if stop.as_ref().is_some_and(|s| std::fs::read_to_string(s).is_ok_and(|t| t.trim() == "now")) { ENDING.store(100, Relaxed); }
                    let code = ENDING.load(Relaxed);
                    if code > 0 || last.elapsed().as_secs() >= 600 {
                        // (first the games under way: one that ends in between is in both, and `over` says so)
                        let t = Instant::now();
                        if let Err(e) = save() { eprintln!("NOT kept, the games under way: {e}"); }
                        last = Instant::now();
                        if code > 0 {
                            eprintln!("the games under way are kept, in {:.1} s", t.elapsed().as_secs_f64());
                            flush(true);
                            let _ = std::fs::remove_dir_all(here);
                            std::process::exit(if code == 100 { 0 } else { code });
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            });
        }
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
                let mut newest = nets.newest();
                // a game of the last run goes on with its network, or, if that is gone, with the newest
                let on_with = {
                    let mut wait = again.lock().unwrap();
                    let u = if newest.is_some() { wait.pop() } else { None };
                    u.map(|u| { let (id, u) = (u.id, Arc::new(Mutex::new(u))); under.lock().unwrap().insert(id, u.clone()); u })
                };
                if let Some(u) = &on_with { newest = nets.at(u.lock().unwrap().net).or(newest); }
                let Some((g, dir)) = newest else {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                };
                let id = if let Some(u) = &on_with { u.lock().unwrap().id } else {
                    let k = next.fetch_add(1, Relaxed);
                    if games.is_some_and(|n| k >= n) { break }
                    if games.is_none() && k >= FRESH_AFTER {
                        // (the next start goes on with the games under way)
                        if keeps { ENDING.store(100, Relaxed); }
                        break;
                    }
                    first + k
                };
                let n = lines();
                set_odds();
                let mut books = [book(&dir, n, 0, carry), book(&dir, n, 1, carry)];
                // the mixed final move, for both sides; an attacker's or a frozen network's book, set below, has none
                let mixing = |b: &mut Playbook| if MIX.load(Relaxed) > 0 { (b.tree_pv_mix, b.tree_pv_mix_more, b.tree_pv_mix_here, b.tree_pv_mix_read) = (0.5, MIX.load(Relaxed), true, MIX_READ.load(Relaxed) as f64 / 1000.0) };
                books.iter_mut().for_each(mixing);
                // some games against today's live network, which sees no more than it would in a match either
                let against = rival().filter(|r| id * 61 % 100 < r.0).map(|r| ((id / 100 + id) as usize % 2, r.1));
                if let Some((seat, lines)) = against {
                    books[seat] = live_book(&here.join("live"), lines);
                }
                let fight = attack(&root, &here, &map);
                let mut against_line = String::new();
                let mut begin: Option<&'static Start> = None;
                if let Some(a) = &fight {
                    let mut seat = (id % 2) as usize;
                    if let Some((file, kinds, share)) = &a.starts {
                        if id * 53 % 100 < *share {
                            let all: Vec<&'static Start> = starts(file).iter().filter(|b| kinds.contains(&b.kind)).collect();
                            let b = all[(id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20) as usize % all.len()];
                            (begin, seat) = (Some(b), 1 - b.seat);
                        }
                    }
                    let mix = (id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 33) as usize;
                    let f = &a.frozen[mix % a.frozen.len()];
                    let theirs = a.lines.0 + (mix / 64 % 1000) as u32 * (a.lines.1 - a.lines.0) / 999;
                    let mut b = book(&dir, n, 1 - seat, carry);
                    (b.tree_pv_wander, b.tree_pv_wide) = (a.wander, a.wide);
                    books[1 - seat] = if a.follow < 0.0 { b } else { knowing(b, f, a.follow, a.sharp, a.read) };
                    books[seat] = match_book(f, theirs, seat);
                    books[seat].name = "own-frozen".into();
                    against_line = format!(" frozen {seat} {theirs} {}", f.file_name().unwrap().to_string_lossy());
                    if let Some(b) = begin {
                        against_line += &format!(" from {} {}", b.kind, b.tick);
                    }
                }
                // an attacker as the other side: which one goes by the game's number
                let mut at = id * 71 % 100;
                for r in if fight.is_none() && against.is_none() { rivals(&root, &here, &map) } else { Vec::new() } {
                    if at >= r.share {
                        at -= r.share;
                        continue;
                    }
                    let mix = (id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 33) as usize;
                    let mut seat = mix % 2;
                    if let Some((file, kinds, board)) = &r.how.starts {
                        if (mix / 2 % 100) as u64 >= 100 - *board {
                            let all: Vec<&'static Start> = starts(file).iter().filter(|b| kinds.contains(&b.kind)).collect();
                            let b = all[mix / 200 % all.len()];
                            (begin, seat) = (Some(b), if ((mix / 7) % 100) as u64 >= r.turned { b.seat } else { 1 - b.seat });
                        }
                    }
                    let theirs = r.how.lines.0 + (mix / 64 % 1000) as u32 * (r.how.lines.1 - r.how.lines.0) / 999;
                    let or_newest = |f: &PathBuf| if f.as_os_str().is_empty() { dir.clone() } else { f.clone() };
                    let mut b = match_book(&or_newest(&r.net), theirs, seat);
                    // (it keeps to no habit)
                    b.tree_pv_habit = 0.0;
                    books[seat] = if r.how.follow < 0.0 { b } else { knowing(b, &or_newest(&r.how.frozen[mix / 3 % r.how.frozen.len()]), r.how.follow, r.how.sharp, r.how.read) };
                    books[seat].name = "own-rival".into();
                    if r.mix > 0 && MIX.load(Relaxed) == 0 {
                        (books[1 - seat].tree_pv_mix, books[1 - seat].tree_pv_mix_more) = (0.5, r.mix);
                    }
                    against_line = format!(" rival {} {seat} {theirs}{}", r.name, if r.mix > 0 { format!(" mix {}", r.mix) } else { String::new() });
                    if let Some(b) = begin {
                        against_line += &format!(" from {} {}", b.kind, b.tick);
                    }
                    break;
                }
                let calmer = books.clone().map(|b| if b.name == "live" || b.name == "own-rival" { b } else { Playbook { tree_pv_wander: 1e-6, ..b } });
                let steady = id * 37 % 100 < share(); // (spread evenly over the numbers)
                // (an attacker's search and ours against it are not for the chip yet)
                let on = [0, 1].map(|_| if against.is_some() || !against_line.is_empty() { None } else { ground_of(&dir) });
                // the network against itself, from a board of our own games
                if let (true, None, Some((file, kinds, share))) = (against.is_none() && against_line.is_empty(), &on_with, begins(&root)) {
                    let mix = (id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 33) as usize;
                    let all: Vec<&'static Start> = starts(&file).iter().filter(|b| kinds.contains(&b.kind)).collect();
                    if ((mix % 100) as u64) < share && !all.is_empty() {
                        begin = Some(all[mix / 100 % all.len()]);
                    }
                }
                let seed = begin.map_or(id as i64, |b| b.seed);
                let begun = begin.filter(|_| against_line.is_empty()).map_or(String::new(), |b| format!(" begun {} {} {}", b.kind, b.tick, b.seat));
                let game = on_with.unwrap_or_else(|| Arc::new(Mutex::new(Under { id, seed, from: begin.map_or(0, |b| b.tick), begun, ..Default::default() })));
                let (lived, seed, begun) = { let mut u = game.lock().unwrap(); u.net = g; (u.lived, u.seed, u.begun.clone()) };
                if on[0].is_some() { under.lock().unwrap().insert(id, game.clone()); }
                let mut p = play(&engine, id, seed, [&books[0], &books[1]], steady.then_some(&calmer), solved.as_ref(), scramble, control, begin, None, &on, &game);
                let h = HABIT.load(Relaxed);
                p.line = format!("{} net {g} lines {n} steady {} set odds{}{}{}{}{}{}{} habit{}.{}", p.line, if steady { "both" } else { "-" }, ODDS.load(Relaxed), if REACH.load(Relaxed) { "+reach" } else { "" }, if WHOLE.load(Relaxed) { "+whole" } else { "" }, if DODGE.load(Relaxed) { "+dodge" } else { "" }, if INTO.load(Relaxed) { "+into" } else { "" }, ["", "+likeliest", "+sums"][SUMS.load(Relaxed) as usize], match MIX.load(Relaxed) { 0 => String::new(), m => format!("+mix{m}{}", match MIX_READ.load(Relaxed) { 1000 => String::new(), r => format!("read{r}") }) }, h >> 4, h & 15);
                p.line += &against_line;
                p.line += &begun;
                if let Some((seat, lines)) = against {
                    p.line += &format!(" rival live {seat} {lines}");
                }
                if lived > 0 { p.line += &format!(" went on at {lived}"); }
                // the game's last trees go, then the readings of all networks but the newest (0.5 GB a network over four threads)
                pv_forget();
                victris_engine::pvsearch::forget_reads();
                if games.is_some() {
                    println!("{}", p.line);
                }
                waiting.lock().unwrap().entry(g).or_insert_with(|| (Instant::now(), Vec::new())).1.push(p);
                under.lock().unwrap().remove(&id);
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

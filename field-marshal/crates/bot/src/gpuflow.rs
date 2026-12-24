//! The learned search with everything but its tree on the GPU (`Playbook::tree_pv_flow`, crate
//! `victris-gpusearch`): one processor core goes down the tree, the GPU plays the turns, reads the
//! network of `Playbook::tree_pv_gpu_dir` and lists the turns that follow.
//!
//! The tree lies in a store as large as the playbook asks for, which every map and every match of the
//! process shares: the tree in it is known by its stamp, and whoever kept that stamp may go on from it.
//! The store opens on a thread of its own at the first decision. Until then, when another search has
//! it, on a map without a network, under rules other than the shipped ones, and for a while after the
//! GPU fell silent, there is no `seat`, and the bot searches as it does without the setting.

use crate::gpu::{lock, Rest};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};
use victris_engine::mixturn::{self, How, Mixed};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::cores::{self, Cores, Nets};
use victris_gpusearch::flow::{open, open_beside, Chip, Flow, FlowHow, Lead, Lost, Not, Slow, SLOTS};
use victris_gpusearch::turns::{Sharing, Turns};
use victris_gpusearch::many::{self, Guess, Many};
use victris_gpusearch::tops::TopsHow;
use victris_gpusearch::{rank, Tables};

/// Stores to open for a folder, one for each search whose tree is to be kept from tick to tick. The
/// live bot plays one match at a time and needs one; the arena, with both seats in one process, two.
pub static STORES: AtomicUsize = AtomicUsize::new(1);
/// For tests and for games on other machines: this processor does the GPU's part.
pub static STAND_IN: AtomicBool = AtomicBool::new(false);
/// For tests: the GPU has fallen silent.
pub static SILENT: AtomicBool = AtomicBool::new(false);

/// What the process's searches here did: searches that found something, the ones that went on from a
/// kept tree, lines run in them, lines run while waiting for the next tick, times the GPU fell silent,
/// batches, and those of them handed over while the search held back for others (`Ways::sharing`).
pub static COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
fn count(what: usize, n: u32) {
    COUNTS[what].fetch_add(n as u64, Relaxed);
}

/// The file in which the machine's bots say who is on the clock (`Playbook::tree_pv_flow_turns`): one for the
/// process, the first that is asked for. None, with a line in the log: it cannot be had, and nobody holds back.
pub fn turns(path: &str) -> Option<&'static Turns> {
    static TURNS: OnceLock<Option<Turns>> = OnceLock::new();
    TURNS.get_or_init(|| Turns::open(path.as_ref()).map_err(|e| eprintln!("gpu search: {path}, where the bots say who is on the clock: {e}")).ok()).as_ref()
}

/// The search is on the clock for as long as this lives.
struct OnClock(Option<Sharing>);
impl Drop for OnClock {
    fn drop(&mut self) {
        if let Some(s) = self.0 {
            s.turns.off();
        }
    }
}

/// Most positions of a batch; about 600 come together at a thousand lines waiting.
const BATCH: usize = 1024;
/// Most lines a search may have waiting (`tree_pv_flow_waiting`).
pub const MOST: u32 = 2048;
/// Lines from which a tree cut short by a silence is worth more than a new search in a tenth of a second.
const ENOUGH: u32 = 1000;
const SHORT: Duration = Duration::from_millis(100);
/// A slice of the wait for a tick takes 1 to 2 ms: one that is not over after so long is held up by another program.
const A_WHILE: Duration = Duration::from_millis(20);
/// How long a search waits for a store that another one has.
const BUSY: Duration = Duration::from_millis(10);

/// How a playbook wants it (`tree_pv_flow_nodes` and the settings after it). The first search with a
/// folder says how its stores are opened: `nodes`, `side`, `known` and `armed` count from then on for all of
/// them, and where it did not `join` none does.
#[derive(Clone, Copy, Debug)]
pub struct Ways {
    pub nodes: u32,
    pub waiting: u32,
    pub side: bool,
    pub out: u32,
    pub least: f32,
    pub ahead: u32,
    pub join: u32,
    pub known: u32,
    /// `FlowHow::together` and `heavy`
    pub together: u32,
    pub heavy: u32,
    /// `FlowHow::armed`, which counts from the first search on like `nodes`
    pub armed: u32,
    /// `Flow::pulling`
    pub pull: f32,
    /// the Neural Engine runs its network (`flow::open_beside`), from the first search on like `nodes`
    pub engine: bool,
    /// how far the search and the Neural Engine's two threads leave the fast cores to the machine's other bots
    pub spare: rank::Leaves,
    /// for the Neural Engine's batches: so many threads that do the GPU's part of them, and how far they leave the fast cores to others (`cores::open`); 0: the GPU
    /// does it. Like `nodes` from the first search on
    pub cores: u32,
    pub cores_spare: rank::Leaves,
    /// so many lines at most from one turn to the next, those in the wait for the next tick too; 0: as many as the time allows
    pub most: u32,
    /// `Flow::weighing`
    pub weigh: u32,
    /// so many whole trees side by side (`victris_gpusearch::many`), from the first search on like `nodes`, and all of the settings
    /// above but `most` count for each. With `engine` the last one has the Neural Engine and the others the GPU.
    pub trees: u32,
    /// `Flow::fewest`
    pub fewest: u32,
    /// how far apart the trees pull (`many::pulls`)
    pub trees_apart: f32,
    /// so many times in a search they tell each other what they know near the root (`Many::telling`), from the first search on like `nodes`; 0: never
    pub trees_tell: u32,
    /// how it holds back for the machine's other bots; None: not at all
    pub sharing: Option<Sharing>,
}

/// A search and its tree, or several.
enum Tree {
    Flow(Flow<Box<dyn Chip + Send>>),
    Many(Many<Box<dyn Chip + Send>>),
}
/// The same of both.
macro_rules! any {
    ($tree:expr, $t:ident => $what:expr) => {
        match $tree {
            Tree::Flow($t) => $what,
            Tree::Many($t) => $what,
        }
    };
}
impl Tree {
    fn stay_ready(&mut self) {
        match self {
            Tree::Flow(f) => f.chip.stay_ready(),
            Tree::Many(m) => m.stay_ready(),
        }
    }
    /// For a search that wants it like this. False: it is lost, and not of use again yet.
    fn like(&mut self, ways: Ways) -> bool {
        if let Tree::Many(m) = self {
            m.leaves = ways.spare;
        }
        let pulls = many::pulls(match self { Tree::Many(m) => m.trees.len(), _ => 1 }, ways.trees_apart);
        let flows = match self {
            Tree::Flow(f) => std::slice::from_mut(f),
            Tree::Many(m) => &mut m.trees,
        };
        for (f, pull) in flows.iter_mut().zip(pulls) {
            f.least = ways.least;
            f.fewest = ways.fewest;
            f.ahead_of(ways.ahead);
            f.under_way(ways.waiting);
            f.together(ways.together, ways.heavy);
            f.joining(ways.join);
            f.pulling(ways.pull * pull);
            f.weighing(ways.weigh);
        }
        !self.lost() || any!(self, t => t.recover())
    }
    fn lost(&self) -> bool {
        any!(self, t => t.lost())
    }
    /// Whether what it says of the root can be true: a turn is never chosen by a tree that says no.
    fn sound(&mut self) -> bool {
        any!(self, t => t.sound())
    }
    fn sharing(&mut self, how: Option<Sharing>) {
        match self {
            Tree::Flow(f) => f.sharing = how,
            Tree::Many(m) => m.trees.iter_mut().for_each(|f| f.sharing = how),
        }
    }
    /// The next `advance_to` is for a move that has to end by then.
    fn due(&mut self, by: Option<Instant>) {
        match self {
            Tree::Flow(f) => f.due(by),
            Tree::Many(m) => m.due(by),
        }
    }
    fn pair(&mut self, i: usize, j: usize) -> (f32, u32) {
        match self {
            Tree::Flow(f) => f.pair(i, j),
            Tree::Many(m) => m.pair(i, j),
        }
    }
    fn fill_pairs(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>, out: usize) -> Result<u32, Lost> {
        match self {
            Tree::Flow(f) => f.fill_pairs(pairs, floor, lines, until, out),
            Tree::Many(m) => m.fill_pairs(pairs, floor, lines, until, out),
        }
    }
    /// batches so far, and those handed over while it held back
    fn did(&self) -> (u64, u64) {
        match self {
            Tree::Flow(f) => (f.batches as u64, f.held as u64),
            Tree::Many(m) => (m.batches, m.held),
        }
    }
    fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, by: Option<Instant>) -> Result<(), Not> {
        any!(self, t => t.plant_by(map, s, cfg, by))
    }
    fn advance_to(&mut self, e: &Engine, old: &State, now: &State, cfg: &PvConfig) -> bool {
        any!(self, t => t.advance_to(e, old, now, cfg))
    }
    fn aim(&mut self, s: &State, cfg: &PvConfig) {
        any!(self, t => t.aim(s, cfg))
    }
    fn run(&mut self, lines: u32, until: Option<Instant>, out: usize, lead: &Lead) -> Result<u32, Lost> {
        match self {
            Tree::Flow(f) => f.run(lines, until, out, Some(lead)),
            Tree::Many(m) => m.run(lines, until, out, lead),
        }
    }
    fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, out: usize) -> Result<Option<u32>, Lost> {
        any!(self, t => t.ponder(me, ours, lines, until, out))
    }
    fn visits(&mut self) -> u32 {
        any!(self, t => t.visits())
    }
    fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        any!(self, t => t.root())
    }
    fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] {
        any!(self, t => t.earned(cfg))
    }
    fn value(&mut self) -> f32 {
        any!(self, t => t.value())
    }
}

struct Store {
    tree: Tree,
    /// the tree it holds
    stamp: u64,
    /// the lines since the last turn's search began (`Ways::most`)
    spent: u32,
}

struct Folder {
    /// the maps by the numbers the stores know them by: name and `rules_of`
    maps: Vec<(String, String)>,
    stores: Vec<Mutex<Store>>,
    rest: Rest,
}

impl Folder {
    fn stalled(&self, what: &str) {
        count(4, 1);
        self.rest.stalled(&format!("{what} (whole search)"), true);
    }
}

/// Everything of a match that the kernels' tables are made from.
fn rules_of(e: &Engine) -> String {
    let m = &e.map;
    let walls: String = (0..m.w * m.h).map(|i| if m.is_wall([i % m.w, i / m.w]) { '#' } else { '.' }).collect();
    format!("{:?} {}x{} {walls} {:?} {:?}", e.rules, m.w, m.h, m.pads, m.center)
}

/// A folder's stores; the first call starts opening them and returns at once.
fn folder(dir: &str, ways: Ways) -> &'static OnceLock<Folder> {
    static FOLDERS: OnceLock<Mutex<HashMap<String, &'static OnceLock<Folder>>>> = OnceLock::new();
    let mut all = lock(FOLDERS.get_or_init(|| Mutex::new(HashMap::new())));
    if let Some(f) = all.get(dir) {
        return f;
    }
    let f: &'static OnceLock<Folder> = Box::leak(Box::new(OnceLock::new()));
    all.insert(dir.to_string(), f);
    let dir = dir.to_string();
    std::thread::spawn(move || {
        let t = Instant::now();
        let opened = open_all(&dir, ways);
        match &opened {
            Ok(f) => eprintln!("gpu search: {} ready, {} positions, {} ms", f.maps.iter().map(|m| m.0.as_str()).collect::<Vec<_>>().join(", "), ways.nodes, t.elapsed().as_millis()),
            Err(why) => eprintln!("gpu search: {dir} not used: {why}"),
        }
        let _ = f.set(opened.unwrap_or(Folder { maps: Vec::new(), stores: Vec::new(), rest: Rest::default() }));
        // Between matches nothing is asked of the GPU, and its memory would have to be made ready again
        // at the first turn of the next one.
        let Some(f) = f.get().filter(|f| !f.stores.is_empty() && !STAND_IN.load(Relaxed)) else { return };
        loop {
            std::thread::sleep(Duration::from_millis(500));
            for s in &f.stores {
                if let Ok(mut s) = s.try_lock() {
                    s.tree.stay_ready();
                }
            }
        }
    });
    f
}

fn open_all(dir: &str, ways: Ways) -> Result<Folder, String> {
    let mut files: Vec<_> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    // (the networks stay for as long as the process does, like the stores)
    let mut maps: Vec<(&'static PvNet, Engine)> = Vec::new();
    for path in files {
        let map = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        match PvNet::load(&path) {
            Some(net) if net.map == map && victris_engine::shipped::MAP_NAMES.contains(&map.as_str()) => maps.push((Box::leak(Box::new(net.widened())), Engine::shipped(&map))),
            _ => eprintln!("gpu search: {} is not a network of a map this release knows", path.display()),
        }
    }
    let how = FlowHow { most: MOST, join: ways.join, known: ways.known, armed: ways.armed, ..FlowHow::with_room(ways.nodes) };
    let parts = maps.iter().map(|(net, e)| Ok((*net, Tables::new(e, true)?))).collect::<Result<Vec<_>, String>>()?;
    let mut stores = Vec::new();
    for _ in 0..STORES.load(Relaxed).max(1) {
        let parts = parts.clone();
        // (`engine`: with the Neural Engine)
        let chip = |engine: bool| -> Result<Box<dyn Chip + Send>, String> {
            let alone = ways.cores > 0 && engine;
            let parts = parts.clone();
            Ok(if STAND_IN.load(Relaxed) && alone {
                let nets = Nets::new(parts.iter().map(|p| p.0), 128);
                Box::new(Cores::new(parts, &how, 128, Box::new(nets), ways.cores as usize, ways.cores_spare)?.silent_while(&SILENT))
            } else if STAND_IN.load(Relaxed) {
                let mut slow = Slow::new(parts, &how, 128, 2);
                slow.silent = Some(&SILENT);
                slow.early = engine;
                Box::new(slow)
            } else if engine {
                let by_cores = if alone { cores::open(parts.clone(), &how, dir.as_ref(), ways.cores as usize, ways.cores_spare, &SILENT) } else { Err(String::new()) };
                match by_cores {
                    Ok(c) => {
                        eprintln!("gpu search: {} threads on the slow cores make the batches, and the Neural Engine runs the network", ways.cores);
                        Box::new(c)
                    }
                    Err(why) => {
                        if alone { eprintln!("gpu search: {why}: the GPU makes the batches, not the slow cores"); }
                        rank::spare_helpers(ways.spare);
                        open_beside(parts, &how, BATCH, dir.as_ref(), &SILENT)?
                    }
                }
            } else {
                open(parts, &how, BATCH, ways.side, &SILENT)?
            })
        };
        let (engine, trees) = (ways.engine, ways.trees.max(1) as usize);
        let tree = if trees > 1 {
            // (with the Neural Engine for the last one)
            let flows = (0..trees).map(|k| Ok(Flow::new(chip(engine && k + 1 == trees)?, &how))).collect::<Result<Vec<_>, String>>()?;
            eprintln!("gpu search: {trees} trees side by side");
            let mut many = Many::new(flows);
            many.telling((ways.trees_tell > 0).then(|| TopsHow { times: ways.trees_tell, ..TopsHow::default() }));
            Tree::Many(many)
        } else {
            Tree::Flow(Flow::new(chip(engine)?, &how))
        };
        stores.push(Mutex::new(Store { tree, stamp: 0, spent: 0 }));
    }
    Ok(Folder { maps: maps.iter().map(|(net, e)| (net.map.clone(), rules_of(e))).collect(), stores, rest: Rest::default() })
}

/// Starts opening a folder's stores if that has not begun.
pub fn warm(dir: &str, ways: Ways) {
    if !dir.is_empty() {
        folder(dir, ways);
    }
}

/// Waits until a folder's stores are open (for tests and the offline arena); how many maps they know.
pub fn wait(dir: &str, ways: Ways) -> usize {
    folder(dir, ways).wait().maps.len()
}

/// A store in use by one search.
pub struct Seat {
    folder: &'static Folder,
    store: MutexGuard<'static, Store>,
    map: usize,
    kept: bool,
    out: usize,
    /// when the move ends that the search is only a part of: a new tree is not waited for much longer
    pub by: Option<Instant>,
    /// how much hangs on the move, for `Ways::sharing`
    pub weight: u16,
    sharing: Option<Sharing>,
    /// `Ways::spare`
    spare: rank::Leaves,
    /// `Ways::most`, and whether this one has not searched yet: a turn's first search begins to count anew
    most: u32,
    fresh: bool,
}

/// What a search found at its root.
pub struct Found {
    /// each fighter's turns with their lines and mean result, and with the lines each one earned
    /// (`pvsearch::Search::root`, `root_earned`)
    pub root: [Vec<(RawTurn, u32, f32)>; 2],
    pub earned: [Vec<(RawTurn, f32)>; 2],
    /// for fighter 0
    pub value: f32,
    /// how to draw the turn, where it was asked for
    pub mixed: Option<Mixed>,
    /// lines run, and lines the kept tree had already
    pub lines: u32,
    pub reused: u32,
    /// where the tree can be found again; None: the GPU fell silent on the way, and it cannot. (Answers
    /// that are only late at the end are waited for before the tree goes on.)
    pub stamp: Option<u64>,
}

/// The last choice as a game (`mixturn`): fighter `me`'s, with this share of the search's lines, or so long at its end, for the pairs of turns.
#[derive(Clone, Copy, Debug)]
pub struct Mix {
    pub me: usize,
    pub how: How,
    pub share: f64,
    pub back: Duration,
}

/// The tree as `mixturn` asks it, with so many batches out at once.
struct Under<'a> {
    tree: &'a mut Tree,
    out: usize,
}
impl mixturn::Pairs for Under<'_> {
    type Lost = Lost;
    fn fill(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>) -> Result<u32, Lost> { self.tree.fill_pairs(pairs, floor, lines, until, self.out) }
    fn pair(&mut self, i: usize, j: usize) -> (f32, u32) { self.tree.pair(i, j) }
}

/// Why a search found nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {
    /// the GPU fell silent
    Silent,
    /// the move's time (`Seat::by`) was up before there was a tree
    Late,
    /// the kernels do not cover this position
    NotCovered,
}

/// A store for a search in `e`: the one with the tree `kept` when it is still there, else any free one.
pub fn seat(dir: &str, ways: Ways, e: &Engine, kept: Option<u64>) -> Option<Seat> {
    if dir.is_empty() {
        return None;
    }
    let folder = folder(dir, ways).get()?;
    if folder.rest.on() {
        return None;
    }
    let map = folder.maps.iter().position(|m| m.0 == e.map.name)?;
    if folder.maps[map].1 != rules_of(e) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            eprintln!("gpu search: {} is not played by the shipped rules: not used", e.map.name);
        }
        return None;
    }
    let mut free: Option<MutexGuard<'static, Store>> = None;
    let asked = Instant::now();
    // (what keeps the memory at hand between searches has a store for a moment, twice a second)
    while free.is_none() && !folder.stores.is_empty() {
        for s in &folder.stores {
            let store = match s.try_lock() {
                Ok(g) => g,
                // (a panic in a search leaves lines under way; the next one plants anew, which forgets them)
                Err(TryLockError::Poisoned(p)) => p.into_inner(),
                Err(TryLockError::WouldBlock) => continue,
            };
            if kept == Some(store.stamp) {
                return ready(Seat { folder, store, map, kept: true, out: 0, by: None, weight: 0, sharing: None, spare: 0, most: 0, fresh: true }, ways);
            }
            // (of two free ones the tree that was left alone the longest goes)
            if free.as_ref().is_none_or(|f| store.stamp < f.stamp) {
                free = Some(store);
            }
        }
        if free.is_none() {
            if asked.elapsed() > BUSY {
                return None;
            }
            std::thread::sleep(Duration::from_micros(50));
        }
    }
    ready(Seat { folder, store: free?, map, kept: false, out: 0, by: None, weight: 0, sharing: None, spare: 0, most: 0, fresh: true }, ways)
}

/// After a silence the store is of use again once the GPU has ended all it was given, and empty then.
fn ready(mut seat: Seat, ways: Ways) -> Option<Seat> {
    seat.out = ways.out.clamp(1, SLOTS as u32) as usize;
    seat.sharing = ways.sharing;
    seat.spare = ways.spare;
    seat.most = ways.most;
    seat.kept &= !seat.store.tree.lost();
    seat.store.tree.like(ways).then_some(seat)
}

impl Seat {
    /// `lines`, or what `Ways::most` leaves of them.
    fn within(&self, lines: u32) -> u32 { if self.most == 0 { lines } else { lines.min(self.most.saturating_sub(self.store.spent)) } }
    fn stamped(&mut self) -> u64 {
        static STAMPS: AtomicU64 = AtomicU64::new(1);
        self.store.stamp = STAMPS.fetch_add(1, Relaxed);
        self.store.stamp
    }

    /// Searches `s`: `lines` lines, or until `until`. `from`: the root of the kept tree, which goes on
    /// from there when the game went into it. `begins`: a fighter, and who is told that fighter's turns with the lines they have already
    /// before the first new one. With `Nothing` the search without the setting is next.
    /// `net`: the network for the processor, for `PvConfig::odds`. `mix`: a share of it all goes to the final choice.
    #[allow(clippy::too_many_arguments)]
    pub fn search(&mut self, e: &Engine, net: Option<&PvNet>, s: &State, cfg: &PvConfig, from: Option<&State>, lines: u32, until: Option<Instant>, begins: Option<(usize, &dyn Fn(&[(RawTurn, u32, f32)]))>, mix: Option<Mix>) -> Result<Found, Nothing> {
        let _spare = rank::spare_until(self.spare, until);
        if std::mem::take(&mut self.fresh) { self.store.spent = 0; }
        let all = self.within(lines).max(1);
        let pairs = match mix { None => 0, Some(_) if all == u32::MAX => u32::MAX, Some(m) => (all as f64 * m.share).round() as u32 };
        let lines = if all == u32::MAX { all } else { all.saturating_sub(pairs).max(1) };
        let stop = until.zip(mix).map(|(u, m)| u - m.back).or(until);
        let (map, kept, out) = (self.map, self.kept, self.out);
        let stamp = self.stamped();
        let clock = OnClock(self.sharing.map(|s| Sharing { weight: Some(self.weight), ..s }));
        if let Some(s) = clock.0 {
            s.turns.on_clock(self.weight, until.unwrap_or_else(|| Instant::now() + Duration::from_secs(1)));
        }
        let tree = &mut self.store.tree;
        tree.sharing(clock.0);
        let reused;
        tree.due(until);
        if from.is_some_and(|old| kept && tree.advance_to(e, old, s, cfg)) {
            tree.aim(s, cfg);
            reused = tree.visits();
        } else {
            match tree.plant_by(map, s, cfg, self.by) {
                // (of two halves the core's goes on where only that one had been)
                Ok(()) => reused = if kept { tree.visits() } else { 0 },
                Err(Not::Late) => return Err(Nothing::Late),
                Err(Not::Lost) => {
                    self.folder.stalled(&e.map.name);
                    return Err(Nothing::Silent);
                }
                Err(Not::Covered(why)) => {
                    eprintln!("gpu search: tick {} on {}: {why}", s.tick, e.map.name);
                    return Err(Nothing::NotCovered);
                }
            }
        }
        if let Some((me, tell)) = begins {
            tell(&if reused > 0 { std::mem::take(&mut tree.root()[me]) } else { Vec::new() });
        }
        let (before, was) = (tree.visits(), tree.did());
        let mut whole = tree.run(lines, stop, out, &Lead { e, cfg, root: s, net }).is_ok();
        // (what the search says of the root is what it says before the lines for the pairs, which go where they are sent)
        let (mut said, mut mixed) = (None, None);
        if let (true, Some(m)) = (whole, mix) {
            let root = tree.root();
            let earned = tree.earned(cfg);
            let value = tree.value();
            match mixturn::choose(e, s, &root, m.me, &m.how, &mut Under { tree: &mut *tree, out }, pairs, until) {
                Ok(m) => mixed = m,
                Err(Lost) => whole = false,
            }
            said = Some((root, earned, value));
        }
        drop(clock);
        count(5, (tree.did().0 - was.0) as u32);
        count(6, (tree.did().1 - was.1) as u32);
        let lines = tree.visits().saturating_sub(before);
        self.store.spent += lines;
        let tree = &mut self.store.tree;
        if !whole {
            self.folder.stalled(&e.map.name);
            // With enough of the time left another search starts afresh; with little left the tree
            // as it stands is worth more (the lines still out count with their turns' averages).
            if !tree.sound() || tree.visits() < ENOUGH || until.is_none_or(|u| Instant::now() + SHORT < u) {
                return Err(Nothing::Silent);
            }
        }
        count(0, 1);
        count(1, (reused > 0) as u32);
        count(2, lines);
        let (root, earned, value) = said.unwrap_or_else(|| (tree.root(), tree.earned(cfg), tree.value()));
        Ok(Found { root, earned, value, mixed, lines, reused, stamp: whole.then_some(stamp) })
    }

    /// How many trees search side by side.
    pub fn trees(&self) -> usize { match &self.store.tree { Tree::Many(m) => m.trees.len(), _ => 1 } }

    /// Searches several guesses at the root, dealt out to the trees (`Many::guesses`): `lines` lines together, or until `until`. None for one that there was no time
    /// for. The trees are not to be gone on from. With `Nothing` nothing was found at all.
    pub fn guesses(&mut self, e: &Engine, net: Option<&PvNet>, of: &[Guess], lines: u32, until: Option<Instant>) -> Result<Vec<Option<(Found, [Instant; 3])>>, Nothing> {
        let _spare = rank::spare_until(self.spare, until);
        if std::mem::take(&mut self.fresh) { self.store.spent = 0; }
        let lines = self.within(lines).max(1);
        let (map, out) = (self.map, self.out);
        let stamp = self.stamped();
        let clock = OnClock(self.sharing.map(|s| Sharing { weight: Some(self.weight), ..s }));
        if let Some(s) = clock.0 {
            s.turns.on_clock(self.weight, until.unwrap_or_else(|| Instant::now() + Duration::from_secs(1)));
        }
        let tree = &mut self.store.tree;
        tree.sharing(clock.0);
        let was = tree.did();
        let Tree::Many(m) = tree else { return Err(Nothing::NotCovered) };
        let said = m.guesses(map, e, net, of, lines, until, out);
        drop(clock);
        let tree = &self.store.tree;
        count(5, (tree.did().0 - was.0) as u32);
        count(6, (tree.did().1 - was.1) as u32);
        let done: u32 = said.iter().flatten().map(|s| s.lines).sum();
        self.store.spent += done;
        if done == 0 {
            if until.is_some_and(|u| Instant::now() + Duration::from_millis(5) > u) { return Err(Nothing::Late); }
            self.folder.stalled(&e.map.name);
            return Err(Nothing::Silent);
        }
        count(0, said.iter().flatten().count() as u32);
        count(2, done);
        Ok(said.into_iter().map(|s| s.map(|s| (Found { root: s.root, earned: s.earned, value: s.value, mixed: None, lines: s.lines, reused: 0, stamp: Some(stamp) }, s.times))).collect())
    }

    /// More lines in the kept tree, all of them beginning with turn `ours` of fighter `me`. Returns how
    /// many, and the other fighter's turns with their lines now; None when the tree is not to be used
    /// any more, or never had that turn.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>) -> Option<(u32, Vec<(RawTurn, u32)>)> {
        if !self.kept {
            return None;
        }
        let lines = self.within(lines);
        if lines == 0 { return Some((0, self.store.tree.root()[1 - me].iter().map(|a| (a.0, a.1)).collect())); }
        // (a word from the ladder may come meanwhile)
        let _spare = rank::spare_until(self.spare, Some(until.unwrap_or_else(|| Instant::now() + A_WHILE)));
        let tree = &mut self.store.tree;
        tree.sharing(self.sharing.map(|s| Sharing { weight: None, ..s }));
        let was = tree.did();
        let more = tree.ponder(me, ours, lines, until, self.out);
        count(5, (tree.did().0 - was.0) as u32);
        count(6, (tree.did().1 - was.1) as u32);
        match more {
            Ok(n) => {
                count(3, n?);
                self.store.spent += n?;
                let tree = &mut self.store.tree;
                Some((n?, tree.root()[1 - me].iter().map(|a| (a.0, a.1)).collect()))
            }
            Err(_) => {
                self.folder.stalled("the wait for a tick");
                None
            }
        }
    }
}

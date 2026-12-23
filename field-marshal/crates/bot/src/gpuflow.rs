//! The learned search with everything but its tree on the GPU (`Playbook::tree_pv_flow`, crate
//! `victris-gpusearch`): one processor core goes down the tree, the GPU plays the turns, reads the
//! network of `Playbook::tree_pv_gpu_dir` and lists the turns that follow. With `Playbook::tree_pv_waves`
//! the GPU goes down the tree as well (`victris_gpusearch::wave`), and the core has little to do but
//! what it takes over from the network.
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
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{Guide, PvConfig};
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{open, open_beside, Chip, Flow, FlowHow, Lead, Lost, Not, Slow, SLOTS};
use victris_gpusearch::turns::{Sharing, Turns};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::wave::{self, Sea, WaveHow, Waves};
use victris_gpusearch::Tables;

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
/// How long a search waits for a store that another one has.
const BUSY: Duration = Duration::from_millis(10);

/// How a playbook wants it (`tree_pv_flow_nodes` and the settings after it). The first search with a
/// folder says how its stores are opened: `nodes`, `side`, `known`, `armed`, `waves` and what belongs to them count from then on for all of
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
    /// lines of a wave at most, 0: not in waves. Of the settings above only `nodes`, `out` and `known` are for a search in waves too.
    pub waves: u32,
    /// what works beside the GPU in it (`wave::open`); with `core` 2 is the Neural Engine for the core's half (`flow::open_beside`), 3 for
    /// both halves
    pub beside: u32,
    /// two waves at once, and the part of the lines so far that a wave may have (`WaveHow::both`, `share`)
    pub both: bool,
    pub share: f32,
    /// with `waves`: the core has a half of the search (`victris_gpusearch::joint`), and all of the settings above count for that. The
    /// waves' tree has room for `wave_nodes` then.
    pub core: bool,
    pub wave_nodes: u32,
    /// how it holds back for the machine's other bots; None: not at all
    pub sharing: Option<Sharing>,
}

/// A search and its tree, of any kind.
#[allow(clippy::large_enum_variant)]
enum Tree {
    Flow(Flow<Box<dyn Chip + Send>>),
    Waves(Waves<Box<dyn Sea + Send>>),
    Joint(Joint<Box<dyn Chip + Send>, Box<dyn Sea + Send>>),
}
/// The same of all.
macro_rules! any {
    ($tree:expr, $t:ident => $what:expr) => {
        match $tree {
            Tree::Flow($t) => $what,
            Tree::Waves($t) => $what,
            Tree::Joint($t) => $what,
        }
    };
}
impl Tree {
    fn stay_ready(&mut self) {
        match self {
            Tree::Flow(f) => f.chip.stay_ready(),
            Tree::Waves(w) => w.sea.stay_ready(),
            Tree::Joint(j) => {
                j.flow.chip.stay_ready();
                j.waves.sea.stay_ready();
            }
        }
    }
    /// For a search that wants it like this. False: it is lost, and not of use again yet.
    fn like(&mut self, ways: Ways) -> bool {
        if let Tree::Flow(f) | Tree::Joint(Joint { flow: f, .. }) = self {
            f.least = if ways.core { 0.0 } else { ways.least };
            f.ahead_of(if ways.core { 0 } else { ways.ahead });
            f.under_way(ways.waiting);
            f.together(ways.together, ways.heavy);
            f.joining(ways.join);
        }
        !self.lost() || any!(self, t => t.recover())
    }
    fn lost(&self) -> bool {
        any!(self, t => t.lost())
    }
    fn sharing(&mut self, how: Option<Sharing>) {
        // (a search in waves goes by the machine's router alone, `victris_gpusearch::share`)
        if let Tree::Flow(f) = self {
            f.sharing = how;
        }
    }
    /// batches or waves so far, and those handed over while it held back
    fn did(&self) -> (u64, u64) {
        match self {
            Tree::Flow(f) => (f.batches as u64, f.held as u64),
            Tree::Waves(w) => (w.waves, 0),
            Tree::Joint(j) => (j.batches + j.waves.waves, 0),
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
            Tree::Waves(w) => w.run(lines, until, out, Some(lead)),
            Tree::Joint(j) => j.run(lines, until, out, lead),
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
    /// The solver at work beside the next search. In two halves the core's half listens to it; a search all in waves hears nothing.
    fn guided_by(&mut self, guide: Option<std::sync::Arc<Guide>>) {
        if let Tree::Flow(f) | Tree::Joint(Joint { flow: f, .. }) = self {
            f.guide = guide;
        }
    }
    /// What it left standing of the turns of `root`, how many of them it was asked about, and which it ruled out that had the most lines
    /// by then (`Found`). (The core's half has its turns in an order of its own.)
    #[allow(clippy::type_complexity)]
    fn ruled(&mut self, root: &[Vec<(RawTurn, u32, f32)>; 2]) -> ([Option<Vec<bool>>; 2], [usize; 2], [Option<usize>; 2]) {
        let (Tree::Flow(f) | Tree::Joint(Joint { flow: f, .. })) = self else { return Default::default() };
        let theirs = f.root();
        let (mut settled, mut asked, mut turned): ([Option<Vec<bool>>; 2], _, _) = ([None, None], [0; 2], [None; 2]);
        for x in 0..2 {
            let place = |t: &RawTurn| theirs[x].iter().position(|a| a.0 == *t);
            let (stand, known) = (f.settled(x), f.asked(x));
            settled[x] = stand.map(|l| root[x].iter().map(|a| place(&a.0).is_none_or(|i| l.get(i) != Some(&false))).collect());
            // (up to the first one it was not asked about)
            asked[x] = root[x].iter().take_while(|a| place(&a.0).is_some_and(|i| i < known)).count();
            turned[x] = f.turned(x).and_then(|i| root[x].iter().position(|a| a.0 == theirs[x][i].0));
        }
        (settled, asked, turned)
    }
}

struct Store {
    tree: Tree,
    /// the tree it holds
    stamp: u64,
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
    // (a wave needs room for all its lines, whatever they come to)
    let known = if ways.known == 0 { 1 << 20 } else { ways.known.max(1 << 17) };
    let wide = WaveHow { width: ways.waves.clamp(1, wave::WIDEST as u32), ring: known, known, both: ways.both, share: ways.share, ..WaveHow::with_room(if ways.core { ways.wave_nodes } else { ways.nodes }.max(100_000)) };
    // (with both halves the Neural Engine has the core's boards, and the waves' only with 3)
    let nine = ways.waves > 0 && ways.core && ways.beside > 1;
    let beside = if nine { if ways.beside > 2 { 2 } else { 0 } } else { ways.beside };
    let mut stores = Vec::new();
    for _ in 0..STORES.load(Relaxed).max(1) {
        let parts = parts.clone();
        let sea = if ways.waves > 0 {
            let sea: Box<dyn Sea + Send> = if STAND_IN.load(Relaxed) {
                let mut slow = wave::Slow::new(parts.clone(), &wide);
                slow.silent = Some(&SILENT);
                slow.engine = (beside > 1).then_some((1, 3));
                Box::new(slow)
            } else {
                wave::open(parts.clone(), &wide, beside, dir.as_ref())?
            };
            let waves = Waves::new(sea, &wide);
            if !ways.core {
                stores.push(Mutex::new(Store { tree: Tree::Waves(waves), stamp: 0 }));
                continue;
            }
            Some(waves)
        } else {
            None
        };
        let chip: Box<dyn Chip + Send> = if STAND_IN.load(Relaxed) {
            let mut slow = Slow::new(parts, &how, 128, 2);
            slow.silent = Some(&SILENT);
            Box::new(slow)
        } else if nine {
            open_beside(parts, &how, BATCH, dir.as_ref(), &SILENT)?
        } else {
            open(parts, &how, BATCH, ways.side, &SILENT)?
        };
        let flow = Flow::new(chip, &how);
        let tree = match sea {
            Some(waves) => Tree::Joint(Joint::new(flow, waves, JointHow { out: if nine { 4 } else { 2 }, ..JointHow::default() })),
            None => Tree::Flow(flow),
        };
        stores.push(Mutex::new(Store { tree, stamp: 0 }));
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
    /// a solver at work beside the next search (`guide`)
    pub guide: Option<std::sync::Arc<Guide>>,
    sharing: Option<Sharing>,
}

/// What a search found at its root.
pub struct Found {
    /// each fighter's turns with their lines and mean result, and with the lines each one earned
    /// (`pvsearch::Search::root`, `root_earned`)
    pub root: [Vec<(RawTurn, u32, f32)>; 2],
    pub earned: [Vec<(RawTurn, f32)>; 2],
    /// the turns a solver beside the search has left standing, in the same order (`Flow::settled`)
    pub settled: [Option<Vec<bool>>; 2],
    /// how many of them, from the list's start, it was asked about
    pub asked: [usize; 2],
    /// whether it ruled out the turn of each that had the most lines by then (`Flow::turned`)
    pub turned: [Option<usize>; 2],
    /// for fighter 0
    pub value: f32,
    /// lines run, and lines the kept tree had already
    pub lines: u32,
    pub reused: u32,
    /// where the tree can be found again; None: the GPU fell silent on the way, and it cannot. (Answers
    /// that are only late at the end are waited for before the tree goes on.)
    pub stamp: Option<u64>,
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
                return ready(Seat { folder, store, map, kept: true, out: 0, by: None, weight: 0, guide: None, sharing: None }, ways);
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
    ready(Seat { folder, store: free?, map, kept: false, out: 0, by: None, weight: 0, guide: None, sharing: None }, ways)
}

/// After a silence the store is of use again once the GPU has ended all it was given, and empty then.
fn ready(mut seat: Seat, ways: Ways) -> Option<Seat> {
    seat.out = ways.out.clamp(1, SLOTS as u32) as usize;
    seat.sharing = ways.sharing;
    seat.kept &= !seat.store.tree.lost();
    seat.store.tree.like(ways).then_some(seat)
}

impl Seat {
    fn stamped(&mut self) -> u64 {
        static STAMPS: AtomicU64 = AtomicU64::new(1);
        self.store.stamp = STAMPS.fetch_add(1, Relaxed);
        self.store.stamp
    }

    /// Searches `s`: `lines` lines, or until `until`. `from`: the root of the kept tree, which goes on
    /// from there when the game went into it. `begins`: a fighter, and who is told that fighter's turns with the lines they have already
    /// before the first new one. With `Nothing` the search without the setting is next.
    pub fn search(&mut self, e: &Engine, s: &State, cfg: &PvConfig, from: Option<&State>, lines: u32, until: Option<Instant>, begins: Option<(usize, &dyn Fn(&[(RawTurn, u32, f32)]))>) -> Result<Found, Nothing> {
        let (map, kept, out) = (self.map, self.kept, self.out);
        let stamp = self.stamped();
        let clock = OnClock(self.sharing.map(|s| Sharing { weight: Some(self.weight), ..s }));
        if let Some(s) = clock.0 {
            s.turns.on_clock(self.weight, until.unwrap_or_else(|| Instant::now() + Duration::from_secs(1)));
        }
        let tree = &mut self.store.tree;
        tree.sharing(clock.0);
        let mut reused = 0;
        if from.is_some_and(|old| kept && tree.advance_to(e, old, s, cfg)) {
            tree.aim(s, cfg);
            reused = tree.visits();
        } else {
            match tree.plant_by(map, s, cfg, self.by) {
                Ok(()) => {}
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
        tree.guided_by(self.guide.take());
        let whole = tree.run(lines, until, out, &Lead { e, cfg, root: s }).is_ok();
        tree.guided_by(None);
        drop(clock);
        count(5, (tree.did().0 - was.0) as u32);
        count(6, (tree.did().1 - was.1) as u32);
        let lines = tree.visits().saturating_sub(before);
        if !whole {
            self.folder.stalled(&e.map.name);
            // With enough of the time left another search starts afresh; with little left the tree
            // as it stands is worth more (the lines still out count with their turns' averages).
            if tree.visits() < ENOUGH || until.is_none_or(|u| Instant::now() + SHORT < u) {
                return Err(Nothing::Silent);
            }
        }
        count(0, 1);
        count(1, (reused > 0) as u32);
        count(2, lines);
        let root = tree.root();
        let (settled, asked, turned) = tree.ruled(&root);
        Ok(Found { settled, asked, turned, root, earned: tree.earned(cfg), value: tree.value(), lines, reused, stamp: whole.then_some(stamp) })
    }

    /// More lines in the kept tree, all of them beginning with turn `ours` of fighter `me`. Returns how
    /// many, and the other fighter's turns with their lines now; None when the tree is not to be used
    /// any more, or never had that turn.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>) -> Option<(u32, Vec<(RawTurn, u32)>)> {
        if !self.kept {
            return None;
        }
        let tree = &mut self.store.tree;
        tree.sharing(self.sharing.map(|s| Sharing { weight: None, ..s }));
        let was = tree.did();
        let more = tree.ponder(me, ours, lines, until, self.out);
        count(5, (tree.did().0 - was.0) as u32);
        count(6, (tree.did().1 - was.1) as u32);
        match more {
            Ok(n) => {
                count(3, n?);
                Some((n?, tree.root()[1 - me].iter().map(|a| (a.0, a.1)).collect()))
            }
            Err(_) => {
                self.folder.stalled("the wait for a tick");
                None
            }
        }
    }
}

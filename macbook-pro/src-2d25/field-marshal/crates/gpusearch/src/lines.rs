//! The search's loop on the processor (`lines.h`): a tree of positions (`Tree`), and one of them with a chip that works out its new positions (`Lines`, `flow::Chip`).
//! It takes the place of `flow::Flow`, and picks the same lines as that does with `together` 8, `heavy` 128 and no guesses ahead.

use crate::flow::{Chip, GAsk, GGot, Lead, Lost, Not, PATIENT, SLOTS};
use crate::tree::{GAct, NONE};
use crate::{GAims, GPos};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use victris_engine::pvsearch::{aims_of, hold_root, lead_turns, widen, Act, Onward, PvConfig};
use victris_engine::{Engine, RawTurn, State};

/// Most positions that stay when the store is moved together: about 10 ms of work.
const KEEP: u32 = 125_000;
/// How long after its time a search still waits for the answers it asked for. After that it ends without them, and the next one waits for them.
const GRACE: Duration = Duration::from_millis(5);
/// Turns a root's list has room for.
const ROOT_ROOM: usize = 255;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// how strongly the network's shares pull lines before results come in
    pub pull: f32,
    /// how much less than its position a turn is worth before a line took it
    pub unseen: f32,
    /// lines waiting for an answer at once, at most. 1: one line after the other, as `pvsearch`
    pub waiting: u32,
    /// room for positions, and for the turns on their lists
    pub positions: u32,
    pub turns: u32,
}
impl Rules {
    pub fn new(cfg: &PvConfig, waiting: u32, positions: u32, turns: u32) -> Rules {
        Rules { pull: cfg.c, unseen: cfg.fpu, waiting, positions, turns }
    }
}

/// What a search did since its tree was planted: lines, those that had their result at once, walks (a line may be sent down more
/// than once), stops at a full position, positions asked for, the longest line, positions that did not fit.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub lines: u32,
    pub at_once: u32,
    pub walks: u32,
    pub stopped: u32,
    pub asked: u32,
    pub deep: u32,
    pub bad: u32,
}

extern "C" {
    fn gs_lines(rules: *const Rules, pos: *mut GPos, lists: *mut GAct) -> *mut c_void;
    fn gs_lines_close(t: *mut c_void);
    fn gs_lines_plant(t: *mut c_void);
    fn gs_lines_walk(t: *mut c_void, many: i32) -> i32;
    fn gs_lines_finish(t: *mut c_void);
    fn gs_lines_unstop(t: *mut c_void);
    fn gs_lines_goal(t: *mut c_void, goal: u32);
    fn gs_lines_wanted(t: *const c_void) -> u32;
    fn gs_lines_batch(t: *mut c_void, out: *mut GAsk, most: u32) -> u32;
    fn gs_lines_settle(t: *mut c_void, asks: *const GAsk, got: *const GGot, n: u32, values: bool, lists: bool);
    fn gs_lines_full(t: *const c_void) -> bool;
    fn gs_lines_told(t: *const c_void, out: *mut Told, positions: *mut u32, waiting: *mut u32);
    fn gs_lines_root(t: *const c_void) -> u32;
    fn gs_lines_advance(t: *mut c_void, i: u32, j: u32) -> bool;
    fn gs_lines_keep(t: *mut c_void, most: u32, x: i32, turn: u32, ends: *mut [u32; SLOTS]) -> bool;
    fn gs_lines_room(t: *const c_void) -> u32;
    fn gs_lines_root_list(t: *const c_void, x: u32, out: *mut GAct) -> u32;
    fn gs_lines_set_root_list(t: *mut c_void, x: u32, list: *const GAct, len: u32);
    fn gs_lines_price(t: *mut c_void, x: u32, price: *const f32, n: u32);
    fn gs_lines_begin(t: *mut c_void);
    fn gs_lines_begin_with(t: *mut c_void, x: u32, turn: u32);
    fn gs_lines_begin_pairs(t: *mut c_void, pairs: *const u32, n: u32, floor: u32);
    fn gs_lines_child(t: *const c_void, i: u32, j: u32) -> u32;
    fn gs_lines_at(t: *const c_void, id: u32, n: *mut u32, w: *mut f32, v: *mut f32, result: *mut u32);
}

/// A position of the tree: lines that went on from it, their results for fighter 0 added up, its value, and how the game ended there
/// (`GPos::result`, 0: it goes on).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub n: u32,
    pub w: f32,
    pub v: f32,
    pub result: u32,
}

/// A search tree: which positions it wants next, what their answers do to it, and the root's turns. It knows nothing of who works the positions out,
/// so that many trees can share a chip. Its positions and lists of turns lie where `new` was told, and the numbers of both count from there.
pub struct Tree {
    t: *mut c_void,
    pub rules: Rules,
    /// lines at the root when shots ahead of a moving target were last looked for, and what that found
    led: u32,
    onward: Onward,
}
// (the tree is nobody else's, and nothing in it goes by the thread)
unsafe impl Send for Tree {}
impl Drop for Tree {
    fn drop(&mut self) { unsafe { gs_lines_close(self.t) } }
}
impl Tree {
    /// # Safety
    /// `positions` and `turns` lead to room for as many as `rules` says, for as long as the tree lives.
    pub unsafe fn new(rules: &Rules, positions: *mut GPos, turns: *mut GAct) -> Tree {
        let t = unsafe { gs_lines(rules, positions, turns) };
        assert!(!t.is_null(), "no memory for {} positions", rules.positions);
        Tree { t, rules: *rules, led: 0, onward: Onward::default() }
    }
    /// All is forgotten. The first position is number 0, and its answer is the first thing wanted; no line may go down before that is there.
    pub fn plant(&mut self) {
        unsafe { gs_lines_plant(self.t) };
        self.led = 0;
    }

    /// No more than so many lines from now on, counted from the planting.
    pub fn goal(&mut self, lines: u32) { unsafe { gs_lines_goal(self.t, lines) } }
    /// Lines go down until `many` have ended or wait for an answer, or nothing can be done before the next answers. Returns how many did.
    pub fn walk(&mut self, many: u32) -> u32 { unsafe { gs_lines_walk(self.t, many as i32) as u32 } }
    /// The lines on their way go to their end, and no new ones start.
    pub fn finish(&mut self) { unsafe { gs_lines_finish(self.t) } }
    /// The lines that found a position full take their visits back.
    pub fn unstop(&mut self) { unsafe { gs_lines_unstop(self.t) } }
    /// How many positions wait to be asked for.
    pub fn wanted(&self) -> usize { unsafe { gs_lines_wanted(self.t) as usize } }
    /// The next of them, as many as fit in `out`. Returns how many.
    pub fn batch(&mut self, out: &mut [GAsk]) -> usize { unsafe { gs_lines_batch(self.t, out.as_mut_ptr(), out.len() as u32) as usize } }
    /// What the chip says of the positions that `batch` gave.
    pub fn settle(&mut self, asks: &[GAsk], got: &[GGot]) {
        assert_eq!(asks.len(), got.len());
        unsafe { gs_lines_settle(self.t, asks.as_ptr(), got.as_ptr(), asks.len() as u32, true, true) }
    }

    /// Whether the store has no room for another position.
    pub fn full(&self) -> bool { unsafe { gs_lines_full(self.t) } }
    /// Positions there is still room for, going by the lists that those in the tree have.
    pub fn room(&self) -> u32 { unsafe { gs_lines_room(self.t) } }
    /// The store is moved together. What stays is the root and those positions under it that most lines went on from, no more than `most`. `only`: a fighter
    /// and its turn, and nothing under its others stays. Nothing may be out. Returns whether there is room now, and where the next lists of each part of the
    /// chip's store go.
    pub fn keep(&mut self, most: u32, only: Option<(usize, usize)>) -> (bool, [u32; SLOTS]) {
        let (x, turn) = only.map_or((-1, 0), |(x, i)| (x as i32, i as u32));
        let mut ends = [0; SLOTS];
        (unsafe { gs_lines_keep(self.t, most, x, turn, &mut ends) }, ends)
    }

    /// Lines leave the root by the picking rule.
    fn begin(&mut self) { unsafe { gs_lines_begin(self.t) } }
    /// Every line begins with turn `turn` of fighter `x`, and the other's turns come in the shares they have now.
    fn begin_with(&mut self, x: usize, turn: usize) { unsafe { gs_lines_begin_with(self.t, x as u32, turn as u32) } }
    /// Lines begin with the given pairs of turns, the pair with the fewest first, until each has `floor`.
    fn begin_pairs(&mut self, pairs: &[(usize, usize)], floor: u32) {
        let pairs: Vec<u32> = pairs.iter().map(|p| (p.0 as u32) << 16 | p.1 as u32).collect();
        unsafe { gs_lines_begin_pairs(self.t, pairs.as_ptr(), pairs.len() as u32, floor) }
    }
    /// What the lines that began with this pair of the root's turns brought: their mean result for fighter 0, and how many.
    pub fn pair(&self, i: usize, j: usize) -> (f32, u32) {
        self.child(i, j).map_or((0.0, 0), |a| ((a.w + a.v) / (1 + a.n) as f32, 1 + a.n))
    }
    fn child(&self, i: usize, j: usize) -> Option<At> {
        let id = unsafe { gs_lines_child(self.t, i as u32, j as u32) };
        (id != NONE).then(|| self.at(id as usize))
    }

    /// The position that this pair of turns leads to becomes the root, with all that was searched under it. false, and nothing changed: it is not in the
    /// tree, or the game ends there. (`plant` is next then.)
    pub fn advance(&mut self, turns: &[RawTurn; 2], cfg: &PvConfig) -> bool {
        let l = self.root_lists();
        let [Some(i), Some(j)] = [0, 1].map(|x| l[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        self.move_to(i, j, cfg)
    }
    /// The same when only the position the game came to is known: of the pairs of turns that lead to `now`, the one most lines went through.
    pub fn advance_to(&mut self, e: &Engine, old_root: &State, now: &State, cfg: &PvConfig) -> bool {
        let l = self.root_lists();
        let tried = |x: usize| (0..l[x].len()).filter(|i| l[x][*i].n > 0).collect::<Vec<_>>();
        let (ours, theirs) = (tried(0), tried(1));
        let mut pairs: Vec<_> = ours.iter().flat_map(|&i| theirs.iter().map(move |&j| (i, j))).filter_map(|(i, j)| self.child(i, j).map(|a| (a.n, i, j))).collect();
        pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
        let next = pairs.into_iter().find(|(_, i, j)| {
            let mut s = *old_root;
            e.step(&mut s, &[l[0][*i].turn(), l[1][*j].turn()]);
            s == *now
        });
        next.is_some_and(|(_, i, j)| self.move_to(i, j, cfg))
    }
    fn move_to(&mut self, i: usize, j: usize, cfg: &PvConfig) -> bool {
        let there = unsafe { gs_lines_advance(self.t, i as u32, j as u32) };
        if there {
            self.led = 0;
            self.ready_root(cfg);
        }
        there
    }

    /// The root's turns get their even part (`PvConfig::even_root`), those that are ruled out go, and each has its price.
    pub fn ready_root(&mut self, cfg: &PvConfig) {
        self.edit_root(cfg, |l| widen(l, cfg.even, cfg.even_root));
    }
    /// At 256 lines, 512 and so on (`PvConfig::lead_at`).
    pub fn look_ahead(&mut self, l: &Lead) {
        let n = self.visits();
        if l.cfg.lead_at == 0 || n < l.cfg.lead_at || self.led > 0 && n < 2 * self.led { return; }
        let mut onward = if self.led == 0 { Onward::default() } else { std::mem::take(&mut self.onward) };
        self.led = n;
        self.edit_root(l.cfg, |a| lead_turns(l.e, l.net, l.cfg, l.root, a, &mut onward));
        self.onward = onward;
    }
    /// Changes the root's lists; turns may be added at their ends.
    fn edit_root(&mut self, cfg: &PvConfig, change: impl FnOnce(&mut [Vec<Act>; 2])) {
        let mut l = self.root_lists();
        change(&mut l);
        hold_root(&mut l, &cfg.root_gos);
        for (x, l) in l.iter_mut().enumerate() {
            l.truncate(ROOT_ROOM);
            let list: Vec<GAct> = l.iter().map(|a| GAct { code: a.code(), prior: a.prior, n: a.n, w: a.w }).collect();
            unsafe { gs_lines_set_root_list(self.t, x as u32, list.as_ptr(), list.len() as u32) };
            let price: Vec<f32> = if cfg.priced(x) { l.iter().map(|a| cfg.price(x, &a.turn())).collect() } else { Vec::new() };
            unsafe { gs_lines_price(self.t, x as u32, price.as_ptr(), price.len() as u32) };
        }
    }

    /// Lines that went through the root.
    pub fn visits(&self) -> u32 { self.at(self.root_id()).n }
    /// The root's value for fighter 0: the mean result of its lines.
    pub fn value(&self) -> f32 {
        let a = self.at(self.root_id());
        if a.n > 0 { a.w / a.n as f32 } else { a.v }
    }
    /// Each fighter's turns at the root, with their lines and results.
    pub fn root_lists(&self) -> [Vec<Act>; 2] {
        [0, 1].map(|x| {
            let mut l = [GAct::default(); ROOT_ROOM + 1];
            let n = unsafe { gs_lines_root_list(self.t, x, l.as_mut_ptr()) } as usize;
            l[..n].iter().map(|a| Act::of(a.code, a.prior, a.n, a.w)).collect()
        })
    }
    /// The same with their mean results.
    pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        self.root_lists().map(|l| l.iter().map(|a| (a.turn(), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect())
    }
    pub fn told(&self) -> Told { self.all_told().0 }
    /// How many positions the store holds.
    pub fn positions(&self) -> usize { self.all_told().1 }
    fn all_told(&self) -> (Told, usize) {
        let (mut t, mut n, mut waiting) = (Told::default(), 0, 0);
        unsafe { gs_lines_told(self.t, &mut t, &mut n, &mut waiting) };
        (t, n as usize)
    }
    fn root_id(&self) -> usize { unsafe { gs_lines_root(self.t) as usize } }
    /// Position number `id` of those in the store.
    pub fn at(&self, id: usize) -> At {
        assert!(id < self.positions());
        let mut a = At::default();
        unsafe { gs_lines_at(self.t, id as u32, &mut a.n, &mut a.w, &mut a.v, &mut a.result) };
        a
    }
}

/// One tree with a chip of its own.
pub struct Lines<C: Chip> {
    pub chip: C,
    pub tree: Tree,
    /// the batches that are out, the oldest first: their places and how many positions
    out: VecDeque<(usize, usize)>,
    next: usize,
    /// a search ended with answers still out
    open: bool,
    /// an answer never came: the tree can only be read, until `recover` and `plant`
    lost: bool,
    /// positions that the last search asked for, and those that stayed when the store was last moved together
    asked: u32,
    stayed: u32,
    /// how often it was, and how long that took the last time
    pub moved: u32,
    took: Duration,
}

impl<C: Chip> Lines<C> {
    pub fn new(mut chip: C, rules: &Rules) -> Lines<C> {
        let (_, positions, turns, _) = chip.tree();
        assert!(positions.len() >= rules.positions as usize && turns.len() >= rules.turns as usize, "the chip has less room than the tree");
        // (the chip's stores stay where they are, and go with it)
        let tree = unsafe { Tree::new(rules, positions.as_mut_ptr(), turns.as_mut_ptr()) };
        Lines { chip, tree, out: VecDeque::new(), next: 0, open: false, lost: false, asked: 0, stayed: 0, moved: 0, took: Duration::ZERO }
    }

    /// A new tree from `s`, a position of map `map` as the chip counts them. Attacks at a fighter out of sight are aimed as `cfg` says.
    pub fn plant(&mut self, map: usize, s: &State, cfg: &PvConfig) -> Result<(), Not> {
        if self.lost { return Err(Not::Lost); }
        // (a search that ended in a panic may have left some out)
        while !self.out.is_empty() { self.wait(None)?; self.out.pop_front(); }
        self.open = false;
        self.chip.turn_to(map);
        let first = self.chip.tables().pack(s).map_err(Not::Covered)?;
        self.aim(s, cfg);
        self.chip.tree().1[0] = first;
        self.chip.clear();
        self.tree.plant();
        (self.asked, self.stayed) = (0, 0);
        self.hand_over();
        self.drain(None)?;
        self.tree.ready_root(cfg);
        Ok(())
    }
    /// Where attacks at a fighter out of sight are aimed from now on: before a search from a root that `advance` led to.
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) {
        let (tiles, corner) = aims_of(cfg, s);
        *self.chip.aims() = GAims::new(&tiles, corner);
    }

    /// `lines` more lines, or as many as end before `until`, with `ahead` batches out at once at most. Returns how many it was. `lead`: shots ahead of a
    /// moving target are looked for as the root gets more lines.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        assert!((1..=SLOTS).contains(&ahead));
        if !self.closed(until)? || self.tree.at(self.tree.root_id()).result != 0 { return Ok(0); }
        let was = self.tree.told();
        let to = was.lines.saturating_add(lines);
        self.tree.goal(to);
        // the oldest batch has been waited for: it is not asked again
        let mut waited = false;
        loop {
            while !self.out.is_empty() && (waited || self.wait(Some(Duration::ZERO))?) {
                self.settle();
                waited = false;
            }
            if until.is_some_and(|u| Instant::now() >= u) || self.tree.told().lines >= to { break; }
            if let Some(l) = lead { self.tree.look_ahead(l); }
            if self.tree.full() {
                // (not so late that it takes the rest of the time)
                if until.is_some_and(|u| u.saturating_duration_since(Instant::now()) < 2 * self.took) || !self.drain(until)? || !self.make_room(None) { break; }
                continue;
            }
            // (a small batch goes when no other is out, or when it is large enough, or when no line can go down any more)
            let wanted = self.tree.wanted();
            if wanted > 0 && (self.out.is_empty() || wanted >= self.chip.good()) && self.out.len() < ahead {
                self.hand_over();
                continue;
            }
            if self.tree.walk(8) == 0 {
                if self.out.len() < ahead && self.hand_over() { continue; }
                if self.out.is_empty() { break; }
                waited = self.wait(left(until))?;
            }
        }
        self.drain(until)?;
        let told = self.tree.told();
        self.asked = told.asked - was.asked;
        Ok(told.lines - was.lines)
    }
    /// `run`, but every line begins with turn `ours` of fighter `me`, and the other's turns come in the shares they have now: for while the other's turn is
    /// waited for. None: that turn is not one of the root's, or nothing was searched yet.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        if !self.closed(until)? { return Ok(Some(0)); }
        if self.tree.visits() == 0 { return Ok(None); }
        let Some(turn) = self.tree.root_lists()[me].iter().position(|a| a.turn() == *ours) else { return Ok(None) };
        // Now is the cheap time to make room for the next search: nothing under another turn of ours is ever wanted again, and nobody's clock runs.
        // (not again before what stayed last time is the smaller part)
        if self.tree.positions() as u32 >= 2 * self.stayed && self.tree.room() < self.asked + self.asked / 4 { self.make_room(Some((me, turn))); }
        self.tree.begin_with(me, turn);
        let asked = self.asked;
        let r = self.run(lines, until, ahead, None);
        self.asked = self.asked.max(asked);
        self.tree.begin();
        r.map(Some)
    }
    /// More lines that begin with given pairs of the root's turns, the pair with the fewest first, until each has `floor`, `lines` are run or `until` has come.
    pub fn fill_pairs(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>, ahead: usize) -> Result<u32, Lost> {
        if pairs.is_empty() || !self.closed(until)? || self.tree.visits() == 0 { return Ok(0); }
        self.tree.begin_pairs(pairs, floor);
        let r = self.run(lines, until, ahead, None);
        self.tree.begin();
        r
    }
    /// See `Tree::advance`.
    pub fn advance(&mut self, turns: &[RawTurn; 2], cfg: &PvConfig) -> bool { self.closed(None).is_ok() && self.tree.advance(turns, cfg) }
    /// See `Tree::advance_to`.
    pub fn advance_to(&mut self, e: &Engine, old_root: &State, now: &State, cfg: &PvConfig) -> bool { self.closed(None).is_ok() && self.tree.advance_to(e, old_root, now, cfg) }

    /// The store is moved together: what lies under the root stays, or of that the `KEEP` positions with the most lines, a quarter of the store at most.
    /// `only`: a fighter and its turn, and nothing under its others stays. false: there is no room even then. Nothing may be out.
    pub fn make_room(&mut self, only: Option<(usize, usize)>) -> bool {
        let t0 = Instant::now();
        let (room, ends) = self.tree.keep(KEEP.min(self.tree.rules.positions / 4), only);
        self.chip.lists_from(ends);
        self.stayed = self.tree.positions() as u32;
        self.moved += 1;
        self.took = t0.elapsed();
        room
    }

    fn hand_over(&mut self) -> bool {
        let (slot, most) = (self.next, self.chip.batch());
        let n = self.tree.batch(&mut self.chip.asks(slot)[..most]);
        if n == 0 { return false; }
        self.chip.start(slot, n);
        self.out.push_back((slot, n));
        self.next = (slot + 1) % SLOTS;
        true
    }
    /// Whether the oldest batch is back, after a wait of `most` at most (None: as long as a batch ever takes).
    fn wait(&mut self, most: Option<Duration>) -> Result<bool, Lost> {
        let r = self.chip.done(self.out[0].0, most.map_or(PATIENT, |m| m.as_secs_f64()));
        self.lost |= r.is_err();
        r
    }
    fn settle(&mut self) {
        let Some((slot, n)) = self.out.pop_front() else { return };
        let (asks, got) = self.chip.answers(slot);
        self.tree.settle(&asks[..n], &got[..n]);
    }
    /// Every line gets its result, and nothing is out any more. false: not before `GRACE` after `until`. The lines still out count with their turns' averages
    /// then, and whoever goes on with the tree has to do this first.
    fn drain(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        self.tree.finish();
        self.open = true;
        loop {
            while !self.out.is_empty() {
                if !self.wait(left(until))? { return Ok(false); }
                self.settle();
            }
            if !self.hand_over() { break; }
        }
        self.tree.unstop();
        self.open = false;
        Ok(true)
    }
    /// Whether nothing is out any more that a search before this left.
    fn closed(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        if self.lost { return Err(Lost); }
        if self.open { self.drain(until) } else { Ok(true) }
    }
    /// After an answer that never came: whether the chip is at rest again, so that a tree can be planted.
    pub fn recover(&mut self) -> bool {
        if self.lost && self.chip.back() {
            self.out.clear();
            self.lost = false;
        }
        !self.lost
    }
}
/// How long there is still to wait for something that is wanted by `until`.
fn left(until: Option<Instant>) -> Option<Duration> {
    until.map(|u| (u + GRACE).saturating_duration_since(Instant::now()))
}

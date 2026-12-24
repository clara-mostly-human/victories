//! The search's loop on the processor (`lines.h`) with a chip that works out the new positions (`chip::Chip`).

use crate::chip::{Chip, GAct, GAsk, GGot, Lost, NONE, PATIENT, SLOTS};
use crate::{GAims, GPos};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use victris_engine::offers::{lead_turns, widen, Act, Offers, Onward, LEAD_AT, PULL, UNSEEN};
use victris_engine::pvnet::PvNet;
use victris_engine::{Engine, RawTurn, State};

/// Most positions that stay when the store is moved together: about 10 ms of work.
const KEEP: u32 = 125_000;
/// How long after its time a search still waits for the answers it asked for. After that it ends without them, and the next one waits for them.
const GRACE: Duration = Duration::from_millis(5);
/// How long the next one waits for them before it looks whether the game went on to a position that is in the tree. (Threads that make batches may be held up by
/// another program.)
const SHORTLY: Duration = Duration::from_millis(45);
/// Seconds without an answer until a chip counts as lost to a search that has no time to end by. Such a search is for games that are to come out the same on
/// every machine, on busy ones too.
const NO_HURRY: f64 = 5.0;
/// Turns a root's list has room for.
const ROOT_ROOM: usize = 255;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// how strongly the network's shares pull lines before results come in
    pub pull: f32,
    /// how much less than its position a turn is worth before a line took it
    pub unseen: f32,
    /// lines waiting for an answer at once, at most. 1: one line after the other, as `victris_engine::plain`
    pub waiting: u32,
    /// room for positions, and for the turns on their lists
    pub positions: u32,
    pub turns: u32,
}
impl Rules {
    pub fn new(waiting: u32, positions: u32, turns: u32) -> Rules { Rules { pull: PULL, unseen: UNSEEN, waiting, positions, turns } }
}

/// For shots ahead of a moving target, which `Lines::run` looks for as the root gets more lines.
pub struct Lead<'a> {
    pub e: &'a Engine,
    pub offers: &'a Offers,
    /// the root's position
    pub root: &'a State,
    /// the odds of a shot out of sight are worked out with its word for where the other goes on (`offers::lead_turns`)
    pub net: Option<&'a PvNet>,
}

/// Why there is no tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Not {
    /// the kernels have no room for the position, in words
    Covered(String),
    /// the chip gave no answer in time, or an error
    Lost,
    /// the answers are still out, from this search or the one before (`Lines::due`): the next one can go on with them
    Late,
}
impl From<Lost> for Not {
    fn from(_: Lost) -> Not { Not::Lost }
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
    fn gs_lines_settle(t: *mut c_void, asks: *const GAsk, got: *const GGot, n: u32, values: bool, lists: bool) -> bool;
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

pub struct Lines<C: Chip> {
    pub chip: C,
    tree: *mut c_void,
    rules: Rules,
    /// the batches that are out, the oldest first: their places and how many positions
    out: VecDeque<(usize, usize)>,
    next: usize,
    /// a chip may give a batch's values before its lists of turns (`Chip::early`): how many of those that are out have given the first and not the second yet,
    /// and which of the two came by the last `wait` (values, lists)
    valued: usize,
    came: (bool, bool),
    /// a search ended with answers still out
    open: bool,
    /// an answer never came: the tree can only be read, until `recover` and `plant`
    lost: bool,
    /// (`due`)
    by: Option<Instant>,
    /// lines at the root when shots ahead of a moving target were last looked for, and what that found
    led: u32,
    onward: Onward,
    /// positions that the last search asked for, and those that stayed when the store was last moved together
    asked: u32,
    stayed: u32,
    /// how often it was, and how long that took the last time
    pub moved: u32,
    took: Duration,
}
// (the tree is nobody else's, and nothing in it goes by the thread)
unsafe impl<C: Chip + Send> Send for Lines<C> {}
impl<C: Chip> Drop for Lines<C> {
    fn drop(&mut self) {
        unsafe { gs_lines_close(self.tree) }
    }
}

impl<C: Chip> Lines<C> {
    pub fn new(mut chip: C, rules: &Rules) -> Lines<C> {
        let (positions, turns) = chip.store();
        assert!(positions.len() >= rules.positions as usize && turns.len() >= rules.turns as usize, "the chip has less room than the tree");
        let tree = unsafe { gs_lines(rules, positions.as_mut_ptr(), turns.as_mut_ptr()) };
        assert!(!tree.is_null(), "no memory for {} positions", rules.positions);
        Lines { chip, tree, rules: *rules, out: VecDeque::new(), next: 0, valued: 0, came: (true, true), open: false, lost: false, by: None, led: 0, onward: Onward::default(), asked: 0, stayed: 0, moved: 0, took: Duration::ZERO }
    }

    /// The next `plant` or `advance_to` needs its answers by then, and gives the chip up if they don't come. None: there is no hurry.
    pub fn due(&mut self, by: Option<Instant>) { self.by = by; }
    /// A new tree from `s`, a position of map `map` as the chip counts them. Its lists of turns have on them what `offers` says.
    pub fn plant(&mut self, map: usize, s: &State, offers: &Offers) -> Result<(), Not> {
        // (a chip is given up sooner else. But without a tree there is nothing to answer with, so the first answer is worth the wait)
        self.chip.hasty(self.by.map(|b| b.saturating_duration_since(Instant::now()).as_secs_f64()));
        let r = self.planted(map, s, offers);
        self.chip.hasty(None);
        r
    }
    fn planted(&mut self, map: usize, s: &State, offers: &Offers) -> Result<(), Not> {
        if self.lost { return Err(Not::Lost); }
        // (a search that ended in a panic may have left some out)
        while !self.out.is_empty() {
            if !self.wait(left(self.by))? { return Err(Not::Late); }
            self.taken();
        }
        self.open = false;
        self.chip.turn_to(map);
        let first = self.chip.tables().pack(s).map_err(Not::Covered)?;
        self.aim(offers);
        self.chip.store().0[0] = first;
        self.chip.clear();
        unsafe { gs_lines_plant(self.tree) };
        (self.led, self.asked, self.stayed) = (0, 0, 0);
        self.hand_over();
        if !self.drain(self.by)? { return Err(Not::Late); }
        self.ready_root(offers);
        Ok(())
    }
    /// What the lists of turns have on them from now on: before a search from a root that `advance` led to.
    pub fn aim(&mut self, offers: &Offers) { *self.chip.aims() = GAims::new(&[[None; 3]; 2], [offers.bits(); 2]); }

    /// `lines` more lines, or as many as end before `until`, with `ahead` batches out at once at most. Returns how many it was. `lead`: shots ahead of a
    /// moving target are looked for as the root gets more lines.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        assert!((1..=SLOTS).contains(&ahead));
        if !self.closed(until)? || self.at(self.root_id()).result != 0 { return Ok(0); }
        let was = self.told();
        let to = was.lines.saturating_add(lines);
        unsafe { gs_lines_goal(self.tree, to) };
        // the oldest batch has been waited for: it is not asked again
        let mut waited = false;
        loop {
            while !self.out.is_empty() && (waited || self.wait(Some(Duration::ZERO))?) {
                self.settle()?;
                waited = false;
            }
            if until.is_some_and(|u| Instant::now() >= u) || self.told().lines >= to { break; }
            if let Some(l) = lead { self.look_ahead(l); }
            if self.full() {
                // (not so late that it takes the rest of the time)
                if until.is_some_and(|u| u.saturating_duration_since(Instant::now()) < 2 * self.took) || !self.drain(until)? || !self.make_room(None) { break; }
                continue;
            }
            // (a small batch goes when no other is out, or when it is large enough, or when no line can go down any more)
            let wanted = unsafe { gs_lines_wanted(self.tree) } as usize;
            if wanted > 0 && (self.out.is_empty() || wanted >= self.chip.good()) && self.may(ahead) {
                self.hand_over();
                continue;
            }
            if unsafe { gs_lines_walk(self.tree, 8) } == 0 {
                if self.may(ahead) && self.hand_over() { continue; }
                if self.out.is_empty() { break; }
                waited = self.wait(left(until))?;
            }
        }
        self.drain(until)?;
        let told = self.told();
        self.asked = told.asked - was.asked;
        Ok(told.lines - was.lines)
    }
    /// `run`, but every line begins with turn `ours` of fighter `me`, and the other's turns come in the shares they have now: for while the other's turn is
    /// waited for. None: that turn is not one of the root's, or nothing was searched yet.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        if !self.closed(until)? { return Ok(Some(0)); }
        if self.visits() == 0 { return Ok(None); }
        let Some(turn) = self.root_lists()[me].iter().position(|a| a.turn() == *ours) else { return Ok(None) };
        // Now is the cheap time to make room for the next search: nothing under another turn of ours is ever wanted again, and nobody's clock runs.
        // (not again before what stayed last time is the smaller part)
        if self.positions() as u32 >= 2 * self.stayed && unsafe { gs_lines_room(self.tree) } < self.asked + self.asked / 4 { self.make_room(Some((me, turn))); }
        unsafe { gs_lines_begin_with(self.tree, me as u32, turn as u32) };
        let asked = self.asked;
        let r = self.run(lines, until, ahead, None);
        self.asked = self.asked.max(asked);
        unsafe { gs_lines_begin(self.tree) };
        r.map(Some)
    }
    /// More lines that begin with given pairs of the root's turns, the pair with the fewest first, until each has `floor`, `lines` are run or `until` has come.
    pub fn fill_pairs(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>, ahead: usize) -> Result<u32, Lost> {
        if pairs.is_empty() || !self.closed(until)? || self.visits() == 0 { return Ok(0); }
        let pairs: Vec<u32> = pairs.iter().map(|p| (p.0 as u32) << 16 | p.1 as u32).collect();
        unsafe { gs_lines_begin_pairs(self.tree, pairs.as_ptr(), pairs.len() as u32, floor) };
        let r = self.run(lines, until, ahead, None);
        unsafe { gs_lines_begin(self.tree) };
        r
    }
    /// What the lines that began with this pair of the root's turns brought: their mean result for fighter 0, and how many.
    pub fn pair(&self, i: usize, j: usize) -> (f32, u32) {
        self.child(i, j).map_or((0.0, 0), |a| ((a.w + a.v) / (1 + a.n) as f32, 1 + a.n))
    }

    /// The position that this pair of turns leads to becomes the root, with all that was searched under it. false, and nothing changed: it is not in the
    /// tree, or the game ends there. (`plant` is next then.)
    pub fn advance(&mut self, turns: &[RawTurn; 2], offers: &Offers) -> bool {
        if self.closed(None).is_err() { return false; }
        let l = self.root_lists();
        let [Some(i), Some(j)] = [0, 1].map(|x| l[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        self.move_to(i, j, offers)
    }
    /// The same when only the position the game came to is known: of the pairs of turns that lead to `now`, the one most lines went through.
    /// With batches still out it waits for them a moment, and as long as it may (`due`) where the game went on to a position that is there.
    pub fn advance_to(&mut self, e: &Engine, old_root: &State, now: &State, offers: &Offers) -> bool {
        let Ok(closed) = self.closed(self.by.map(|b| b.min(Instant::now() + SHORTLY))) else { return false };
        let Some((i, j)) = self.leads_to(e, old_root, now) else { return false };
        if !closed && self.closed(self.by) != Ok(true) {
            self.lost = true;
            return false;
        }
        self.move_to(i, j, offers)
    }
    fn leads_to(&self, e: &Engine, old_root: &State, now: &State) -> Option<(usize, usize)> {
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
        next.map(|(_, i, j)| (i, j))
    }
    fn move_to(&mut self, i: usize, j: usize, offers: &Offers) -> bool {
        let there = unsafe { gs_lines_advance(self.tree, i as u32, j as u32) };
        if there {
            self.led = 0;
            self.ready_root(offers);
        }
        there
    }
    fn child(&self, i: usize, j: usize) -> Option<At> {
        let id = unsafe { gs_lines_child(self.tree, i as u32, j as u32) };
        (id != NONE).then(|| self.at(id as usize))
    }

    /// The root's turns get their even part (`Offers::even_root`), and each has its price.
    fn ready_root(&mut self, offers: &Offers) {
        self.edit_root(offers, |l| widen(l, offers.even_root));
    }
    /// At 256 lines, 512 and so on.
    fn look_ahead(&mut self, l: &Lead) {
        let n = self.visits();
        if n < LEAD_AT || self.led > 0 && n < 2 * self.led { return; }
        let mut onward = if self.led == 0 { Onward::default() } else { std::mem::take(&mut self.onward) };
        self.led = n;
        self.edit_root(l.offers, |a| lead_turns(l.e, l.net, l.offers, l.root, a, &mut onward));
        self.onward = onward;
    }
    /// Changes the root's lists; turns may be added at their ends.
    fn edit_root(&mut self, offers: &Offers, change: impl FnOnce(&mut [Vec<Act>; 2])) {
        let mut l = self.root_lists();
        change(&mut l);
        for (x, l) in l.iter_mut().enumerate() {
            l.truncate(ROOT_ROOM);
            let list: Vec<GAct> = l.iter().map(|a| GAct { code: a.code(), prior: a.prior, n: a.n, w: a.w }).collect();
            unsafe { gs_lines_set_root_list(self.tree, x as u32, list.as_ptr(), list.len() as u32) };
            let price: Vec<f32> = if offers.priced(x) { l.iter().map(|a| offers.price(x, &a.turn())).collect() } else { Vec::new() };
            unsafe { gs_lines_price(self.tree, x as u32, price.as_ptr(), price.len() as u32) };
        }
    }
    /// The store is moved together: what lies under the root stays, or of that the `KEEP` positions with the most lines, a quarter of the store at most.
    /// `only`: a fighter and its turn, and nothing under its others stays. false: there is no room even then. Nothing may be out.
    pub fn make_room(&mut self, only: Option<(usize, usize)>) -> bool {
        let t0 = Instant::now();
        let (x, turn) = only.map_or((-1, 0), |(x, i)| (x as i32, i as u32));
        let mut ends = [0; SLOTS];
        let room = unsafe { gs_lines_keep(self.tree, KEEP.min(self.rules.positions / 4), x, turn, &mut ends) };
        self.chip.lists_from(ends);
        self.stayed = self.positions() as u32;
        self.moved += 1;
        self.took = t0.elapsed();
        room
    }

    fn full(&self) -> bool {
        unsafe { gs_lines_full(self.tree) }
    }
    fn hand_over(&mut self) -> bool {
        let (slot, most) = (self.next, self.chip.batch());
        let n = unsafe { gs_lines_batch(self.tree, self.chip.asks(slot).as_mut_ptr(), most as u32) } as usize;
        if n == 0 { return false; }
        self.chip.start(slot, n);
        self.out.push_back((slot, n));
        self.next = (slot + 1) % SLOTS;
        true
    }
    /// Whether another batch may go when up to `ahead` may be out for their values.
    fn may(&self, ahead: usize) -> bool { self.out.len() - self.valued < ahead && self.out.len() < SLOTS }
    /// Whether the oldest batch is back, or the values of the oldest that has not even those yet, after a wait of `most` at most (None: as long as a batch
    /// ever takes).
    fn wait(&mut self, most: Option<Duration>) -> Result<bool, Lost> {
        let wait = most.map_or(PATIENT, |m| m.as_secs_f64());
        if most.is_none() { self.chip.hasty(Some(NO_HURRY)); }
        let (early, all) = (self.chip.early(), self.valued == self.out.len());
        self.came = (!early, true);
        let mut r = Ok(false);
        if !early || self.valued > 0 {
            if early && all && wait > 0.0 { self.chip.flush(); }
            r = self.chip.done(self.out[0].0, if !early || all { wait } else { 0.0 });
        }
        if early && r == Ok(false) && !all {
            self.came = (true, false);
            r = self.chip.valued(self.out[self.valued].0, wait);
        }
        if most.is_none() { self.chip.hasty(None); }
        self.lost |= r.is_err();
        r
    }
    /// The batch that the last `wait` was about: its place and how many positions.
    fn taken(&mut self) -> Option<(usize, usize)> {
        if self.came == (true, false) {
            self.valued += 1;
            return self.out.get(self.valued - 1).copied();
        }
        self.valued = self.valued.saturating_sub(1);
        self.out.pop_front()
    }
    /// Err: its answers cannot be true.
    fn settle(&mut self) -> Result<(), Lost> {
        let Some((slot, n)) = self.taken() else { return Ok(()) };
        let (asks, got) = self.chip.answers(slot);
        self.lost |= !unsafe { gs_lines_settle(self.tree, asks.as_ptr(), got.as_ptr(), n as u32, self.came.0, self.came.1) };
        if self.lost { Err(Lost) } else { Ok(()) }
    }
    /// Every line gets its result, and nothing is out any more. false: not before `GRACE` after `until`. The lines still out count with their turns' averages
    /// then, and whoever goes on with the tree has to do this first.
    fn drain(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        unsafe { gs_lines_finish(self.tree) };
        self.open = true;
        loop {
            while !self.out.is_empty() {
                if !self.wait(left(until))? { return Ok(false); }
                self.settle()?;
            }
            if !self.hand_over() { break; }
        }
        unsafe { gs_lines_unstop(self.tree) };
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
            self.valued = 0;
            self.lost = false;
        }
        !self.lost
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
            let n = unsafe { gs_lines_root_list(self.tree, x, l.as_mut_ptr()) } as usize;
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
    fn all_told(&self) -> (Told, usize, usize) {
        let (mut t, mut n, mut w) = (Told::default(), 0, 0);
        unsafe { gs_lines_told(self.tree, &mut t, &mut n, &mut w) };
        (t, n as usize, w as usize)
    }
    fn root_id(&self) -> usize { unsafe { gs_lines_root(self.tree) as usize } }
    /// Position number `id` of those in the store.
    pub fn at(&self, id: usize) -> At {
        assert!(id < self.positions());
        let mut a = At::default();
        unsafe { gs_lines_at(self.tree, id as u32, &mut a.n, &mut a.w, &mut a.v, &mut a.result) };
        a
    }
}
/// How long there is still to wait for something that is wanted by `until`.
fn left(until: Option<Instant>) -> Option<Duration> {
    until.map(|u| (u + GRACE).saturating_duration_since(Instant::now()))
}

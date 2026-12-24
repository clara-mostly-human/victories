# the solver's word in the search on the GPU: python3 -I guide-flow.py FIELD-MARSHAL
import sys
R=sys.argv[1]+'/'
def edit(p, subs):
    s=open(R+p).read()
    for a,b in subs:
        assert s.count(a)==1,(p,s.count(a),a[:90])
        s=s.replace(a,b)
    open(R+p,'w').write(s)
edit('crates/engine/src/pvsearch.rs',[
("""    /// The lines through each of the root's turns, a few hundred lines ago; none for one that is ruled out.
""","""    /// For a search whose tree is kept elsewhere (`victris_gpusearch`): the root's turns, given out where the lists have grown.
    pub fn show(&self, lists: [Vec<RawTurn>; 2]) {
        let mut r = grab(&self.root);
        if r.0 == 0 || [0, 1].iter().any(|x| r.1[*x].len() != lists[*x].len()) {
            *r = (r.0 + 1, lists);
        }
    }
    /// For the same: the lines through each of them.
    pub fn went(&self, lines: [Vec<u32>; 2]) {
        *grab(&self.lines) = lines;
    }
    /// For the same: what the solver said since the last call.
    #[inline]
    pub fn heard(&self) -> Vec<Told> {
        if self.news.load(std::sync::atomic::Ordering::Acquire) == 0 {
            return Vec::new();
        }
        let mut l = grab(&self.told);
        self.news.store(0, std::sync::atomic::Ordering::Release);
        std::mem::take(&mut *l)
    }

    /// The lines through each of the root's turns, a few hundred lines ago; none for one that is ruled out.
"""),
("""/// The copies of `Search::lead`, added to a root's lists.
""","""/// A solver's word on the root of a tree that is kept elsewhere (`victris_gpusearch`), as `Search::hold_to` has it for its own.
/// A turn that is ruled out keeps its lines and results, since some may still be under way there: only its share says that no
/// line takes it any more.
#[derive(Clone, Debug, Default)]
pub struct Ruled {
    ticks: u32,
    /// the shares as they would be without it, turn by turn
    free: [Vec<f32>; 2],
    /// what was said of each turn; None: nothing yet
    says: [Vec<Option<bool>>; 2],
}

/// The share of a turn that is ruled out: so low that it is never picked, whatever it brought.
pub const NEVER: f32 = -1e30;

impl Ruled {
    /// Whether anything was said.
    pub fn any(&self) -> bool {
        self.ticks > 0
    }
    /// Whether turn `i` of fighter `x` is ruled out.
    pub fn out(&self, x: usize, i: usize) -> bool {
        self.says[x].get(i) == Some(&Some(false))
    }
    /// The turns of fighter `x` left standing, in the order of the list (`Search::settled`): None where nothing was said of them.
    pub fn settled(&self, x: usize, len: usize) -> Option<Vec<bool>> {
        let l: Vec<bool> = (0..len).map(|i| self.says[x].get(i) == Some(&Some(true))).collect();
        l.contains(&true).then_some(l)
    }

    /// The lists as they would be without it.
    pub fn lift(&self, acts: &mut [Vec<Act>; 2]) {
        for x in 0..2 {
            acts[x].iter_mut().zip(&self.free[x]).for_each(|(a, p)| a.prior = *p);
        }
    }

    /// The lists by the last word, after `lift` and what was changed in between (turns may have joined them).
    pub fn put(&mut self, acts: &mut [Vec<Act>; 2]) {
        if !self.any() {
            return;
        }
        for x in 0..2 {
            self.free[x] = acts[x].iter().map(|a| a.prior).collect();
            if self.says[x].is_empty() {
                continue;
            }
            let left: f32 = (0..acts[x].len()).filter(|i| !self.out(x, *i)).map(|i| acts[x][i].prior).sum();
            for i in 0..acts[x].len() {
                acts[x][i].prior = if self.out(x, i) { NEVER } else { acts[x][i].prior / left.max(1e-9) };
            }
        }
    }

    /// Takes a word in; the lists have to be as `put` left them. False: it is shallower than the one before, or not on these lists.
    pub fn hold(&mut self, acts: &mut [Vec<Act>; 2], t: &Told) -> bool {
        if t.ticks < self.ticks || (0..2).any(|x| matches!(&t.keep[x], Keep::Open(l, _) if l.len() > acts[x].len())) {
            return false;
        }
        self.lift(acts);
        self.ticks = t.ticks.max(1);
        for (x, keep) in t.keep.iter().enumerate() {
            let (open, more): (Vec<bool>, Vec<RawTurn>) = match keep {
                Keep::All => continue,
                Keep::Open(open, more) => (open.clone(), more.clone()),
                Keep::Among(l) => (vec![false; acts[x].len()], l.clone()),
                Keep::Only(l) => (vec![false; acts[x].len()], l.iter().map(|m| m.0).collect()),
            };
            if open.iter().all(|o| !o) && more.is_empty() {
                continue;
            }
            let mut says: Vec<Option<bool>> = (0..acts[x].len()).map(|i| open.get(i).copied()).collect();
            for m in &more {
                match acts[x].iter().position(|a| a.turn() == *m) {
                    Some(i) => says[i] = Some(true),
                    None => {
                        // (the network does not tell aims apart: its share is that of its kind)
                        let kind = class_of(m);
                        let prior = acts[x].iter().filter(|a| class_of(&a.turn()) == kind).map(|a| a.prior).fold(0.0, f32::max).max(0.2 / acts[x].len() as f32);
                        let Some(act) = Act::new(m, prior) else { continue };
                        acts[x].push(act);
                        says.push(Some(true));
                    }
                }
            }
            self.says[x] = says;
        }
        self.put(acts);
        true
    }
}

/// The copies of `Search::lead`, added to a root's lists.
"""),
])
edit('crates/gpusearch/src/flow.rs',[
("use victris_engine::pvsearch::{aims_of, earned, lead_turns, widen, Act, PvConfig};","use victris_engine::pvsearch::{aims_of, earned, lead_turns, widen, Act, Guide, PvConfig, Ruled};"),
("""    /// lines through the root when it last got shots ahead
    led: u32,
""","""    /// lines through the root when it last got shots ahead
    led: u32,
    /// A solver at work beside the next search (`pvsearch::Guide`), its word on the root, and the root's lines when it was last
    /// told of them.
    pub guide: Option<std::sync::Arc<Guide>>,
    ruled: Ruled,
    shown: u32,
"""),
("lost: false, led: 0, tidied: 0, pace:","lost: false, led: 0, guide: None, ruled: Ruled::default(), shown: 0, tidied: 0, pace:"),
("""                d.len = d.len & !(0xffff << (16 * x)) | (n as u32) << (16 * x);
                d.hi[x] = n as u32;
            }
        }
    }
""","""                d.len = d.len & !(0xffff << (16 * x)) | (n as u32) << (16 * x);
                d.hi[x] = n as u32;
            }
        }
    }
    /// Shots ahead for the root, as `pvsearch::Search::lead` has them: none of turns that are ruled out.
    fn lead(&mut self, l: &Lead) {
        let mut ruled = std::mem::take(&mut self.ruled);
        self.edit_root(|a| {
            ruled.lift(a);
            let mut lines = Vec::new();
            for x in 0..2 {
                for i in (0..a[x].len()).filter(|i| ruled.out(x, *i)) {
                    lines.push((x, i, a[x][i].n));
                    a[x][i].n = 0;
                }
            }
            lead_turns(l.e, l.cfg, l.root, a);
            lines.into_iter().for_each(|(x, i, n)| a[x][i].n = n);
            ruled.put(a);
        });
        self.ruled = ruled;
    }
    /// Takes in what the solver beside the search has found since, and tells it of the root's lists and lines.
    #[inline]
    fn listen(&mut self) {
        let Some(g) = self.guide.take() else { return };
        let news = g.heard();
        let n = self.visits();
        if !news.is_empty() {
            let mut ruled = std::mem::take(&mut self.ruled);
            self.edit_root(|a| {
                for t in news.iter().filter(|t| t.node == 0) {
                    ruled.hold(a, t);
                }
            });
            self.ruled = ruled;
            // (a turn that is ruled out stands before others that no line has been to yet: all of them are looked at)
            let at = self.root_at();
            let d = &mut self.chip.tree().0[at];
            d.hi = [d.len & 0xffff, d.len >> 16];
        }
        if !news.is_empty() || self.shown == u32::MAX || n.abs_diff(self.shown) >= 512 {
            let l = self.lists();
            g.show([0, 1].map(|x| l[x].iter().map(|a| a.turn()).collect()));
            g.went([0, 1].map(|x| l[x].iter().enumerate().map(|(i, a)| if self.ruled.out(x, i) { 0 } else { a.n }).collect()));
            self.shown = n;
        }
        self.guide = Some(g);
    }
    /// The root's turns of fighter `x` that the solver beside the search has left standing (`pvsearch::Search::settled`).
    pub fn settled(&mut self, x: usize) -> Option<Vec<bool>> {
        let len = self.lists()[x].len();
        self.ruled.settled(x, len)
    }
"""),
("""                    self.led = n;
                    self.edit_root(|a| lead_turns(l.e, l.cfg, l.root, a));
                }
            }
""","""                    self.led = n;
                    self.lead(l);
                }
            }
            self.listen();
"""),
("""        let whole = until.map(|u| u.saturating_duration_since(Instant::now()).as_secs_f64());
        // the oldest batch has been waited for""","""        let whole = until.map(|u| u.saturating_duration_since(Instant::now()).as_secs_f64());
        self.shown = u32::MAX;
        // the oldest batch has been waited for"""),
("""        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        true
""","""        self.ruled = Ruled::default();
        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        true
"""),
("""        self.settle();
        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        Ok(())
""","""        self.settle();
        self.ruled = Ruled::default();
        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        Ok(())
"""),
("""        let (n, l) = (self.visits(), self.lists());
        l.map(|a| earned(cfg, n, &a))
""","""        let (n, mut l) = (self.visits(), self.lists());
        self.ruled.lift(&mut l);
        for x in 0..2 {
            (0..l[x].len()).filter(|i| self.ruled.out(x, *i)).for_each(|i| l[x][i].n = 0);
        }
        l.map(|a| earned(cfg, n, &a))
"""),
])
edit('crates/bot/src/gpuflow.rs',[
("use victris_engine::pvsearch::PvConfig;","use victris_engine::pvsearch::{Guide, PvConfig};"),
("""    /// how much hangs on the move, for `Ways::sharing`
    pub weight: u16,
""","""    /// how much hangs on the move, for `Ways::sharing`
    pub weight: u16,
    /// a solver at work beside the next search (`guide`); a search in waves has none
    pub guide: Option<std::sync::Arc<Guide>>,
"""),
("return ready(Seat { folder, store, map, kept: true, out: 0, by: None, weight: 0, sharing: None }, ways);","return ready(Seat { folder, store, map, kept: true, out: 0, by: None, weight: 0, guide: None, sharing: None }, ways);"),
("ready(Seat { folder, store: free?, map, kept: false, out: 0, by: None, weight: 0, sharing: None }, ways)","ready(Seat { folder, store: free?, map, kept: false, out: 0, by: None, weight: 0, guide: None, sharing: None }, ways)"),
("""    /// for fighter 0
    pub value: f32,
""","""    /// the turns a solver beside the search has left standing, in the same order (`Flow::settled`)
    pub settled: [Option<Vec<bool>>; 2],
    /// for fighter 0
    pub value: f32,
"""),
("""        let whole = tree.run(lines, until, out, &Lead { e, cfg, root: s }).is_ok();
""","""        tree.guided(self.guide.take());
        let whole = tree.run(lines, until, out, &Lead { e, cfg, root: s }).is_ok();
        tree.guided(None);
"""),
("Ok(Found { root: tree.root(), earned: tree.earned(cfg),","Ok(Found { root: tree.root(), settled: tree.settled(), earned: tree.earned(cfg),"),
("""    /// batches or waves so far, and those handed over while it held back
""","""    fn guided(&mut self, g: Option<std::sync::Arc<Guide>>) {
        if let Tree::Flow(f) = self {
            f.guide = g;
        }
    }
    fn settled(&mut self) -> [Option<Vec<bool>>; 2] {
        match self {
            Tree::Flow(f) => [f.settled(0), f.settled(1)],
            Tree::Waves(_) => [None, None],
        }
    }
    /// batches or waves so far, and those handed over while it held back
"""),
])

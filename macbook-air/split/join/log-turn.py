# a word on each turn in the bot's log: what the solver did beside the search. python3 -I log-turn.py FIELD-MARSHAL
import sys
R=sys.argv[1]+'/'
def edit(p, subs):
    s=open(R+p).read()
    for a,b in subs:
        assert s.count(a)==1,(p,s.count(a),a[:90])
        s=s.replace(a,b)
    open(R+p,'w').write(s)
edit('crates/gpusearch/src/flow.rs',[
("""    ruled: Ruled,
    shown: u32,
""","""    ruled: Ruled,
    /// each fighter's turn that had the most lines when it was ruled out
    liked: [Option<usize>; 2],
    shown: u32,
"""),
("ruled: Ruled::default(), shown: 0,","ruled: Ruled::default(), liked: [None; 2], shown: 0,"),
("""            let mut ruled = std::mem::take(&mut self.ruled);
            self.edit_root(|a| {
                for t in news.iter().filter(|t| t.node == 0) {
                    ruled.hold(a, t);
                }
            });
            self.ruled = ruled;
""","""            let mut ruled = std::mem::take(&mut self.ruled);
            let mut liked = self.liked;
            self.edit_root(|a| {
                for t in news.iter().filter(|t| t.node == 0) {
                    let most = [0, 1].map(|x| (0..a[x].len()).filter(|i| !ruled.out(x, *i)).max_by_key(|i| a[x][*i].n));
                    ruled.hold(a, t);
                    for x in 0..2 {
                        if liked[x].is_none_or(|i| !ruled.out(x, i)) {
                            liked[x] = most[x].filter(|i| ruled.out(x, *i));
                        }
                    }
                }
            });
            (self.ruled, self.liked) = (ruled, liked);
"""),
("""    /// The root's turns of fighter `x` that the solver beside the search has left standing""","""    /// Whether the solver beside the search has ruled out the turn of fighter `x` that had the most lines by then.
    pub fn turned(&self, x: usize) -> bool {
        self.liked[x].is_some_and(|i| self.ruled.out(x, i))
    }
    /// The root's turns of fighter `x` that the solver beside the search has left standing"""),
])
s=open(R+'crates/gpusearch/src/flow.rs').read()
assert s.count("        self.ruled = Ruled::default();\n")==2
s=s.replace("        self.ruled = Ruled::default();\n","        (self.ruled, self.liked) = (Ruled::default(), [None; 2]);\n")
open(R+'crates/gpusearch/src/flow.rs','w').write(s)
g=open(R+'crates/bot/src/gpuflow.rs').read()
tree='enum Tree {' in g
edit('crates/bot/src/gpuflow.rs',[
("""    pub settled: [Option<Vec<bool>>; 2],
""","""    pub settled: [Option<Vec<bool>>; 2],
    /// whether it ruled out the turn of each that had the most lines by then (`Flow::turned`)
    pub turned: [bool; 2],
"""),
]+([("settled: tree.settled(),","settled: tree.settled(), turned: tree.turned(),"),("""    /// batches or waves so far, and those handed over while it held back
""","""    fn turned(&self) -> [bool; 2] {
        match self {
            Tree::Flow(f) => [f.turned(0), f.turned(1)],
            Tree::Waves(_) => [false; 2],
        }
    }
    /// batches or waves so far, and those handed over while it held back
""")] if tree else [("settled: [flow.settled(0), flow.settled(1)],","settled: [flow.settled(0), flow.settled(1)], turned: [flow.turned(0), flow.turned(1)],")]))
edit('crates/bot/src/policy.rs',[
("""                    if let Some(b) = &beside {
                        LAST_GUIDED""","""                    if let Some(b) = &beside {
                        let last = b.said().root.last().map(|g| (g.ticks, g.at, g.worth, [g.of[0], g.of[1], g.left[0], g.left[1]]));
                        SOLVER_SAID.with(|l| l.set(Some(SolverSaid { last, changed: f.turned[me] })));
                        LAST_GUIDED"""),
("""thread_local! {
    pub static LAST_GUIDED:""","""/// The same in short, for the log of a match: the last word (ticks, ms since the move began, worth in hp for us, and our and their turns
/// asked about and left), and whether it ruled out the turn of ours that had the most lines by then.
#[derive(Clone, Copy, Debug)]
pub struct SolverSaid {
    pub last: Option<(u32, f64, f64, [usize; 4])>,
    pub changed: bool,
}

thread_local! {
    pub static SOLVER_SAID: std::cell::Cell<Option<SolverSaid>> = const { std::cell::Cell::new(None) };
    pub static LAST_GUIDED:"""),
])
edit('crates/bot/src/session.rs',[
("""        self.last_lines = root_seen.map(|r| r.0 as u64);
""","""        // `store_guide`: what the exact solver beside the search came to
        if let Some(b) = crate::policy::SOLVER_SAID.with(|l| l.take()) {
            line["solver"] = match b.last {
                Some((ticks, ms, worth, [ours, theirs, left, left_theirs])) => json!({ "ticks": ticks, "ms": ms.round(), "worth": (worth * 100.0).round() / 100.0, "turns": [ours, theirs], "left": [left, left_theirs], "changed": b.changed }),
                None => json!({ "ticks": 0 }),
            };
        }
        self.last_lines = root_seen.map(|r| r.0 as u64);
"""),
])

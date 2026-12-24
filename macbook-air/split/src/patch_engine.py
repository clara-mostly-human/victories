import sys
p=sys.argv[1]; t=open(p).read()
def sub(a,b,n=1):
    global t
    assert t.count(a)==n,(t.count(a),a); t=t.replace(a,b)
sub("""    /// a batch came back broken: its answers never will be
    fn failed(&self) -> bool;
""","""    /// a batch came back broken: its answers never will be
    fn failed(&self) -> bool;
    /// chips it reads on, at most `CHIPS`: each has `Batching::deep` batches out at once
    fn chips(&self) -> usize { 1 }
    /// the chip a slot belongs to
    fn chip(&self, _slot: usize) -> usize { 0 }
    /// positions this slot holds, at most `room`
    fn fits(&self, _slot: usize) -> usize { self.room() }
    /// how long a batch takes on a chip, against the others: the next batch goes where it would be back first
    fn cost(&self, _chip: usize) -> f32 { 1.0 }
""")
sub("""/// A position waiting in a batch.
""","""/// Most chips a `Reader` reads on.
pub const CHIPS: usize = 2;

/// When a chip had a batch out: since when it has, and for how long it had before.
#[derive(Default)]
struct Spell { since: Option<std::time::Instant>, had: std::time::Duration }

/// A position waiting in a batch.
""")
sub("""    flying: std::sync::atomic::AtomicUsize,
""","""    /// batches out, by chip
    flying: [std::sync::atomic::AtomicUsize; CHIPS],
    spells: [std::sync::Mutex<Spell>; CHIPS],
    sent_to: [std::sync::atomic::AtomicUsize; CHIPS],
""")
sub("phase: zeros(), flying: AtomicUsize::new(0),","phase: zeros(), flying: Default::default(), spells: Default::default(), sent_to: Default::default(),")
sub("""    /// Sends slot `k` when it is closed""","""    /// Whether any batch is out.
    fn any_out(&self) -> bool {
        self.flying.iter().any(|f| f.load(std::sync::atomic::Ordering::Relaxed) > 0)
    }
    /// Batches out on `chip` before and after one more, or one fewer; keeps its spells.
    fn count(&self, chip: usize, up: bool) {
        use std::sync::atomic::Ordering::SeqCst;
        let mut s = grab(&self.spells[chip]);
        if up {
            if self.flying[chip].fetch_add(1, SeqCst) == 0 { s.since = Some(std::time::Instant::now()); }
        } else if self.flying[chip].fetch_sub(1, SeqCst) == 1 {
            if let Some(t) = s.since.take() { s.had += t.elapsed(); }
        }
    }
    /// A free slot for the next batch: on the chip where it would be back first.
    fn pick(&self, f: &mut Fill) -> Option<usize> {
        if self.r.chips() == 1 { return f.free.pop(); }
        let when = |c: usize| (self.flying[c].load(std::sync::atomic::Ordering::Relaxed) + 1) as f32 * self.r.cost(c);
        let i = (0..f.free.len()).min_by(|a, b| when(self.r.chip(f.free[*a])).total_cmp(&when(self.r.chip(f.free[*b]))))?;
        Some(f.free.swap_remove(i))
    }
    /// Sends slot `k` when it is closed""")
sub("""            self.sent.fetch_add(1, SeqCst);
""","""            self.sent.fetch_add(1, SeqCst);
            self.sent_to[self.r.chip(k)].fetch_add(1, SeqCst);
""")
sub("""        if self.flying.load(SeqCst) >= self.deep { return false; }
        // (a look without the lock would do as well; this one is rare)
        let mut f = grab(&self.fill);
        let Some(k) = f.cur else { return false };
        if f.n < least { return false; }
        self.flying.fetch_add(1, SeqCst);
""","""        if (0..self.r.chips()).all(|c| self.flying[c].load(SeqCst) >= self.deep) { return false; }
        // (a look without the lock would do as well; this one is rare)
        let mut f = grab(&self.fill);
        let Some(k) = f.cur else { return false };
        if f.n < least.min(self.r.fits(k)) || self.flying[self.r.chip(k)].load(SeqCst) >= self.deep { return false; }
        self.count(self.r.chip(k), true);
""")
sub("""                self.flying.fetch_sub(1, SeqCst);
""","""                self.count(self.r.chip(k), false);
""")
sub("if f.cur.is_none() { f.cur = f.free.pop(); f.n = 0; }","if f.cur.is_none() { f.cur = self.pick(&mut f); f.n = 0; }")
sub("""                if f.n == self.r.room() {
                    self.flying.fetch_add(1, SeqCst);
""","""                if f.n == self.r.fits(k) {
                    self.count(self.r.chip(k), true);
""")
sub("""    pub cut: bool,
}
""","""    pub cut: bool,
    /// how long the tree's owner had nothing to do but wait for a batch
    pub waited: std::time::Duration,
    /// by chip: how long it had a batch out, and batches sent to it
    pub had: [std::time::Duration; CHIPS],
    pub sent_to: [usize; CHIPS],
}
""")
sub("if idle > 64 && b.flying.load(Ordering::Relaxed) == 0 { b.close(1); }","if idle > 64 && !b.any_out() { b.close(1); }")
sub("""            let mut strikes = 0u32;
            loop {
""","""            let mut strikes = 0u32;
            // since when there has been nothing to do
            let mut quiet: Option<std::time::Instant> = None;
            loop {
""")
sub("""                    for seen in taken.drain(..) { done += self.land(root, seen, &mut fl); }
                }
                let mut some = 0;
""","""                    if let Some(t) = quiet.take() { waited += t.elapsed(); }
                    for seen in taken.drain(..) { done += self.land(root, seen, &mut fl); }
                }
                let mut some = 0;
""")
sub("""&mut self.pass, &mut self.buf) { idle = 0; strikes = 0; heard = std::time::Instant::now(); continue; }
""","""&mut self.pass, &mut self.buf) { if let Some(t) = quiet.take() { waited += t.elapsed(); } idle = 0; strikes = 0; heard = std::time::Instant::now(); continue; }
""")
sub("""                if played > 0 || some > 0 { idle = 0; continue; }
                idle += 1;
                if idle > 4 && b.flying.load(Ordering::Relaxed) == 0 && b.close(1)""","""                if played > 0 || some > 0 { if let Some(t) = quiet.take() { waited += t.elapsed(); } idle = 0; continue; }
                idle += 1;
                if quiet.is_none() { quiet = Some(std::time::Instant::now()); }
                if idle > 4 && !b.any_out() && b.close(1)""")
sub("let out = b.flying.load(Ordering::Relaxed) > 0;","let out = b.any_out();")
sub("""        let (mut gave_up, mut cut) = (false, false);
""","""        let (mut gave_up, mut cut) = (false, false);
        let mut waited = std::time::Duration::ZERO;
""")
sub("""        Batched { lines: done, batches: b.sent.load(Ordering::Relaxed), gave_up, cut }""","""        let had = [0, 1].map(|c| { let s = grab(&b.spells[c]); s.had + s.since.map(|t| t.elapsed()).unwrap_or_default() });
        Batched { lines: done, batches: b.sent.load(Ordering::Relaxed), gave_up, cut, waited, had, sent_to: [0, 1].map(|c| b.sent_to[c].load(Ordering::Relaxed)) }""")
open(p,"w").write(t)

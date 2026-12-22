//! Positions three ticks from the end, whole with the GPU (`trio.metal`). `deep` does the same
//! from here; what the GPU gives back goes there.

use super::deep::{goal, Seen, Want};
use super::*;

/// A game of three ticks that is with the GPU: which position under others, where it is there,
/// and the position itself, in case it comes back.
pub(super) struct There {
    k: u32,
    node: u32,
    s: Box<Seen>,
    /// how often it found no room there
    again: u32,
}

/// What a list for games of two ticks goes by on the GPU (`list_key` in trio.metal).
pub(super) fn list_word(k: desk::Key) -> u64 {
    debug_assert!(k.1 >> 56 == 0);
    k.1 | (k.0 as u64 + 1) << 56
}

/// The same back.
pub(super) fn list_key(w: u64) -> desk::Key {
    ((w >> 56) as u32 - 1, w & ((1 << 56) - 1))
}

/// Games that waited for pages begin again, so many with a trip.
const AGAIN: usize = 64;

impl Mill<'_> {
    /// False: it has to be led from here.
    pub(super) fn open_trio(&mut self, k: u32, s: &Seen) -> bool {
        let (e, w, x, st) = s;
        if self.trios.is_empty() {
            return false;
        }
        let l = [self.list_of(*w, e, st, *x, 3), self.list_of(*w, e, st, 1 - *x, 3)];
        if l.iter().any(|l| l.n > MOST_TURNS || l.bodies > MOST_BODIES || self.infos[&l.at].groups_there() > MOST_GROUPS) {
            return false;
        }
        let Some(id) = self.free_trios.pop() else { return false };
        let n = self.slot();
        if !self.gpu.put_node(n, e, st, *w, *x, 2, l, true) {
            self.give(n);
            self.free_trios.push(id);
            return false;
        }
        self.kids[k as usize].node = n;
        self.trios[id as usize] = Some(There { k, node: n, s: Box::new(*s), again: 0 });
        self.begin_trio(id);
        true
    }
    fn begin_trio(&mut self, id: u32) {
        let There { k, node, s, .. } = self.trios[id as usize].as_ref().unwrap();
        let (e, _, x, st) = &**s;
        let (q, w) = (&self.kids[*k as usize], &self.known[*k as usize]);
        let start = [0, 1].map(|z| if q.top[z] != NONE { q.top[z] } else { self.best[3][z] });
        let t = Trio {
            node: *node,
            key: q.keys[0],
            other: q.keys[1],
            start,
            cap: match goal(&q.asks) {
                Want::Exact => None,
                Want::Cap(z, t) => Some((z, t)),
            },
            lo: w.lo,
            hi: w.hi,
            near: w.near,
            worth: [(self.h.shot)(e, st, *x, 3), (self.h.shot)(e, st, 1 - *x, 3)],
            hit: [(self.h.hit)(e, st, *x, 3), (self.h.hit)(e, st, 1 - *x, 3)],
            under: self.best[2],
        };
        self.gpu.put_trio(id, &t);
        self.to_trios.push(In3::new(id));
    }

    /// The lists that games of two ticks under them wait for, as far as they are there.
    pub(super) fn lists_for_born(&mut self) {
        for _ in 0..self.parked.len() {
            let (n, s) = self.parked.pop_front().unwrap();
            if self.ask_lists(&s, 2) {
                let l = [self.list_of(s.1, s.0, &s.3, s.2, 2), self.list_of(s.1, s.0, &s.3, 1 - s.2, 2)];
                self.to_trios.push(In3::lists(n, (l[0].n.max(l[1].n) <= MOST_TURNS).then_some(l)));
            } else {
                self.parked.push_back((n, s));
            }
        }
        self.send_jobs();
        for _ in 0..self.parked_pages.len().min(AGAIN) {
            let n = self.parked_pages.pop_front().unwrap();
            self.to_trios.push(In3::lists(n, Some(self.gpu.node_of(n).2)));
        }
    }

    /// What became of them.
    pub(super) fn trios_in(&mut self, s: usize, ms: f64) {
        let b = self.gpu.trios_back(s);
        let o = b.out;
        let (done, needs, made) = (b.done.to_vec(), b.needs.to_vec(), b.made.to_vec());
        let whys: Vec<victris_gpu::trio::Why3> = if self.p.tiles > 0 { done.iter().map(|d| b.whys[d.node() as usize]).collect() } else { Vec::new() };
        self.lists_there(s, &made, o.codes);
        self.n.lists_hard += o.no_list as u64;
        // (MILL_TRIPS=N: what every N-th trip did)
        static EACH: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let each = *EACH.get_or_init(|| std::env::var("MILL_TRIPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
        let head = self.gpu.duos_back(s).head;
        // (MILL_EACH=1: a line for every trip, to see what its time goes by)
        static SAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *SAY.get_or_init(|| std::env::var("MILL_EACH").is_ok()) {
            let (h, o) = (&head, &o);
            eprintln!("EACH {ms:.3} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}", h.rounds, h.cells, h.lines, h.played, h.misses, h.ones, h.mixed, h.games, o.rounds, o.parts, o.passes, o.births, o.cells, o.played, o.misses, o.n_made);
        }
        self.idle_trips = if head.rounds > 0 && head.games == 0 && o.rounds == 0 { self.idle_trips + 1 } else { 0 };
        if each > 0 && (self.n.duo_trips % each == 0 || self.idle_trips == 40) {
            eprintln!("ones of trip {}: {}; forgot {}", self.n.duo_trips, self.gpu.last_ones(s), self.n.forgot);
            eprintln!("trip {}: {head:?}; {} games there, {o:?}, {} parked, {} for pages", self.n.duo_trips, self.trios.len() - self.free_trios.len(), self.parked.len(), self.parked_pages.len());
        }
        assert!(self.idle_trips < 200, "trips that finish nothing");
        self.n.born += o.births as u64;
        self.n.trio_asks += o.asks as u64;
        self.n.trio_told[0] += o.told as u64;
        self.n.trio_told[1] += o.joined as u64;
        self.n.trio_looks += o.passes as u64;
        self.n.trio_cells += o.cells as u64;
        self.n.trio_kids += o.misses as u64;
        self.n.trio_needs += needs.len() as u64;
        self.n.trio_waits[0] += o.no_slot as u64;
        self.n.trio_waits[1] += o.no_page as u64;
        (0..4).for_each(|k| self.n.trio_later[k] += o.later[k] as u64);
        self.n.trio_held = [self.n.trio_held[0] + o.held as u64, self.n.trio_held[1] + o.sought as u64, self.n.trio_held[2] + o.wrong as u64];
        self.n.trio_odd += o.odd as u64;
        for q in needs {
            let (w, x, _) = self.gpu.node_of(q.node);
            let e = self.worlds.iter().find(|q| q.w == Some(w)).unwrap().e;
            let s: Seen = (e, w, x, self.gpu.node(q.node));
            if self.h.check {
                for (seat, key) in [x, 1 - x].into_iter().zip(q.key) {
                    assert_eq!(list_word(self.list_key(w, e, &s.3, seat, 2).0), key, "a list goes by another number there: {:?}", s.3);
                }
            }
            self.parked.push_back((q.node, Box::new(s)));
        }
        for (i, d) in done.into_iter().enumerate() {
            let id = d.node();
            let k = self.trios[id as usize].as_ref().unwrap().k;
            let Some(v) = d.worth() else {
                self.n.trios_hard[(d.why as usize).min(7)] += 1;
                let t = self.trios[id as usize].as_mut().unwrap();
                t.again += 1;
                if d.why == 5 && t.again < 4 {
                    self.begin_trio(id);
                    continue;
                }
                let t = self.trio_gone(id);
                self.open_led(k, &t.s);
                continue;
            };
            if let Some(y) = whys.get(i) {
                self.trio_why(id, y);
            }
            self.n.nodes += 1;
            self.best[3] = d.top;
            let Some((lo, hi)) = d.bound() else {
                self.n.trios[0] += 1;
                self.trio_gone(id);
                self.kid_is(k, v, Some(d.top));
                continue;
            };
            self.n.trios[1] += 1;
            let w = &mut self.known[k as usize];
            (w.lo, w.hi) = (w.lo.max(lo), w.hi.min(hi));
            if w.lo > w.hi {
                // (the last digits)
                let v = (w.lo + w.hi) * 0.5;
                (w.lo, w.hi) = (v, v);
            }
            w.near = v.clamp(w.lo, w.hi);
            let (lo, hi) = (w.lo, w.hi);
            self.write_down(k, lo, hi);
            self.kids[k as usize].top = d.top;
            if self.tell_all(k) {
                // (more is asked of it: all under it is in the table)
                self.begin_trio(id);
                continue;
            }
            self.trio_gone(id);
            self.let_go(k);
        }
    }
    /// What its answer rests on is written down.
    fn trio_why(&mut self, id: u32, y: &victris_gpu::trio::Why3) {
        let t = self.trios[id as usize].as_ref().unwrap();
        let (key, seen) = (self.kids[t.k as usize].keys[0], *t.s);
        let (_, w, x, s) = seen;
        let stand = self.p.holds.then(|| self.stand(&seen, 3));
        for (z, v) in [y.hi, y.lo.map(|v| -v)].into_iter().enumerate() {
            let most = v[0] as f64 + v[1] as f64;
            if most < 500.0 {
                self.n.whys[3 + y.on[z].contains(&!0) as usize] += 1;
                self.why_not[(0..3).map(|t| ((y.on[z][t] == !0) as usize) << t).sum::<usize>()] += 1;
                self.tiles_of(key, z, w, &s, x, 3, most, &y.on[z]);
                if let Some(q) = &stand {
                    let mut on = [!0; super::whys::LONG];
                    on[..3].copy_from_slice(&y.on[z]);
                    self.hold_put(q, z, most, &on);
                }
            }
        }
    }
    fn trio_gone(&mut self, id: u32) -> There {
        let t = self.trios[id as usize].take().unwrap();
        self.free_trios.push(id);
        self.give(t.node);
        self.kids[t.k as usize].node = NONE;
        t
    }
}

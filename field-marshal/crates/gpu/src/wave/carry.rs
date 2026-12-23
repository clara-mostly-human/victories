//! What a solve in waves has come to, for the next one: positions that are known, or known in part, are there from the start, with what is
//! known of them, the plans behind it and the turns their sides were held to play. So a solve can end whenever its room is used up or few of
//! its first positions are left, and the next one goes on from there with others beside those: no position is worked out twice.

use super::*;
use std::collections::HashMap;

const NONE: u32 = u32::MAX;

#[derive(Clone)]
struct Kept {
    state: WvState,
    node: Node,
    key: [u64; 2],
    bounds: [f32; 2],
    ests: [f32; 2],
    aim: u32,
    /// its two `WvPlan`s as they lie there, and where the chances of each are in `Carry::told` (NONE: it stands still)
    plan: [u32; 2 * PLAN],
    told: [u32; 2],
    /// in `Carry::guesses` (NONE: it has none)
    guess: u32,
}
/// (turns by their place in the side's list, which is the same whenever it is made)
#[derive(Clone, Copy)]
struct Turns {
    n: [u8; 2],
    on: [[u16; GUESS]; 2],
}
#[derive(Default)]
pub struct Carry {
    all: Vec<Kept>,
    guesses: Vec<Turns>,
    told: Vec<u16>,
    /// The first positions of that solve, by their key. (There can be more with one key, in other places or pictures: what one is worth goes for
    /// all of them, the turns it was held to play only for itself.)
    roots: HashMap<[u64; 2], Vec<u32>>,
}
impl Carry {
    pub fn len(&self) -> usize {
        self.all.len()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    pub fn bytes(&self) -> usize {
        self.all.len() * std::mem::size_of::<Kept>() + self.guesses.len() * std::mem::size_of::<Turns>() + 2 * self.told.len()
    }
}

fn slot(k: u64) -> usize {
    (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize
}

impl LastGpu {
    /// How much of each kind of room is given out: positions, last ticks, strips, cells, shots looked at by themselves, chances, guesses, turns.
    pub fn wave_used(&self, room: &Room) -> [f32; 8] {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let of = |a: u32, b: u32| a as f32 / b.max(1) as f32;
        [of(h.nodes, h.nmid), of(h.lasts, h.nmax - h.nmid), of(h.strips, h.smax), of(h.cused, h.cmax), of(h.xgiven, h.xmax), of(h.heap, h.heap_max), of(h.guesses, h.gmax), of(self.held_turns as u32, room.turns as u32)]
    }

    /// (WAVE_CROSS) Plans that are nowhere in the first tick and do not dash either: by from before or new, ticks to go, side, and whether their turns are known.
    fn wave_nowhere(&self, when: &str) {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let n = h.nodes as usize;
        let nodes = &self.buf_of::<Node>(0, V_NODES, n)[..n];
        let fields = &self.buf_of::<u16>(0, V_FIELDS, h.heap as usize)[..];
        let plans = &self.buf_of::<[u32; 2 * PLAN]>(0, V_FIELDS, n)[..n];
        let mut by: std::collections::BTreeMap<(&str, u32, usize, bool), u32> = Default::default();
        let mut all = 0;
        eprintln!("  {when}: heap {} of {}, plans at an odd place {}, with an odd cap {}", h.heap, h.heap_max, (0..2 * n).filter(|k| plans[k / 2][k % 2 * PLAN] % 2 == 1).count(), (0..2 * n).map(|k| plans[k / 2][k % 2 * PLAN] as usize).filter(|p| *p != 0 && fields[p + 12] % 2 == 1).count());
        for i in h.roots as usize..n {
            for z in 0..2 {
                let is = plans[i][z * PLAN] as usize;
                if is == 0 {
                    continue;
                }
                all += 1;
                let far = (fields[is + 2] as usize & 15).min(7);
                let off = is + fields[is + 4] as usize;
                let most = fields[off - 1..off + (2 * far + 1) * (2 * far + 1)].iter().max().copied().unwrap();
                if most < 100 {
                    let o = &nodes[i];
                    let e = by.entry((if i < h.roots as usize + self.restored { "before" } else { "new" }, o.news[5], z, o.odds[z][0] > 0)).or_insert(0);
                    *e += 1;
                    if *e <= 2 {
                        eprintln!("    nowhere: {i} side {z}, {} ticks, at {is} of {}, floor {} far {:x} cap {} made {} n {:?} few {:?} nt {:?} opened {} base {}", o.news[5], h.heap, f32::from_bits(fields[is] as u32 | (fields[is + 1] as u32) << 16), fields[is + 2] as u32 | (fields[is + 3] as u32) << 16, fields[is + 12], o.made, o.n, o.few, o.nt, o.opened, o.base as i32);
                    }
                }
            }
        }
        eprintln!("  {when}: {all} plans, nowhere {by:?}");
    }
    /// After a solve that did not run out of room in the middle of a wave. `open`: which of the first positions are to go on. `share`: of the room,
    /// what may be taken up by it.
    pub fn wave_carry(&self, open: &[bool], share: f32) -> Carry {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let n = h.nodes as usize;
        let nodes = &self.buf_of::<Node>(0, V_NODES, n)[..n];
        let bounds = &self.buf_of::<[f32; 2]>(0, V_BOUNDS, n)[..n];
        let ests = &self.buf_of::<[f32; 2]>(0, V_ESTS, n)[..n];
        let keys = &self.buf_of::<[u64; 2]>(0, V_KEYS, n)[..n];
        let states = &self.buf_of::<WvState>(0, V_STATES, n)[..n];
        let asks = &self.buf_of::<[u32; 4]>(0, V_ASKS, n)[..n];
        let strips = &self.buf_of::<[u32; 4]>(0, V_STRIPS, h.strips as usize)[..];
        let cells = &self.buf_of::<Cell>(0, V_CELLS, h.cused as usize)[..];
        let fields = &self.buf_of::<u16>(0, V_FIELDS, h.heap as usize)[..];
        let plans = &self.buf_of::<[u32; 2 * PLAN]>(0, V_FIELDS, n)[..n];
        let most = (h.nmid as f32 * share) as usize;
        let most_told = ((h.heap_max - h.lasts_at) as usize - LAST * (h.nmax - h.nmid) as usize - 2 * TOLD) as f32 * share;
        let most_told = most_told as usize;
        let most_guesses = (h.gmax as f32 * share) as usize;
        let ticks = |i: usize| if i < h.roots as usize { h.depth } else { nodes[i].news[5] };
        let closed = |i: usize| bounds[i][1] - bounds[i][0] <= h.eps * (1.0 + 0.8 * (ticks(i) as f32 - 2.0));

        // (WAVE_CROSS: a floor over its ceiling is a fault; those with the fewest ticks to go are nearest to it)
        if std::env::var("WAVE_CROSS").is_ok() {
            let mut bad: Vec<(u32, u32)> = (0..n).filter(|i| bounds[*i][0] > bounds[*i][1] + 0.02).map(|i| (ticks(i), i as u32)).collect();
            bad.sort();
            let restored = h.roots as usize + self.restored;
            let mut by = [[0; 2]; 17];
            for b in &bad {
                by[b.0 as usize][(b.1 as usize >= restored) as usize] += 1;
            }
            eprintln!("floors over ceilings: {}, by ticks (from before, new): {:?}", bad.len(), &by[..=h.depth as usize]);
            for (r, i) in bad.iter().take(6) {
                let q = &nodes[*i as usize];
                eprintln!("  {i} ({}), {r} ticks: {:?} key {:x?} first {} wide {} base {} opened {} kin {} made {} shots {} frost {} base's {:?}", if (*i as usize) < restored { "from before" } else { "new" }, bounds[*i as usize], keys[*i as usize], q.first, q.wide, q.base as i32, q.opened, q.kin as i32, q.made, states[*i as usize].n_proj, states[*i as usize].n_areas, bounds.get(q.base as usize));
            }
        }
        if std::env::var("WAVE_CROSS").is_ok() {
            self.wave_nowhere("at the end");
        }
        let mut to = Carry::default();
        let mut at = vec![NONE; n];
        let mut from: Vec<u32> = Vec::new();
        // From the first positions down through all that is not known well enough yet, to what it leads to.
        let mut take = |i: usize, to: &mut Carry, from: &mut Vec<u32>| {
            if at[i] != NONE || to.all.len() >= most || to.told.len() >= most_told || to.guesses.len() >= most_guesses {
                return;
            }
            at[i] = to.all.len() as u32;
            from.push(i as u32);
            let mut k = Kept { state: states[i], node: nodes[i], key: keys[i], bounds: bounds[i], ests: ests[i], aim: asks[i][3], plan: if i < h.roots as usize { [0; 2 * PLAN] } else { plans[i] }, told: [NONE; 2], guess: NONE };
            // (a first position has no plan: what lies there is of a solve before)
            for z in 0..2 {
                let is = k.plan[z * PLAN] as usize;
                if is != 0 {
                    let cap = fields[is + 12] as usize;
                    k.told[z] = to.told.len() as u32;
                    to.told.extend_from_slice(&fields[is..is + cap]);
                }
            }
            if k.node.made != 0 && k.node.news[7] != 0 && (i < h.roots as usize || !closed(i)) {
                let g = self.guess(i as u32);
                let mut t = Turns { n: [0; 2], on: [[0; GUESS]; 2] };
                for z in 0..2 {
                    let n = k.node.n[z] as usize;
                    let last = g.used[z][..n].iter().max().copied().unwrap_or(0);
                    for j in (0..n).filter(|j| g.used[z][*j] == last) {
                        t.on[z][t.n[z] as usize] = g.on[z][j];
                        t.n[z] += 1;
                    }
                }
                if t.n[0] > 0 && t.n[1] > 0 {
                    k.guess = to.guesses.len() as u32;
                    to.guesses.push(t);
                }
            }
            to.all.push(k);
        };
        for (i, _) in open.iter().enumerate().filter(|o| *o.1) {
            let was = to.all.len();
            take(i, &mut to, &mut from);
            if to.all.len() > was {
                to.roots.entry(keys[i]).or_default().push(was as u32);
            }
        }
        let mut next = 0;
        while next < from.len() {
            let i = from[next] as usize;
            next += 1;
            if closed(i) && i >= h.roots as usize {
                continue;
            }
            let q = &nodes[i];
            if q.base != NONE {
                take(q.base as usize, &mut to, &mut from);
            }
            if q.made == 0 || q.news[7] == 0 {
                continue;
            }
            let g = self.guess(i as u32);
            for z in 0..2 {
                for j in (0..q.n[z] as usize).filter(|j| q.fresh[z] >> j & 1 == 0 && g.strip[z][*j] != NONE) {
                    let of = strips[g.strip[z][j] as usize][2] as usize;
                    for c in &cells[of..of + (q.few[1 - z] + q.xdone[1 - z]) as usize] {
                        if c.child < h.nmid && (c.child as usize) < n {
                            take(c.child as usize, &mut to, &mut from);
                        }
                    }
                }
            }
        }
        // (where the others are now)
        for k in &mut to.all {
            if k.node.base != NONE {
                k.node.base = at[k.node.base as usize];
            }
        }
        to
    }

    /// After `wave_open`: puts there what the solve before has left. How many positions, and which of the first ones it had begun with.
    pub fn wave_restore(&mut self, c: &Carry) -> (usize, usize) {
        let h = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
        let first = h.nodes;
        let n = h.nmax as usize;
        let nodes = self.buf_of::<Node>(0, V_NODES, h.nmid as usize);
        let bounds = self.buf_of::<[f32; 2]>(0, V_BOUNDS, n);
        let ests = self.buf_of::<[f32; 2]>(0, V_ESTS, n);
        let keys = self.buf_of::<[u64; 2]>(0, V_KEYS, n);
        let states = self.buf_of::<WvState>(0, V_STATES, n);
        let asks = self.buf_of::<[u32; 4]>(0, V_ASKS, h.nmid as usize);
        let plans = self.buf_of::<[u32; 2 * PLAN]>(0, V_FIELDS, h.nmid as usize);
        let fields = self.buf_of::<u16>(0, V_FIELDS, h.heap_max as usize);
        let table = self.buf_of::<u32>(0, V_TABLE, h.mask as usize + 1);
        let many = c.all.len().min((h.nmid - first) as usize);
        let begin = |i: usize, g: &Turns| -> bool {
            let Some(to) = self.new_guess(i as u32) else { return false };
            let q = &mut self.buf_of::<Node>(0, V_NODES, i + 1)[i];
            for z in 0..2 {
                let n = g.n[z] as usize;
                to.on[z] = g.on[z];
                to.used[z] = [0; GUESS];
                to.mix[z] = [0.0; GUESS];
                to.strip[z] = [NONE; GUESS];
                q.n[z] = n as u16;
                q.fresh[z] = ((1u64 << n) - 1) as u32;
            }
            q.made = 1;
            q.hope = [1000.0, -1000.0];
            true
        };
        let mut known = 0;
        for i in 0..first as usize {
            let Some(l) = c.roots.get(&keys[i]) else { continue };
            let its = l.iter().map(|k| &c.all[*k as usize]).find(|k| k.state.same(&states[i]) && k.state.pic == states[i].pic);
            let k = its.unwrap_or(&c.all[l[0] as usize]);
            (bounds[i], ests[i], asks[i][3]) = (k.bounds, k.ests, k.aim);
            if its.is_some() && k.guess != NONE {
                begin(i, &c.guesses[k.guess as usize]);
            }
            known += 1;
        }
        for (i, k) in c.all[..many].iter().enumerate() {
            let at = first as usize + i;
            (states[at], keys[at], bounds[at], ests[at]) = (k.state, k.key, k.bounds, k.ests);
            asks[at] = [i32::MAX as u32, i32::MIN as u32, 0, k.aim];
            let o = &k.node;
            let ticks = if c.roots.contains_key(&k.key) { h.depth } else { o.news[5] };
            nodes[at] = Node {
                base: if o.base < many as u32 { first + o.base } else { NONE },
                veil: o.veil,
                opened: 0,
                kin: NONE,
                kin_key: o.kin_key,
                timers: o.timers,
                kin_pic: o.kin_pic,
                wide: o.wide,
                first: o.first,
                calls: o.calls,
                best: o.best,
                odds: o.odds,
                news: [0, 0, 0, 0, 0, ticks, 1, 0],
                ..Default::default()
            };
            plans[at] = k.plan;
            for z in 0..2 {
                if k.told[z] == NONE {
                    continue;
                }
                let is = k.told[z] as usize;
                let cap = c.told[is + 12] as usize;
                assert!(cap % 2 == 0 && h.heap % 2 == 0, "plans lie at even places");
                let to = h.heap as usize;
                assert!(to + cap <= h.heap_max as usize, "room for plans");
                fields[to..to + cap].copy_from_slice(&c.told[is..is + cap]);
                plans[at][z * PLAN] = to as u32;
                h.heap += cap as u32;
            }
            if k.guess != NONE {
                begin(at, &c.guesses[k.guess as usize]);
            }
            // (nothing leads to a first position)
            if c.roots.contains_key(&k.key) {
                continue;
            }
            let mut s = slot(k.key[0]);
            while table[s & h.mask as usize] != 0 {
                s += 1;
            }
            table[s & h.mask as usize] = at as u32 + 1;
        }
        // (those that were worked on by themselves, on the list of the one without what is in the air)
        for (i, k) in c.all[..many].iter().enumerate() {
            let at = first as usize + i;
            let base = nodes[at].base;
            if base != NONE && k.node.opened != 0 {
                nodes[at].opened = 1;
                nodes[at].next = nodes[base as usize].next;
                nodes[base as usize].next = at as u32 + 1;
                nodes[base as usize].many += 1;
            }
        }
        // (and kin find each other as `wave_kin2` has it)
        const KIN: u32 = 0x4000_0000;
        for (i, k) in c.all[..many].iter().enumerate().filter(|k| k.1.node.kin != NONE) {
            let at = first as usize + i;
            let key = k.node.kin_key;
            let mut s = slot((key[1] as u64) << 32 | key[0] as u64);
            let head = loop {
                let v = &mut table[s & h.mask as usize];
                if *v == 0 {
                    *v = (at as u32 + 1) | KIN;
                    break at;
                }
                if *v & KIN != 0 && nodes[(*v & !KIN) as usize - 1].kin_key == key {
                    break (*v & !KIN) as usize - 1;
                }
                s += 1;
            };
            nodes[at].kin = head as u32;
            nodes[at].kin_next = nodes[head].kin_first;
            nodes[head].kin_first = at as u32 + 1;
        }
        h.nodes = first + many as u32;
        self.restored = many;
        if std::env::var("WAVE_CROSS").is_ok() {
            self.wave_nowhere("put there");
        }
        (many, known)
    }
}

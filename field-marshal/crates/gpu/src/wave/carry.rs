//! What a solve in waves has come to, for the next one: positions that are known, or known in part, are there from the start, with what is
//! known of them, the plans behind it and the turns their sides were held to play. So a solve can end whenever its room is used up or few of
//! its first positions are left, and the next one goes on from there with others beside those: no position is worked out twice.

use super::*;
use std::collections::HashMap;

const NONE: u32 = u32::MAX;
/// Threads that copy what is kept.
const CARRIERS: usize = 4;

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
    /// what it leads to, in `Carry::kids`: from where on, and how many
    kids: [u32; 2],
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
    /// (by their place in `all`)
    kids: Vec<u32>,
    /// The first positions of that solve, by their key. (There can be more with one key, in other places or pictures: what one is worth goes for
    /// all of them, the turns it was held to play only for itself.)
    roots: HashMap<[u64; 2], Vec<u32>>,
    /// not all of it had room
    pub cut: bool,
}
impl Carry {
    pub fn len(&self) -> usize {
        self.all.len()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    pub fn bytes(&self) -> usize {
        self.all.len() * std::mem::size_of::<Kept>() + self.guesses.len() * std::mem::size_of::<Turns>() + 2 * self.told.len() + 4 * self.kids.len()
    }
}

/// Has a position begin with those turns: all of them still to be played out.
fn start(q: &mut Node, to: &mut Guess, g: &Turns) {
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
    /// `part`: what there is room for will do; else, if there is not room for all of it, nothing is kept (and `cut` says so).
    pub fn wave_carry(&self, open: &[bool], share: f32, part: bool, before: &Carry) -> Carry {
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
        let cut = std::cell::Cell::new(false);
        // (which, where the chances of its two plans go, and its turns)
        let mut from: Vec<(u32, [u32; 2], u32)> = Vec::new();
        let (mut told, mut guesses) = (0usize, 0usize);
        // From the first positions down through all that is not known well enough yet, to what it leads to.
        let mut take = |i: usize, from: &mut Vec<(u32, [u32; 2], u32)>| {
            if at[i] != NONE {
                return;
            }
            if from.len() >= most || told >= most_told || guesses >= most_guesses {
                cut.set(true);
                return;
            }
            at[i] = from.len() as u32;
            let mut k = (i as u32, [NONE; 2], NONE);
            // (a first position has no plan: what lies there is of a solve before)
            for z in (0..2).filter(|z| i >= h.roots as usize && plans[i][z * PLAN] != 0) {
                k.1[z] = told as u32;
                told += fields[plans[i][z * PLAN] as usize + 12] as usize;
            }
            if nodes[i].made != 0 && nodes[i].news[7] != 0 && (i < h.roots as usize || !closed(i)) {
                k.2 = guesses as u32;
                guesses += 1;
            }
            from.push(k);
        };
        for (i, _) in open.iter().enumerate().filter(|o| *o.1) {
            let was = from.len();
            take(i, &mut from);
            if from.len() > was {
                to.roots.entry(keys[i]).or_default().push(was as u32);
            }
        }
        // What a position leads to by the turns it is held to play: `now`: only those of its last mix, or what it led to in the solve before if
        // it has not been worked on in this one.
        let guess_at = |i: usize| unsafe { &*((nodes.as_ptr() as *const u8).add((4 * i + nodes[i].news[7] as usize) * 64) as *const Guess) };
        let first = h.roots as usize;
        let leads = |i: usize, now: bool, to: &mut Vec<u32>| {
            let q = &nodes[i];
            to.clear();
            if q.made != 0 && q.news[7] != 0 {
                let g = guess_at(i);
                for z in 0..2 {
                    let many = q.n[z] as usize;
                    let last = g.used[z][..many].iter().max().copied().unwrap_or(0);
                    for j in (0..many).filter(|j| q.fresh[z] >> j & 1 == 0 && g.strip[z][*j] != NONE && (g.used[z][*j] == last) == now) {
                        let of = strips[g.strip[z][j] as usize][2] as usize;
                        to.extend(cells[of..of + (q.few[1 - z] + q.xdone[1 - z]) as usize].iter().map(|c| c.child).filter(|c| *c < h.nmid && (*c as usize) < n));
                    }
                }
                if q.fresh == [0; 2] || now {
                    return;
                }
            }
            if !now && i >= first && i - first < before.all.len() {
                let [at, n] = before.all[i - first].kids;
                to.extend(before.kids[at as usize..(at + n) as usize].iter().map(|k| k + first as u32));
            }
        };
        let mut some = Vec::new();
        let mut needed = 0;
        for now in [true, false] {
            let mut next = 0;
            while next < from.len() && (part || !now || !cut.get()) {
                let i = from[next].0 as usize;
                next += 1;
                if closed(i) && i >= first {
                    continue;
                }
                let q = &nodes[i];
                if q.base != NONE {
                    take(q.base as usize, &mut from);
                }
                if now || next > needed {
                    leads(i, true, &mut some);
                    some.iter().for_each(|k| take(*k as usize, &mut from));
                }
                if !now {
                    leads(i, false, &mut some);
                    some.iter().for_each(|k| take(*k as usize, &mut from));
                }
            }
            // (what they led to before is taken as far as there is room for it: nothing hangs on it now)
            if now && cut.get() && !part {
                return Carry { cut: true, ..Default::default() };
            }
            if cut.get() {
                break;
            }
            needed = from.len();
        }
        to.cut = cut.get() && part;
        // (and what is known of them, by a few threads)
        let blank = Turns { n: [0; 2], on: [[0; GUESS]; 2] };
        (to.told, to.guesses) = (vec![0; told], vec![blank; guesses]);
        to.all.reserve_exact(from.len());
        const AT_ONCE: usize = 8192;
        let (mut all, mut told, mut guesses) = (&mut to.all.spare_capacity_mut()[..from.len()], &mut to.told[..], &mut to.guesses[..]);
        let mut parts = Vec::new();
        for c in from.chunks(AT_ONCE) {
            let sizes = [c.iter().map(|k| (0..2).filter(|z| k.1[*z] != NONE).map(|z| fields[plans[k.0 as usize][z * PLAN] as usize + 12] as usize).sum::<usize>()).sum::<usize>(), c.iter().filter(|k| k.2 != NONE).count()];
            let (a, b) = std::mem::take(&mut all).split_at_mut(c.len());
            all = b;
            let (t, b) = std::mem::take(&mut told).split_at_mut(sizes[0]);
            told = b;
            let (g, b) = std::mem::take(&mut guesses).split_at_mut(sizes[1]);
            guesses = b;
            parts.push((c, a, t, g));
        }
        let parts = std::sync::Mutex::new(parts.into_iter().enumerate().collect::<Vec<_>>());
        let kids_of = std::sync::Mutex::new(vec![Vec::new(); from.len().div_ceil(AT_ONCE)]);
        let work = || {
            let mut some = Vec::new();
            while let Some((part, (c, a, t, g))) = { let p = parts.lock().unwrap().pop(); p } {
                let (mut t_at, mut g_at) = (0, 0);
                let mut kids: Vec<u32> = Vec::new();
                for (k, a) in c.iter().zip(a) {
                    let i = k.0 as usize;
                    let mut node = nodes[i];
                    if node.base != NONE {
                        node.base = at[node.base as usize];
                    }
                    for z in (0..2).filter(|z| k.1[*z] != NONE) {
                        let is = plans[i][z * PLAN] as usize;
                        let cap = fields[is + 12] as usize;
                        t[t_at..t_at + cap].copy_from_slice(&fields[is..is + cap]);
                        t_at += cap;
                    }
                    if k.2 != NONE {
                        let (own, turns) = (guess_at(i), &mut g[g_at]);
                        g_at += 1;
                        for z in 0..2 {
                            // (those of its last mix first)
                            let n = node.n[z] as usize;
                            let last = own.used[z][..n].iter().max().copied().unwrap_or(0);
                            for j in (0..n).filter(|j| own.used[z][*j] == last).chain((0..n).filter(|j| own.used[z][*j] != last)) {
                                turns.on[z][turns.n[z] as usize] = own.on[z][j];
                                turns.n[z] += 1;
                            }
                        }
                    }
                    let plan = if i < h.roots as usize { [0; 2 * PLAN] } else { plans[i] };
                    let at_kids = kids.len();
                    if i < first || !closed(i) {
                        for now in [true, false] {
                            leads(i, now, &mut some);
                            kids.extend(some.iter().map(|k| at[*k as usize]).filter(|k| *k != NONE));
                        }
                        kids[at_kids..].sort_unstable();
                        let mut to = at_kids;
                        for k in at_kids..kids.len() {
                            if k == at_kids || kids[k] != kids[k - 1] {
                                kids[to] = kids[k];
                                to += 1;
                            }
                        }
                        kids.truncate(to);
                    }
                    a.write(Kept { state: states[i], node, key: keys[i], bounds: bounds[i], ests: ests[i], aim: asks[i][3], plan, told: k.1, guess: k.2, kids: [at_kids as u32, (kids.len() - at_kids) as u32] });
                }
                kids_of.lock().unwrap()[part] = kids;
            }
        };
        std::thread::scope(|s| {
            for _ in 1..CARRIERS {
                s.spawn(work);
            }
            work();
        });
        // (every one of them is written)
        unsafe { to.all.set_len(from.len()) };
        for (all, kids) in to.all.chunks_mut(AT_ONCE).zip(kids_of.into_inner().unwrap()) {
            all.iter_mut().for_each(|k| k.kids[0] += to.kids.len() as u32);
            to.kids.extend(kids);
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
        let nodes_ptr = self.buf_of::<u8>(0, V_NODES, h.nmid as usize * std::mem::size_of::<Node>() + h.gmax as usize * std::mem::size_of::<Guess>()).as_mut_ptr();
        let mut known = 0;
        for i in 0..first as usize {
            let Some(l) = c.roots.get(&keys[i]) else { continue };
            let its = l.iter().map(|k| &c.all[*k as usize]).find(|k| k.state.same(&states[i]) && k.state.pic == states[i].pic);
            let k = its.unwrap_or(&c.all[l[0] as usize]);
            (bounds[i], ests[i], asks[i][3]) = (k.bounds, k.ests, k.aim);
            if its.is_some() && k.guess != NONE && c.guesses[k.guess as usize].n.iter().all(|n| *n > 0) {
                if let Some(to) = self.new_guess(i as u32) {
                    start(&mut nodes[i], to, &c.guesses[k.guess as usize]);
                }
            }
            known += 1;
        }
        // (their chances lie one after the other: they go there as they are)
        let (heap, begun) = (h.heap as usize, h.guesses as usize);
        assert!(heap % 2 == 0 && c.told.len() % 2 == 0 && heap + c.told.len() <= h.heap_max as usize, "room for plans");
        assert!(begun + c.guesses.len() <= h.gmax as usize, "room for turns");
        h.heap += c.told.len() as u32;
        h.guesses += c.guesses.len() as u32;
        let (nmid, depth) = (h.nmid, h.depth);
        const AT_ONCE: usize = 8192;
        let n0 = first as usize;
        let mut parts: Vec<_> = c.all[..many].chunks(AT_ONCE).zip(states[n0..n0 + many].chunks_mut(AT_ONCE)).zip(keys[n0..n0 + many].chunks_mut(AT_ONCE)).zip(bounds[n0..n0 + many].chunks_mut(AT_ONCE)).zip(ests[n0..n0 + many].chunks_mut(AT_ONCE)).zip(asks[n0..n0 + many].chunks_mut(AT_ONCE)).zip(nodes[n0..n0 + many].chunks_mut(AT_ONCE)).zip(plans[n0..n0 + many].chunks_mut(AT_ONCE)).enumerate().map(|(n, p)| Err::<(&[u16], &mut [u16]), _>((n * AT_ONCE, p))).collect();
        parts.extend(c.told.chunks(1 << 22).zip(fields[heap..heap + c.told.len()].chunks_mut(1 << 22)).map(Ok));
        let guesses = nodes_ptr as usize;
        let parts = std::sync::Mutex::new(parts);
        let work = || {
            while let Some(p) = { let p = parts.lock().unwrap().pop(); p } {
                let (from, (((((((kept, states), keys), bounds), ests), asks), nodes), plans)) = match p {
                    Ok((from, to)) => {
                        to.copy_from_slice(from);
                        continue;
                    }
                    Err(p) => p,
                };
                for (i, k) in kept.iter().enumerate() {
                    let at = n0 + from + i;
                    (states[i], keys[i], bounds[i], ests[i]) = (k.state, k.key, k.bounds, k.ests);
                    asks[i] = [i32::MAX as u32, i32::MIN as u32, 0, k.aim];
                    let o = &k.node;
                    let ticks = if c.roots.contains_key(&k.key) { depth } else { o.news[5] };
                    nodes[i] = Node {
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
                    plans[i] = k.plan;
                    for z in (0..2).filter(|z| k.told[*z] != NONE) {
                        plans[i][z * PLAN] = (heap + k.told[z] as usize) as u32;
                    }
                    if k.guess != NONE {
                        let g = &c.guesses[k.guess as usize];
                        if g.n[0] > 0 && g.n[1] > 0 {
                            nodes[i].news[7] = (nmid - at as u32) * 4 + (begun as u32 + k.guess) * 11;
                            // (each has its own, behind all positions in the same buffer)
                            let to = unsafe { &mut *((guesses + (4 * at + nodes[i].news[7] as usize) * 64) as *mut Guess) };
                            start(&mut nodes[i], to, g);
                        }
                    }
                }
            }
        };
        std::thread::scope(|s| {
            for _ in 1..CARRIERS {
                s.spawn(work);
            }
            work();
        });
        for i in 0..many {
            // (nothing leads to a first position)
            let key = keys[n0 + i];
            if c.roots.contains_key(&key) {
                continue;
            }
            let mut s = slot(key[0]);
            while table[s & h.mask as usize] != 0 {
                s += 1;
            }
            table[s & h.mask as usize] = (n0 + i) as u32 + 1;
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

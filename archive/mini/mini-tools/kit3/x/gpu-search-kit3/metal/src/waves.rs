//! The learned search in waves (`tree.h`): the tree in buffers that the graphics chip works on, or, on any machine, the same
//! steps as C++.

use crate::*;
use victris_engine::pvnet::{Inputs, Pass, PvNet};
use victris_engine::state::State;
use victris_engine::RawTurn;

pub const NONE: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAct { pub code: u32, pub prior: f32, pub n: u32, pub w: f32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GNode { pub parent: u32, pub pair: u32, pub n: u32, pub w: f32, pub v: f32, pub acts: [u32; 2], pub len: u32, pub hi: [u32; 2], pub q: u32, pub place: u32, pub weave: u32, pub result: u32, pub salt: u32, pub spare: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GLine { pub node: u32, pub rank: u32, pub pair: u32, pub len: u32, pub state: u32, pub value: f32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GCfg { pub c: f32, pub even: f32, pub fpu: f32, pub cap: f32, pub width: u32, pub first: u32, pub depth: u32, pub spare: u32, pub pair_n: u32, pub seq: u32, pub max_nodes: u32, pub max_acts: u32, pub hash_mask: u32, pub claim_mask: u32, pub root: u32, pub stop: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GCount { pub wave: u32, pub n_nodes: u32, pub n_acts: u32, pub n_new: u32, pub n_leaves: u32, pub wide: u32, pub lines: u32, pub capped: u32, pub met: u32, pub deep: u32, pub bad: u32, pub waves: u32, pub too_deep: u32, pub fills: u32, pub seqs: u32, pub levels: u32 }

pub const A_ALL: usize = 81 * 12 + 21;

/// How a search picks and how much it may hold.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// lines of a wave
    pub width: usize,
    /// lines of the first wave at an empty root; the next ones take half as many as there are so far, up to `width`
    pub first: usize,
    /// a position lets on at most 1 + `cap` x its lines so far in one wave (0: any number)
    pub cap: f32,
    /// positions with fewer lines than this, and any with at most `seq` lines of the wave, pick them one after another and count
    /// a line under way with the average of the pair it took
    pub pair_n: u32,
    pub seq: u32,
    pub max_nodes: usize,
    pub c: f32, pub even: f32, pub fpu: f32, pub depth: u32,
}
impl Default for How {
    fn default() -> How { How { width: 512, first: 32, cap: 0.25, pair_n: 64, seq: 4, max_nodes: 400_000, c: 1.5, even: 0.05, fpu: 0.2, depth: 80 } }
}
/// turns there is room for, a position (both fighters)
pub const ACTS: usize = 44;




#[repr(C)]
pub(crate) struct RawTrees { cfg: *const GCfg, count: *mut GCount, args: *mut u32, nodes: *mut GNode, pos: *mut GPos, acts: *mut GAct, hash: *mut u32, claims: *mut u32, lines: *mut GLine, path: *mut u32, lists: *mut u32, picks: *mut u32 }

extern "C" {
    static mut gs_h1: i32;
    static mut gs_h2: i32;
    fn gs_tree_sizes(k: i32) -> u32;
    fn gs_plant(w: *const RawTables, t: *const RawTrees, idx: *mut u16, val: *mut f32, cnt: *mut u16);
    fn gs_down(w: *const RawTables, t: *const RawTrees, idx: *mut u16, val: *mut f32, cnt: *mut u16);
    fn gs_up(w: *const RawTables, t: *const RawTrees, aim: *const GAims, out: *const f32);
}

/// The sizes of a tree's buffers, in items.
pub fn sizes(how: &How) -> (GCfg, [usize; 12]) {
    let (w, n) = (how.width, how.max_nodes);
    let hash = (2 * n).next_power_of_two();
    let claims = (64 * w).next_power_of_two();
    let cfg = GCfg { c: how.c, even: how.even, fpu: how.fpu, cap: how.cap, width: w as u32, first: how.first as u32, depth: how.depth, spare: 0, pair_n: how.pair_n, seq: how.seq, max_nodes: n as u32, max_acts: (n * ACTS) as u32, hash_mask: hash as u32 - 1, claim_mask: claims as u32 - 1, root: 0, stop: u32::MAX };
    (cfg, [1, 1, A_ALL, n, n, n * ACTS, hash, claims, w, w * how.depth as usize * 2, 6 * w, 3 * w])
}

/// The search with every step on this processor.
pub struct OnCpu<'a> {
    net: &'a PvNet,
    pub t: Tables,
    pub aim: GAims,
    pub cfg: GCfg,
    pub count: GCount,
    args: Vec<u32>, pub nodes: Vec<GNode>, pub pos: Vec<GPos>, pub acts: Vec<GAct>, hash: Vec<u32>, claims: Vec<u32>, pub lines: Vec<GLine>, pub path: Vec<u32>, lists: Vec<u32>, picks: Vec<u32>,
    idx: Vec<u16>, val: Vec<f32>, cnt: Vec<u16>, out: Vec<f32>,
    x: Inputs, p: Pass,
    /// reads the batch in place of the processor's own network: (inputs, values, how many a view, views, the numbers)
    pub reader: Option<Box<dyn FnMut(&[u16], &[f32], &[u16], usize, &mut [f32]) + 'a>>,
}

impl<'a> OnCpu<'a> {
    pub fn new(net: &'a PvNet, t: Tables, how: &How) -> OnCpu<'a> {
        let z = [std::mem::size_of::<GAct>(), std::mem::size_of::<GNode>(), std::mem::size_of::<GLine>(), std::mem::size_of::<GCfg>(), std::mem::size_of::<GCount>()];
        assert!(cpu::sizes_agree() && z.iter().enumerate().all(|(i, z)| unsafe { gs_tree_sizes(i as i32) } as usize == *z), "a struct is laid out otherwise in C++");
        assert!(net.n_in == victris_engine::pvnet::IN, "a network of today's inputs");
        let (cfg, s) = sizes(how);
        let v = 2 * how.width.max(1);
        unsafe { (gs_h1, gs_h2) = (net.h1 as i32, net.h2 as i32) };
        OnCpu { net, t, aim: GAims::default(), cfg, count: GCount::default(), args: vec![0; s[2]], nodes: vec![GNode::default(); s[3]], pos: vec![GPos::default(); s[4]], acts: vec![GAct::default(); s[5]], hash: vec![0; s[6]], claims: vec![0; s[7]], lines: vec![GLine::default(); s[8]], path: vec![0; s[9]], lists: vec![0; s[10]], picks: vec![0; s[11]],
            idx: vec![0; v * CAPIN], val: vec![0.0; v * CAPIN], cnt: vec![0; v], out: vec![0.0; v * OUT], x: Inputs::default(), p: Pass::default(), reader: None }
    }
    fn raw(&mut self) -> RawTrees {
        RawTrees { cfg: &self.cfg, count: &mut self.count, args: self.args.as_mut_ptr(), nodes: self.nodes.as_mut_ptr(), pos: self.pos.as_mut_ptr(), acts: self.acts.as_mut_ptr(), hash: self.hash.as_mut_ptr(), claims: self.claims.as_mut_ptr(), lines: self.lines.as_mut_ptr(), path: self.path.as_mut_ptr(), lists: self.lists.as_mut_ptr(), picks: self.picks.as_mut_ptr() }
    }
    fn read(&mut self) {
        if let Some(r) = &mut self.reader { return r(&self.idx, &self.val, &self.cnt, 2 * self.count.n_leaves as usize, &mut self.out); }
        for v in 0..2 * self.count.n_leaves as usize {
            let n = self.cnt[v] as usize;
            (self.x.n, self.x.n0, self.x.n1) = (n, n, n);
            self.x.idx[..n].copy_from_slice(&self.idx[v * CAPIN..][..n]);
            self.x.val[..n].copy_from_slice(&self.val[v * CAPIN..][..n]);
            self.net.forward(&self.x, &mut self.p);
            self.out[v * OUT] = self.p.g;
            self.out[v * OUT + 1..][..68].copy_from_slice(&self.p.logits);
        }
    }
    /// Forgets the tree and starts one at `s`.
    pub fn plant(&mut self, s: &State) -> Result<(), String> {
        self.hash.fill(0);
        self.claims.fill(0);
        self.count = GCount { n_nodes: 1, ..GCount::default() };
        self.pos[0] = self.t.pack(s)?;
        let (w, t) = (self.t.raw(), self.raw());
        unsafe { gs_plant(&w, &t, self.idx.as_mut_ptr(), self.val.as_mut_ptr(), self.cnt.as_mut_ptr()) };
        self.read();
        let (w, t) = (self.t.raw(), self.raw());
        self.args[81 * 12 + 15] = 0;
        unsafe { gs_up(&w, &t, &self.aim, self.out.as_ptr()) };
        Ok(())
    }
    pub fn wave(&mut self) {
        let (w, t) = (self.t.raw(), self.raw());
        unsafe { gs_down(&w, &t, self.idx.as_mut_ptr(), self.val.as_mut_ptr(), self.cnt.as_mut_ptr()) };
        self.read();
        let (w, t) = (self.t.raw(), self.raw());
        unsafe { gs_up(&w, &t, &self.aim, self.out.as_ptr()) };
    }
    /// Waves until `lines` more lines have a result.
    pub fn run(&mut self, lines: u32) {
        let to = self.count.lines + lines;
        while self.count.lines < to {
            let was = (self.count.lines, self.count.waves);
            self.wave();
            if self.count.waves == was.1 { break; }
        }
    }
    pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] { root(&self.nodes, &self.acts, self.cfg.root as usize) }
}

/// Each fighter's turns at the root with their visits and mean result, from its own side.
pub fn root(nodes: &[GNode], acts: &[GAct], at: usize) -> [Vec<(RawTurn, u32, f32)>; 2] {
    let d = &nodes[at];
    [0, 1].map(|f| acts[d.acts[f] as usize..][..(d.len >> (16 * f) & 0xffff) as usize].iter().map(|a| (RawTurn::unpack(a.code), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect())
}

/// Every position of the tree by the turns that lead to it: (lines, results, value). The same whatever order they were made in.
pub fn by_path(nodes: &[GNode], acts: &[GAct], n: usize) -> std::collections::HashMap<u64, (u32, f32, f32)> {
    let mix = |mut h: u64| { h = (h ^ h >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93); (h ^ h >> 29).wrapping_mul(0x9fb2_1c65_1e98_df25) ^ h >> 31 };
    let mut key = vec![1u64; n];
    let mut out = std::collections::HashMap::with_capacity(n);
    for (i, d) in nodes[..n].iter().enumerate() {
        if d.parent != NONE {
            let up = &nodes[d.parent as usize];
            let (a, b) = (acts[(up.acts[0] + (d.pair >> 16)) as usize].code, acts[(up.acts[1] + (d.pair & 0xffff)) as usize].code);
            key[i] = mix(key[d.parent as usize] ^ mix((a as u64) << 32 | b as u64 + 1));
        }
        out.insert(key[i], (d.n, d.w, d.v));
    }
    out
}

/// Whether every count in the tree fits the others: a position's lines are its turns' lines, and those of the positions under
/// it are one fewer than the lines of the pair that leads there. Err: the first that does not.
pub fn adds_up(nodes: &[GNode], acts: &[GAct], n: usize) -> Result<(), String> { sums(nodes, acts, n, false) }
/// `flow`: a tree of the steady flow, which has positions that no line has been to yet.
pub fn sums(nodes: &[GNode], acts: &[GAct], n: usize, flow: bool) -> Result<(), String> {
    let mut under = vec![0u32; n];
    for (i, d) in nodes[..n].iter().enumerate() {
        let len = [d.len & 0xffff, d.len >> 16];
        if flow && d.q != 2 && i > 0 {
            if d.n > 0 || d.q == 0 { return Err(format!("position {i}: {} lines, state {}", d.n, d.q)); }
            continue;
        }
        if d.result != 0 { if d.parent != NONE && flow { under[d.parent as usize] += 1; } continue; }
        for f in 0..2 {
            let list = &acts[d.acts[f] as usize..][..len[f] as usize];
            let (sum, w) = list.iter().fold((0u32, 0f64), |s, a| (s.0 + a.n, s.1 + a.w as f64));
            let shares: f32 = list.iter().map(|a| a.prior).sum();
            if sum != d.n { return Err(format!("position {i}: {} lines, its turns {sum}", d.n)); }
            if (w * [1.0, -1.0][f] - d.w as f64).abs() > 0.01 + d.n as f64 * 1e-3 { return Err(format!("position {i}: results {} and {w}", d.w)); }
            if len[f] == 0 || (shares - 1.0).abs() > 1e-3 || list.iter().skip(d.hi[f] as usize).any(|a| a.n > 0) || list.windows(2).any(|p| p[0].prior < p[1].prior) { return Err(format!("position {i}: shares {shares}, {} turns, tried up to {}", len[f], d.hi[f])); }
        }
        if if flow { d.weave != 0 || d.place != 0 } else { d.q != 0 } { return Err(format!("position {i}: lines left waiting")); }
        if d.parent != NONE { under[d.parent as usize] += 1 + d.n; }
    }
    for (i, d) in nodes[..n].iter().enumerate() { if under[i] > d.n { return Err(format!("position {i}: {} lines, {} under it", d.n, under[i])); } }
    Ok(())
}

/// The search with every step on the graphics chip.
#[cfg(gpu)]
pub mod on_gpu {
    use super::*;
    use crate::gpu::*;
    pub const NAMES: [&str; 11] = ["w_start", "w_fill", "w_go", "w_make", "first", "second", "third", "w_learn", "w_back", "w_plant", "w_read"];
    pub struct OnGpu {
        pub g: Gpu, pub t: Tables, pub how: How,
        pub aim: Buf<GAims>, pub cfg: Buf<GCfg>, pub count: Buf<GCount>, args: Buf<u32>, pub nodes: Buf<GNode>, pub pos: Buf<GPos>, pub acts: Buf<GAct>, hash: Buf<u32>, claims: Buf<u32>,
        kept: Vec<Buf<u32>>, extra: Extra,
    }
    impl OnGpu {
        /// None (and the compiler's words on stderr) when there is no GPU or the kernels do not compile.
        pub fn open(net: &PvNet, t: Tables, how: &How) -> Option<OnGpu> {
            let views = (2 * how.width).next_multiple_of(32);
            let g = Gpu::open(&[HEAD, GS, NET, TREE], &[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", t.n_rows())], &NAMES)?;
            let (cfg, s) = sizes(how);
            let extra = g.tables(&t);
            let _ = g.net(net, &t, views);
            let o = OnGpu { aim: g.shared(9, 1), cfg: g.hold(10, &[cfg]), count: g.shared(11, 1), args: g.shared(12, s[2]), nodes: g.shared(13, s[3]), pos: g.shared(14, s[4]), acts: g.shared(15, s[5]), hash: g.shared(16, s[6]), claims: g.shared(17, s[7]),
                kept: vec![g.shared(18, s[8] * 6), g.shared(19, s[9]), g.shared(20, s[10]), g.shared(21, s[11])], t, how: *how, extra, g };
            let _ = &o.kept;
            Some(o)
        }
        /// The steps of a wave `levels` positions deep. Parts: down the tree, the new positions, the network, the lists and the results.
        pub fn steps(&self, levels: usize) -> [Vec<Cmd>; 4] {
            let (a, one, many) = (self.args.id, [1, 1, 1], [32, 1, 1]);
            let mut down = vec![Cmd { value: levels as u32, ..Cmd::new(0, one, one) }];
            for l in 0..levels {
                down.push(Cmd::from(1, a, l * 48, many, l as u32));
                down.push(Cmd::from(2, a, l * 48 + 16, many, l as u32));
            }
            let at = |k: usize| (81 * 12 + 3 * k) * 4;
            [down, vec![Cmd::from(3, a, at(0), many, 0), Cmd::from(10, a, at(6), many, 0)], vec![Cmd::from(4, a, at(1), [32, 4, 1], 0), Cmd::from(5, a, at(2), many, 0), Cmd::from(6, a, at(3), many, 0)], vec![Cmd::from(7, a, at(4), many, 0), Cmd::from(8, a, at(5), many, 0)]]
        }
        /// Forgets the tree and starts one at `s`. (No hand-over may be out.)
        pub fn plant(&mut self, s: &State) -> Result<(), String> {
            self.hash.fill(0);
            self.claims.fill(0);
            self.count[0] = GCount { n_nodes: 1, ..GCount::default() };
            self.pos[0] = self.t.pack(s)?;
            self.extra.renew(&self.t);
            self.cfg[0].stop = u32::MAX;
            let [_, make, net, up] = self.steps(0);
            let mut c = vec![Cmd::new(9, [1, 1, 1], [1, 1, 1]), make[1]];
            c.extend(net);
            c.push(up[0]);
            self.g.go(&c, 1);
            self.g.done();
            Ok(())
        }
        /// Levels a wave needs now: a little more than the longest line so far.
        pub fn levels(&self) -> usize { (self.count[0].deep as usize + 4).clamp(12, self.how.depth as usize) }
        /// Waves until `lines` lines have run through the root or `time` seconds are over, about `each` seconds handed over at a
        /// time and two hand-overs out at once. Returns the seconds the GPU worked.
        pub fn run(&mut self, lines: u32, time: f64, each: f64) -> f64 {
            let t0 = std::time::Instant::now();
            self.cfg[0].stop = lines;
            let (mut a_wave, mut out, mut worked, mut last) = (0.0f64, 0usize, 0.0, 0.0f64);
            let mut sent = std::collections::VecDeque::new();
            loop {
                let left = time - t0.elapsed().as_secs_f64();
                let more = self.nodes[self.cfg[0].root as usize].n < lines && !(a_wave > 0.0 && left < a_wave * sent.iter().sum::<usize>() as f64) && left > 0.0 && (sent.is_empty() || self.count[0].waves > 0 && self.count[0].wide > 0 || out == 0);
                if more && out < 2 {
                    let levels = self.levels();
                    let n = if a_wave > 0.0 { ((each.min(left - a_wave * sent.iter().sum::<usize>() as f64) / a_wave) as usize).clamp(1, 64) } else { 4 };
                    let c: Vec<Cmd> = self.steps(levels).concat();
                    self.g.go(&c, n);
                    sent.push_back(n);
                    out += 1;
                    continue;
                }
                if out == 0 { break; }
                let n = sent.pop_front().unwrap();
                let (from, to) = self.g.done();
                out -= 1;
                let own = to - from.max(last);
                last = to;
                worked += own;
                a_wave = if a_wave == 0.0 { own / n as f64 } else { 0.7 * a_wave + 0.3 * own / n as f64 };
                if self.count[0].wide == 0 && out == 0 { break; }
            }
            worked
        }
        pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] { root(&self.nodes, &self.acts, self.cfg[0].root as usize) }
    }
}

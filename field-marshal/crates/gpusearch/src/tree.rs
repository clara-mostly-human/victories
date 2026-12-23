//! The search tree as it lies in memory (`tree.h`).

use crate::GPos;
use victris_engine::pvsearch::OUT;
use victris_engine::RawTurn;

/// No position.
pub const NONE: u32 = u32::MAX;

/// A turn of a position's list: its share by the network, the lines that took it and their results.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAct {
    pub code: u32,
    pub prior: f32,
    pub n: u32,
    pub w: f32,
}

/// A position of the tree.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GNode {
    pub parent: u32,
    pub pair: u32,
    pub n: u32,
    pub w: f32,
    pub v: f32,
    pub acts: [u32; 2],
    pub len: u32,
    pub hi: [u32; 2],
    pub q: u32,
    pub place: u32,
    pub weave: u32,
    pub result: u32,
    pub same: u32,
    pub spare: u32,
}

/// What the lists of turns are made with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GCfg {
    pub even: f32,
    pub max_acts: u32,
}

/// Each fighter's turns at position `at` with their lines and mean result, from its own side.
pub fn root(nodes: &[GNode], acts: &[GAct], at: usize) -> [Vec<(RawTurn, u32, f32)>; 2] {
    let d = &nodes[at];
    [0, 1].map(|x| list(d, acts, x).iter().map(|a| (RawTurn::unpack(a.code), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect())
}

/// Whether a position's numbers can be those of a search at all: `n` lines with results of -1 to 1 each that add up to `w`, its value `v`, its two lists, None where
/// they would lie outside of the store or be longer than a root's can be. (While lines are under way they may be counted before their results are, or after.) What a chip writes too late, or a network that
/// has gone wrong, says something else sooner or later, and no turn is to be chosen by it. (A turn that the plan rules out has the share `OUT`.)
pub(crate) fn can_be(n: u32, w: f32, v: f32, lists: [Option<&[GAct]>; 2]) -> bool {
    let sum = |n: u32, w: f32| w.abs() as f64 <= 2.0 * n as f64 + 1e5;
    v.abs() <= 1.01 && sum(n, w) && lists.iter().all(|l| l.is_some_and(|l| l.len() <= crate::flow::ROOT_ROOM && l.iter().all(|a| (a.prior >= 0.0 && a.prior <= 1.01 || a.prior == OUT) && sum(a.n, a.w))))
}
/// What is said when it cannot be.
pub(crate) fn spoilt() {
    eprintln!("gpu search: the root's numbers cannot be true: the tree is given up");
}

/// The turns of fighter `x` at a position.
pub fn list<'a>(d: &GNode, acts: &'a [GAct], x: usize) -> &'a [GAct] {
    &acts[d.acts[x] as usize..][..(d.len >> (16 * x) & 0xffff) as usize]
}

/// Whether every count of the tree under position `at` fits the others: a position's lines are its
/// turns' lines, and the lines under it are no more than those. Err: the first that does not fit.
pub fn adds_up(nodes: &[GNode], acts: &[GAct], at: usize) -> Result<(), String> {
    whole(nodes, acts, at, false)
}
/// The same where the ways to a position share it (`FlowHow::join`): it may have more lines than the one before it, which
/// came by ways that are gone.
pub fn adds_up_joined(nodes: &[GNode], acts: &[GAct], at: usize) -> Result<(), String> {
    whole(nodes, acts, at, true)
}
fn whole(nodes: &[GNode], acts: &[GAct], at: usize, joined: bool) -> Result<(), String> {
    const SEEN: u32 = 2;
    const SAME: u32 = 3;
    let mut under = vec![0u32; nodes.len()];
    // what lies under the root: a position comes after the one it was made from, but for those that other ways lead to as
    // well (`FlowHow::join`), so once through is not always enough
    let mut lives = vec![false; nodes.len()];
    lives[at] = true;
    loop {
        let mut more = false;
        for (i, d) in nodes.iter().enumerate() {
            if i == at || lives[i] || d.parent == NONE || !lives[d.parent as usize] {
                continue;
            }
            (lives[i], more) = (true, true);
            if d.q == SAME {
                let t = d.same as usize;
                if nodes[t].q == SAME || nodes[t].q == 0 {
                    return Err(format!("position {i}: the same as {t}, which is none"));
                }
                lives[t] = true;
            }
        }
        if !more {
            break;
        }
    }
    for (i, d) in nodes.iter().enumerate() {
        if !lives[i] || d.q == SAME {
            continue;
        }
        if d.q != SEEN && i != at {
            // (worked out ahead: no line has been to it yet)
            if d.n > 0 {
                return Err(format!("position {i}: {} lines, state {}", d.n, d.q));
            }
            continue;
        }
        if i != at && !joined {
            under[d.parent as usize] += 1 + d.n;
        }
        // (nor does one go on from where the other half of a search was and this one has no lists yet: `flow_known`)
        if d.result != 0 || (d.place == NONE && d.len == 0 && d.n == 0) {
            continue;
        }
        for x in 0..2 {
            let l = list(d, acts, x);
            let (n, w) = l.iter().fold((0u32, 0f64), |s, a| (s.0 + a.n, s.1 + a.w as f64));
            // (a root held to some moves gives the others no share: `pvsearch::hold_root`)
            let shares: f32 = l.iter().map(|a| if i == at { a.prior.max(0.0) } else { a.prior }).sum();
            if n != d.n || (w * [1.0, -1.0][x] - d.w as f64).abs() > 0.01 + d.n as f64 * 1e-3 {
                return Err(format!("position {i}: {} lines with {}, its turns have {n} with {w}", d.n, d.w));
            }
            if l.is_empty() || (shares - 1.0).abs() > 1e-3 || l.iter().skip(d.hi[x] as usize).any(|a| a.n > 0) || i != at && l.windows(2).any(|p| p[0].prior < p[1].prior) {
                return Err(format!("position {i}: {} turns with shares {shares}, tried up to {}", l.len(), d.hi[x]));
            }
        }
        if d.weave != 0 || d.place != 0 {
            return Err(format!("position {i}: lines left waiting"));
        }
    }
    match (0..nodes.len()).find(|&i| lives[i] && under[i] > nodes[i].n) {
        Some(i) => Err(format!("position {i}: {} lines, {} under it", nodes[i].n, under[i])),
        None => Ok(()),
    }
}

/// With `FlowHow::join`: whether no position is there twice, and every place that only points leads to a position that goes
/// on alike. How many of those there are. (The root has turns of its own, and no other way leads to it.) `moved`: places
/// that the last move of the store left, 0 when it was never moved.
pub fn once(nodes: &[GNode], pos: &[GPos], at: usize, moved: usize) -> Result<usize, String> {
    let (mut names, mut point) = (std::collections::HashMap::new(), 0);
    for (i, d) in nodes.iter().enumerate().filter(|(i, d)| *i != at && d.q != 0 && d.result == 0) {
        if d.q == 3 {
            point += 1;
            // (the record of one that was moved together with the store stays behind)
            if i >= moved && alike(&pos[i]) != alike(&pos[d.same as usize]) {
                return Err(format!("position {i} is not {}: {:?} and {:?}", d.same, pos[i], pos[d.same as usize]));
            }
        } else if let Some(other) = names.insert(alike(&pos[i]), i) {
            return Err(format!("position {i} is there as {other} already"));
        }
    }
    Ok(point)
}
/// Everything of a position that counts for what comes after it.
fn alike(p: &GPos) -> String {
    let mut p = *p;
    p.s[p.n_shot as usize..].fill(Default::default());
    p.a[p.n_area as usize..].fill(Default::default());
    for i in 0..p.respawn.len() {
        if p.avail >> i & 1 != 0 {
            p.respawn[i] = 0;
        } else {
            p.seen[i] = 0;
        }
    }
    for f in &mut p.f {
        if f.st == 0 {
            f.st_end = 0;
        }
        f.pad = 0;
    }
    format!("{p:?}")
}

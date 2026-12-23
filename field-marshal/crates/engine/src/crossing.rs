//! The movement map crossed with all the winning setups at once, many ticks deep.
//!
//! Every setup is a target laid on the map. Going back tick by tick, a position is worth the setup that is on in it, or
//! what its best move makes of the tick after: over the other's moves by how likely each is (`habits`). So each position
//! of the map holds what of a setup the one who looks for it (the seeker) gets from there. The dash is a part of a
//! position; gun, push, frost and the power-up are not, they only run down: at each tick to come those setups are laid on
//! that are hot by then (`Pack::hot`), counted from what is ready on the board now and as long as nobody uses a weapon on
//! the way. A pad is a target too, from the tick on in which something is on it.
//!
//! Once every weapon is ready again nothing changes from tick to tick: what a position is worth then, however many ticks
//! it takes, is worked out once for a map (`Still`). On the board only the ticks until then are gone through, over the
//! places the two can be in by then.

#[path = "ahead.rs"]
pub mod ahead;
#[path = "eight.rs"]
mod eight;

use crate::geom::chebyshev;
use crate::habits::{self, Odds};
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{parallel, wait_of, Board, Mirror, MoveMap, Wait, GOS};
use crate::rules::AttackKind;
use crate::setupbook::{waits, weapons, Waits};
use crate::setuppack::{query, Hot, Pack};
use crate::state::State;
use crate::Engine;

#[path = "onepass.rs"]
pub mod onepass;

/// What a tick more on the way leaves of a setup's worth.
pub const FADE: f32 = 0.98;
/// In place of a move: a setup is on, start it; or a pad is taken.
pub const START: u8 = 255;
pub const PAD: u8 = 254;
/// The ticks gone through with the real waits at most; what still runs down after them counts as ready.
pub const REAL: usize = 10;
/// What taking a pad is worth in hp (28,000 games on columns: how much further ahead the side that takes one is 60 ticks
/// later than if the other does): a power-up, and every hp healed.
pub const POWER: f32 = 10.0;
pub const HEAL: f32 = 0.8;
/// How often songbird makes a move that ends in a setup on it, as a share of what its habit by place says (`bin/evade`, 6,059 turns).
pub const CLEAR: f32 = 0.59;
/// How many ticks past those gone through the zone is looked at.
const ZONE_AHEAD: i32 = 24;
/// What a fighter loses by standing outside of what the zone is to be, for each tile past the first, from so many ticks before it shrinks (24 to 50 ticks
/// later, 1,000 games with songbird, `bin/came`).
const LATE: (f32, i32) = (7.0, 14);
/// How many ticks a setup is played.
const SETUP_TICKS: i32 = 3;
const NONE: u16 = u16::MAX;

type Cell = [[(u16, u16); GOS]; GOS];

/// What a turn is worth to the rows when both play for it, and the row's likeliest move.
fn game(rows: usize, cols: usize, worth: &dyn Fn(usize, usize) -> f32) -> (f32, usize) {
    let (p, q) = crate::reach::play(rows, cols, worth, 100);
    let of = |r: usize| (0..cols).map(|c| q[c] * worth(r, c)).sum::<f32>();
    ((0..rows).filter(|r| p[*r] > 0.0).map(|r| p[r] * of(r)).sum(), (0..rows).max_by(|x, y| p[*x].total_cmp(&p[*y])).unwrap_or(0))
}

/// The mean of what the other's moves leave to the seeker: from how likely each is by habit, what it leaves, and whether a
/// setup is on right after it, which the other makes only `clear` times as often as habit says.
pub fn mean(clear: f32, moves: impl Iterator<Item = (f32, f32, bool)>) -> f32 {
    let (sum, all) = moves.fold((0.0, 0.0), |s, (p, hp, on)| {
        let p = if on { p * clear } else { p };
        (s.0 + p * hp, s.1 + p)
    });
    if all > 0.0 { sum / all } else { 0.0 }
}

/// What stays the same for a map.
pub struct Crossing<'a> {
    pub facts: &'a Facts,
    pub m: &'a MoveMap,
    pub pack: &'a Pack,
    /// the weights of `habits::Part::Map`, and what they make of every move with no pad near its time (`habits::sums`)
    habits: Vec<f32>,
    plain: Vec<f32>,
    /// how often the other makes a move after which a setup is on it, as a share of what its habit says (`CLEAR`)
    pub clear: f32,
    /// the ticks gone through with the real waits at most (`REAL`)
    pub real: usize,
    /// with every weapon ready: nobody has the power-up, the seeker has, the other, both
    pub still: Vec<Still>,
    /// the same with the other playing its best to get away in place of moving by habit, both mixing their moves
    pub sure: Vec<Still>,
    /// by pair of tiles in the pack: where it is on the map, the seeker's tile first, mirror images too
    images: Vec<Vec<(u16, u16)>>,
    /// by both tiles, the pair in the pack (`u32::MAX`: none)
    pairs: Vec<u32>,
    /// by our tile, the tiles near enough to bump into, and where both end by our move and theirs
    near: Vec<Vec<(u16, Box<Cell>)>>,
    /// by move and tile, where it leads alone (all of these by their place in `MoveMap::tiles`)
    pub(crate) to: Vec<Vec<u16>>,
    /// by wait: what the fighter may do (`Odds`), and the wait after standing, a step and a dash
    pub(crate) can: Vec<usize>,
    next: Vec<[usize; 3]>,
    /// by mirror (its place in `MoveMap::mirrors`) and tile: the tile in it; and each tile's home and mirror
    mirrored: Vec<Vec<u16>>,
    home: Vec<(usize, usize)>,
}

/// What the seeker can expect in every position once nothing runs down any more, and its move: by its home tile, its wait,
/// the other's wait and tile.
pub struct Still {
    hp: Vec<u16>,
    go: Vec<u8>,
}

const PER_HP: f32 = 512.0;

/// The same for all of the seeker's tiles, while it is worked out.
struct Layer {
    hp: Vec<f32>,
    go: Vec<u8>,
}

/// The waits of a real position: those of the map, and on top those a slow or a stun brings about in the ticks looked at.
pub(crate) struct Feet {
    pub(crate) waits: Vec<Wait>,
    pub(crate) can: Vec<usize>,
    /// by wait, the one after standing, a step, a dash and a step made in a frost
    next: Vec<[usize; 4]>,
    /// the wait of the map that comes nearest
    near: Vec<usize>,
    /// a wait of the map that allows the same
    like: Vec<usize>,
    /// by fighter (the seeker first) and turn from this one on: the tiles a step from which is slowed
    slows: [Vec<Board>; 2],
}

impl Feet {
    pub(crate) fn n(&self) -> usize {
        self.waits.len()
    }

    fn icy(&self, who: usize, t: usize, tile: u16) -> bool {
        self.slows[who].get(t).is_some_and(|b| b[tile as usize >> 6] >> (tile & 63) & 1 != 0)
    }
}

fn kind(go: usize) -> usize {
    (go > 0) as usize + (go > 8) as usize
}

// ---------------------------------------------------------------- once a map

impl<'a> Crossing<'a> {
    /// `habits`: the weights of `Part::Map`. `still` comes from `work_out` or a file.
    pub fn new(e: &Engine, facts: &'a Facts, pack: &'a Pack, habits: Vec<f32>) -> Crossing<'a> {
        let m = facts.m;
        let place = |t: u16| m.place(t) as u16;
        let (mut images, w, n) = (Vec::new(), m.n_waits(), m.tiles.len());
        let mut pairs = vec![u32::MAX; n * n];
        for (a, b, pair) in pack.places() {
            if images.len() <= pair {
                images.resize(pair + 1, Vec::new());
            }
            images[pair].push((place(a as u16), place(b as u16)));
            pairs[m.place(a as u16) * n + m.place(b as u16)] = pair as u32;
        }
        let far = 2 * e.rules.dash_distance;
        let near = parallel(n, |a| {
            let a = m.tiles[a];
            let close = m.tiles.iter().filter(|b| **b != a && chebyshev(m.tile(a), m.tile(**b)) <= far);
            let cell = |b: u16| {
                let end = |ga: usize, gb: usize| {
                    let (x, y) = m.after(a, b, ga, gb);
                    (place(x), place(y))
                };
                Box::new(std::array::from_fn(|ga| std::array::from_fn(|gb| end(ga, gb))))
            };
            close.map(|b| (place(*b), cell(*b))).collect()
        });
        let to = (0..GOS).map(|go| m.tiles.iter().map(|t| place(m.alone(*t, go))).collect()).collect();
        // (any tile with all moves open tells what a wait allows)
        let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
        let next: Vec<[usize; 3]> = (0..w).map(|x| [0, 1, 9].map(|g| m.may(open, x, g).unwrap_or(usize::MAX))).collect();
        let can = next.iter().map(|n| (n[1] != usize::MAX) as usize | ((n[2] != usize::MAX) as usize) << 1).collect();
        let mirrored = m.mirrors.iter().map(|x| m.tiles.iter().map(|t| place(m.image(*t, *x))).collect()).collect();
        let nr = |x: Mirror| m.mirrors.iter().position(|y| *y == x).unwrap();
        let home = m.tiles.iter().map(|t| m.home_of(*t)).map(|(h, x)| (m.homes.binary_search(&h).unwrap(), nr(x))).collect();
        let plain = habits::sums(facts, e, &calm(e), 0, &habits);
        Crossing { facts, m, pack, habits, plain, clear: CLEAR, real: REAL, still: Vec::new(), sure: Vec::new(), images, pairs, near, to, can, next, mirrored, home }
    }

    /// How many positions the settled tables have.
    pub fn places(&self) -> usize {
        self.m.homes.len() * self.m.tiles.len() * self.m.n_waits() * self.m.n_waits()
    }

    /// The home of place `a`, and place `b` in the mirror image that takes `a` there.
    pub(crate) fn in_its_home(&self, a: usize, b: usize) -> (usize, usize) {
        let (home, mirror) = self.home[a];
        (home, self.mirrored[mirror][b] as usize)
    }

    /// The number of a position in the settled tables: our tile and wait, theirs.
    pub(crate) fn number(&self, (a, wa): (usize, usize), (b, wb): (usize, usize)) -> usize {
        let (n, w, (home, mirror)) = (self.m.tiles.len(), self.m.n_waits(), self.home[a]);
        ((home * w + wa) * w + wb) * n + self.mirrored[mirror][b] as usize
    }

    /// The number the other has a position by where we are on home `h` and it is on tile `b`, `waits`: ours and its.
    pub(crate) fn from_there(&self, h: usize, waits: (usize, usize), b: usize) -> usize {
        self.number((b, waits.1), (self.m.place(self.m.homes[h]), waits.0))
    }

    /// The odds of the moves of fighter `i` of `s` over the whole map.
    pub fn odds(&self, e: &Engine, s: &State, i: usize) -> Odds {
        Odds::new(self.facts, e, s, i, &self.habits)
    }

    /// The waits `s` can lead to: `who` are the fighters, the seeker first. None of either: those of the map alone.
    pub(crate) fn feet_of(&self, e: &Engine, s: &State, who: [usize; 2]) -> Feet {
        let r = &e.rules;
        let slow = r.attacks.iter().find_map(|a| if let AttackKind::Area { slow, .. } = a.kind { Some(slow) } else { None }).unwrap_or(0);
        let mut waits = self.m.waits.clone();
        let mut nr = |w: Wait| waits.iter().position(|x| *x == w).unwrap_or_else(|| { waits.push(w); waits.len() - 1 });
        who.iter().for_each(|i| { nr(wait_of(s, *i)); });
        let slows = who.map(|i| self.facts.slows(s, i));
        let ice = slows.iter().any(|x| !x.is_empty());
        let mut f = Feet { waits: Vec::new(), can: Vec::new(), next: Vec::new(), near: Vec::new(), like: Vec::new(), slows };
        // (what each leads to comes behind it, so all are met)
        let mut k = 0;
        while k < waits.len() {
            let w = waits[k];
            let stood = Wait { step: (w.step - 1).max(0), dash: (w.dash - 1).max(0), held: (w.held - 1).max(0) };
            let can = (w.held == 0 && w.step == 0) as usize | ((w.held == 0 && w.dash == 0) as usize) << 1;
            let mut nr = |w: Wait| waits.iter().position(|x| *x == w).unwrap_or_else(|| { waits.push(w); waits.len() - 1 });
            let after = [
                nr(stood),
                if can & 1 != 0 { nr(Wait { step: r.move_cooldown - 1, ..stood }) } else { usize::MAX },
                if can & 2 != 0 { nr(Wait { dash: r.dash_cooldown - 1, held: r.dash_recovery, ..stood }) } else { usize::MAX },
                if can & 1 != 0 && ice { nr(Wait { step: r.move_cooldown + slow - 1, ..stood }) } else { usize::MAX },
            ];
            f.next.push(after);
            f.can.push(can);
            k += 1;
        }
        let map = |ok: &dyn Fn(&Wait) -> bool| self.m.waits.iter().position(|w| ok(w));
        for (k, w) in waits.iter().enumerate() {
            let same = map(&|x| x == w);
            let near = || map(&|x| x.held == 0 && x.step == w.step.min(1) && x.dash == w.dash).or_else(|| map(&|x| x.held == 0 && x.step == 0 && x.dash == w.dash)).unwrap_or(0);
            f.near.push(same.unwrap_or_else(near));
            f.like.push(same.unwrap_or_else(|| self.can.iter().position(|c| *c == f.can[k]).unwrap()));
        }
        f.waits = waits;
        f
    }

    /// What fighter `who` (0: the seeker) may do on tile `a` with wait `w` in turn `t` from now, and its wait after it.
    pub(crate) fn moves<'b>(&'b self, f: &'b Feet, who: usize, t: usize, a: usize, w: usize) -> impl Iterator<Item = (usize, usize)> + 'b {
        let tile = self.m.tiles[a];
        let step = if f.icy(who, t, tile) { 3 } else { 1 };
        (0..GOS).filter_map(move |g| self.m.may(tile, f.like[w], g).map(|_| (g, f.next[w][if kind(g) == 1 { step } else { kind(g) }])))
    }

    pub(crate) fn goes(&self, a: usize, w: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..GOS).filter_map(move |g| Some((g, self.m.may(self.m.tiles[a], w, g)?)))
    }

    /// Goes back until no position changes by more than `least` hp (or `most` ticks). Returns the ticks it took. `from`: a
    /// table worked out with other odds to begin with, which saves most of the ticks.
    pub fn work_out(&self, power: [bool; 2], from: Option<&Still>, least: f32, most: usize) -> (Still, usize) {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let ready = |p: bool| ([0u8; 6], if p { 15 } else { 0 });
        let hot = self.pack.hot(&ready(power[0]), &ready(power[1]), 0);
        let odds = Odds::from_sums(n, &self.plain);
        let mut now = Layer { hp: vec![0.0; n * n * w * w], go: vec![0; n * n * w * w] };
        if let Some(s) = from {
            let rows: Vec<Vec<f32>> = parallel(n, |a| {
                let (home, mirror) = self.home[a];
                let from = &s.hp[home * w * w * n..][..w * w * n];
                (0..w * w).flat_map(|x| (0..n).map(move |b| from[x * n + self.mirrored[mirror][b] as usize] as f32 / PER_HP)).collect()
            });
            now.hp = rows.concat();
        }
        self.lay(&mut now, &hot);
        let mut ticks = 0;
        for t in 1..=most {
            let mut next = self.back(&now, &odds);
            self.lay(&mut next, &hot);
            let far = next.hp.iter().zip(&now.hp).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            now = next;
            ticks = t;
            if far < least {
                break;
            }
        }
        let row = n * w * w;
        let of = |h: &u16| self.m.place(*h) * row;
        let hp = self.m.homes.iter().flat_map(|h| now.hp[of(h)..][..row].iter().map(|x| (x * PER_HP).round() as u16)).collect();
        let go = self.m.homes.iter().flat_map(|h| now.go[of(h)..][..row].iter().copied()).collect();
        (Still { hp, go }, ticks)
    }

    /// Hot setups laid on `l`.
    fn lay(&self, l: &mut Layer, hot: &[Hot]) {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let all: Vec<_> = l.hp.chunks_mut(w * w * n).zip(l.go.chunks_mut(w * w * n)).map(std::sync::Mutex::new).collect();
        parallel(hot.len().div_ceil(4096), |k| {
            for h in hot[k * 4096..].iter().take(4096) {
                let net = self.pack.at(h.place as usize).net;
                let [ours, theirs] = self.feet(h.place as usize, &self.m.waits);
                for (a, b) in &self.images[h.pair as usize] {
                    let mut part = all[*a as usize].lock().unwrap();
                    let (hp, go) = &mut *part;
                    for wa in (0..w).filter(|x| ours >> x & 1 != 0) {
                        for wb in (0..w).filter(|x| theirs >> x & 1 != 0) {
                            let at = (wa * w + wb) * n + *b as usize;
                            if net > hp[at] {
                                (hp[at], go[at]) = (net, START);
                            }
                        }
                    }
                }
            }
        });
    }

    /// The targets of fighter `x` at tick `t` from `s` on, over the whole map: its tile, the other's (as the map counts them),
    /// both waits, hp.
    pub fn targets(&self, e: &Engine, s: &State, x: usize, t: usize) -> Vec<(u16, u16, u8, u8, f32)> {
        let kinds = weapons(e);
        let mut hot = self.pack.hot(&waits(s, x, &kinds), &waits(s, 1 - x, &kinds), t);
        hot.retain(|h| h.from as usize <= t && t <= h.to as usize);
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let mut l = Layer { hp: vec![0.0; n * n * w * w], go: vec![0; n * n * w * w] };
        self.lay(&mut l, &hot);
        let on = l.hp.iter().enumerate().filter(|x| *x.1 > 0.0);
        on.map(|(k, hp)| (self.m.tiles[k / (n * w * w)], self.m.tiles[k % n], (k / (n * w) % w) as u8, (k / n % w) as u8, *hp)).collect()
    }

    /// The waits of the seeker's feet and of the other's with which a setup can start, a bit each.
    fn feet(&self, place: usize, waits: &[Wait]) -> [u128; 2] {
        let mut out = [0; 2];
        for (x, w) in waits.iter().enumerate() {
            let feet = [w.held as u8, w.step as u8, w.dash as u8];
            out[0] |= (self.pack.feet(place, feet, [u8::MAX; 3]) as u128) << x;
            out[1] |= (self.pack.feet(place, [0; 3], feet) as u128) << x;
        }
        out
    }

    /// One tick back from `then` over the whole map: the seeker's best move, the other's by `odds`.
    fn back(&self, then: &Layer, odds: &Odds) -> Layer {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let row = n * w * w;
        // first the other's move, by where the seeker stands and waits after its own
        let after: Vec<Vec<f32>> = parallel(n, |a| {
            let (from, mut out) = (&then.hp[a * row..][..row], vec![0.0f32; row]);
            let clear: Vec<f32> = then.go[a * row..][..row].iter().map(|x| if *x == START { self.clear } else { 1.0 }).collect();
            let mut all = vec![0.0f32; n];
            for wa in 0..w {
                for wb in 0..w {
                    let out = &mut out[(wa * w + wb) * n..][..n];
                    let can = self.can[wb];
                    all.fill(0.0);
                    for go in (0..GOS).filter(|g| *g == 0 || can >> (kind(*g) - 1) & 1 != 0) {
                        let at = (wa * w + self.next[wb][kind(go)]) * n;
                        let (src, clear) = (&from[at..][..n], &clear[at..][..n]);
                        let (p, to) = (odds.of(a, can, go), &self.to[go]);
                        for b in 0..n {
                            let p = p[b] * clear[to[b] as usize];
                            out[b] += p * src[to[b] as usize];
                            all[b] += p;
                        }
                    }
                    out.iter_mut().zip(&all).filter(|x| *x.1 > 0.0).for_each(|(out, all)| *out /= all);
                }
            }
            out
        });
        // then the seeker's best move over that; where the two can bump into each other, move by move
        let parts: Vec<(Vec<f32>, Vec<u8>)> = parallel(n, |a| {
            let (mut hp, mut best) = (vec![0.0f32; row], vec![0u8; row]);
            for wa in 0..w {
                let goes: Vec<(usize, usize)> = self.goes(a, wa).collect();
                for wb in 0..w {
                    let at = (wa * w + wb) * n;
                    let (hp, best) = (&mut hp[at..][..n], &mut best[at..][..n]);
                    for (go, wa2) in &goes {
                        let src = &after[self.to[*go][a] as usize][(wa2 * w + wb) * n..][..n];
                        for b in 0..n {
                            if src[b] > hp[b] {
                                (hp[b], best[b]) = (src[b], *go as u8);
                            }
                        }
                    }
                    for (b, cell) in self.bumps(a, wa, wb) {
                        (hp[b], best[b]) = (0.0, 0);
                        for (go, wa2) in &goes {
                            let seen = self.seen(a, b, *go);
                            let x = mean(self.clear, self.goes(b, wb).map(|(gb, wb2)| {
                                let (a2, b2) = cell[*go][gb];
                                let k = ((a2 as usize * w + wa2) * w + wb2) * n + b2 as usize;
                                (odds.of(seen, self.can[wb], gb)[b], then.hp[k], then.go[k] == START)
                            }));
                            if x > hp[b] {
                                (hp[b], best[b]) = (x, *go as u8);
                            }
                        }
                    }
                    hp[a] = 0.0;
                    hp.iter_mut().for_each(|x| *x *= FADE);
                }
            }
            (hp, best)
        });
        let mut out = Layer { hp: Vec::with_capacity(n * row), go: Vec::with_capacity(n * row) };
        for (hp, go) in parts {
            out.hp.extend(hp);
            out.go.extend(go);
        }
        out
    }

    /// The other's tiles from which the two can get in each other's way in one turn, with these waits.
    fn bumps(&self, a: usize, wa: usize, wb: usize) -> impl Iterator<Item = (usize, &Cell)> {
        self.bump(a, self.can[wa], self.can[wb])
    }

    /// The tiles near enough for one that may do `ca` on `a` and one that may do `cb` to get in each other's way.
    fn bump(&self, a: usize, ca: usize, cb: usize) -> impl Iterator<Item = (usize, &Cell)> {
        let reach = |can: usize| [0, 1, 3, 3][can];
        let (far, at) = (reach(ca) + reach(cb), self.m.tile(self.m.tiles[a]));
        self.near[a].iter().filter(move |x| far > 0 && chebyshev(at, self.m.tile(self.m.tiles[x.0 as usize])) <= far).map(|x| (x.0 as usize, &*x.1))
    }

    /// Where a move from `from` ends with nobody in the way.
    pub fn landing(&self, go: usize, from: crate::geom::P) -> crate::geom::P {
        self.m.tile(self.m.alone(self.m.tile_at(from), go))
    }

    /// Where the seeker is taken to be after its move by the odds of the other's.
    fn seen(&self, a: usize, b: usize, go: usize) -> usize {
        let to = self.to[go][a] as usize;
        if to == b { a } else { to }
    }

    pub fn still_bytes(&self) -> Vec<u8> {
        self.still.iter().flat_map(|s| s.hp.iter().flat_map(|x| x.to_le_bytes()).chain(s.go.iter().copied())).collect()
    }

    /// Reads what `still_bytes` wrote for the same map.
    pub fn read_still(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.still = self.read(bytes)?;
        Ok(())
    }

    /// The same for `sure` (worked out by the GPU program).
    pub fn read_sure(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.sure = self.read(bytes)?;
        Ok(())
    }

    fn read(&self, bytes: &[u8]) -> Result<Vec<Still>, String> {
        let n = self.m.homes.len() * self.m.tiles.len() * self.m.n_waits() * self.m.n_waits();
        if bytes.len() != 4 * 3 * n {
            return Err(format!("{} bytes for {n} positions", bytes.len()));
        }
        Ok(bytes.chunks(3 * n).map(|b| Still { hp: b[..2 * n].chunks(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect(), go: b[2 * n..].to_vec() }).collect())
    }
}

/// A position with no pad near its time and both at full hp.
pub(crate) fn calm(e: &Engine) -> State {
    let mut s = e.new_match(0);
    s.tick = 100;
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
    s
}

// ---------------------------------------------------------------- on the board

/// The places (tile and wait) a fighter can be in after so many ticks, by wait and then tile.
pub(crate) struct Places {
    pub(crate) list: Vec<(u16, u8)>,
    /// by tile and wait, its place in the list
    pub(crate) at: Vec<u16>,
}

impl Places {
    /// Just this one, with no wait.
    pub(crate) fn one(tile: usize, waits: usize, all: usize) -> Places {
        let mut at = vec![NONE; all];
        at[tile * waits] = 0;
        Places { list: vec![(tile as u16, 0)], at }
    }
}

/// The ticks from the board on for one seeker: by tick (from 1) what every pair of places is worth to it and its move,
/// its places in rows.
pub struct Look {
    pub seeker: usize,
    feet: Feet,
    places: [Vec<Places>; 2],
    /// what each waits for and how long its power-up lasts, the seeker first
    with: [(Waits, i32); 2],
    odds: Vec<Vec<f32>>,
    hp: Vec<Vec<f32>>,
    go: Vec<Vec<u8>>,
    still: usize,
    pads: Vec<Target>,
    /// the other plays its best to get away (`Crossing::sure`)
    sure: bool,
}

/// A pad as a target.
#[derive(Clone, Copy, Debug)]
struct Target {
    tile: u16,
    /// the ticks until something is on it, and until the seeker can have it
    clock: usize,
    first: usize,
    /// the same as `clock`, but 0 where something is on it now: from the turn at that tick on a dash over it takes it
    there: usize,
    worth: f32,
    power: bool,
}

/// Where a first move leads: how likely, after how many ticks and for how much hp the seeker gets into a setup.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub go: usize,
    /// how likely a setup or a pad is reached within the ticks looked at, then after how many ticks on average and for how much
    pub odds: f32,
    pub ticks: f32,
    pub hp: f32,
    /// what it gets into most: the setup's place in the pack (None: a pad), the tick, how likely, both tiles
    pub ends: Vec<(Option<u32>, usize, f32, [u16; 2])>,
}

impl Look {
    /// The ticks with the real waits.
    pub fn deep(&self) -> usize {
        self.hp.len()
    }
}

impl Crossing<'_> {
    pub(crate) fn ahead(&self, f: &Feet, who: usize, tile: usize, wait: usize, ticks: usize) -> Vec<Places> {
        let w = f.n();
        let mut out: Vec<Places> = Vec::with_capacity(ticks + 1);
        let sorted = |mut list: Vec<(u16, u8)>| {
            list.sort_unstable_by_key(|x| (x.1, x.0));
            list.dedup();
            let mut at = vec![NONE; self.m.tiles.len() * w];
            list.iter().enumerate().for_each(|(k, x)| at[x.0 as usize * w + x.1 as usize] = k as u16);
            Places { list, at }
        };
        out.push(sorted(vec![(tile as u16, wait as u8)]));
        for t in 0..ticks {
            let mut next = Vec::new();
            for (a, x) in &out[t].list {
                for (go, x2) in self.moves(f, who, t, *a as usize, *x as usize) {
                    next.extend(self.m.stops(self.m.tiles[*a as usize], go).map(|to| (self.m.place(to) as u16, x2 as u8)));
                }
            }
            out.push(sorted(next));
        }
        out
    }

    /// The odds of the moves of fighter `i` of `s` where the two can be: by the other's tile, by what it may do (1 to 3), by
    /// move, by its tile.
    pub(crate) fn chances(&self, e: &Engine, s: &State, i: usize, f2: &Feet, seeker: &[Places], other: &[Places]) -> Vec<Vec<f32>> {
        let n = self.m.tiles.len();
        // what the pads pull, by what it may do, move and tile
        let f = &s.fighters[i];
        let missing = (e.rules.max_hp - f.hp) as f32 / e.rules.max_hp as f32;
        let mut there = [vec![false; n], vec![false; n]];
        seeker[1..].iter().for_each(|p| p.list.iter().for_each(|x| there[0][x.0 as usize] = true));
        other.iter().for_each(|p| p.list.iter().for_each(|x| there[1][x.0 as usize] = true));
        let pads = |k: PadKind| -> Vec<[i32; 2]> { e.map.pads.iter().enumerate().filter(|(p, d)| d.kind == k && Facts::pad_clock(s, *p) < 20).map(|x| x.1.pos).collect() };
        let pull = [(pads(PadKind::Power), 1.0), (pads(PadKind::Health), missing)];
        let feet = |can: usize| self.m.waits.iter().position(|w| w.held == 0 && w.step == (can & 1 == 0) as i32 && w.dash == 5 * (can & 2 == 0) as i32).unwrap_or(0);
        // (`to`: where the move leads, its waits after it)
        let pulled = |b: usize, wait: usize, to: u16, x2: usize| -> f32 {
            let mut sum = 0.0;
            for (k, (pads, by)) in pull.iter().enumerate() {
                let near = |at: (u16, usize)| pads.iter().map(|p| self.facts.turns_to(at, *p) as f32).fold(f32::MAX, f32::min);
                let was = near((self.m.tiles[b], wait));
                if was < 99.0 {
                    sum += self.habits[habits::FEET + k] * by * (was - 1.0 - near((to, x2))).clamp(-4.0, 4.0);
                    let kind = [PadKind::Power, PadKind::Health][k];
                    if e.map.pads.iter().any(|d| d.kind == kind && d.pos == self.m.tile(to)) {
                        sum += self.habits[habits::FEET + 2 + k] * by;
                    }
                }
            }
            sum
        };
        let mut pulls = vec![0.0f32; 4 * GOS * n];
        for can in 1..4 {
            let wait = feet(can);
            for b in (0..n).filter(|b| there[1][*b]) {
                for (go, x2) in self.goes(b, wait) {
                    pulls[(can * GOS + go) * n + b] = pulled(b, wait, self.m.tiles[self.to[go][b] as usize], x2);
                }
            }
        }
        let mut cans = [false; 4];
        other.iter().for_each(|p| p.list.iter().for_each(|x| cans[f2.can[x.1 as usize]] = true));
        (0..n)
            .map(|a| {
                if !there[0][a] {
                    return Vec::new();
                }
                let mut out = vec![0.0f32; 4 * GOS * n];
                out[..n].fill(1.0);
                for can in (1..4).filter(|c| cans[*c]) {
                    let from = &self.plain[(a * 4 + can) * GOS * n..][..GOS * n];
                    for b in (0..n).filter(|b| there[1][*b] && *b != a) {
                        let near = self.near[a].iter().find(|x| x.0 as usize == b).map(|x| &x.1);
                        let mut p = [0.0f32; GOS];
                        let mut most = f32::MIN;
                        for (g, p) in p.iter_mut().enumerate() {
                            *p = from[g * n + b];
                            if *p > f32::MIN {
                                // (the seeker in the way: the move ends before it)
                                let (alone, met) = (self.to[g][b] as usize, near.map_or(self.to[g][b], |c| c[0][g].1) as usize);
                                *p += if met == alone { pulls[(can * GOS + g) * n + b] } else { pulled(b, feet(can), self.m.tiles[met], self.next[feet(can)][kind(g)]) };
                                most = most.max(*p);
                            }
                        }
                        p.iter_mut().for_each(|p| *p = if *p > f32::MIN { (*p - most).exp() } else { 0.0 });
                        let all: f32 = p.iter().sum();
                        (0..GOS).for_each(|g| out[(can * GOS + g) * n + b] = p[g] / all);
                    }
                }
                out
            })
            .collect()
    }

    /// Goes through the ticks to come with fighter `x` of `s` looking for setups and for the pads it can have in time. None: one of the two waits for something the map does not know (it is stunned or slowed).
    /// `sure`: with the other playing its best to get away, else moving by its habits.
    pub fn look(&self, e: &Engine, s: &State, x: usize, sure: bool) -> Option<Look> {
        let kinds = weapons(e);
        let with: [(Waits, i32); 2] = [x, 1 - x].map(|i| waits(s, i, &kinds));
        let deep = with.iter().flat_map(|w| &w.0[3..6]).fold(1, |a, b| a.max(*b as usize)).min(self.real);
        // (a power-up that ends on the way is laid on as such, one that lasts longer counts as there for good)
        let lasts = with.map(|w| w.1 > deep as i32);
        let deep = with.iter().zip(lasts).filter(|w| !w.1).fold(deep, |a, w| a.max(w.0 .1 as usize)).min(self.real);
        let feet = self.feet_of(e, s, [x, 1 - x]);
        let pads = self.pads(e, s, x, &feet);
        let deep = pads.iter().fold(deep, |a, p| a.max(p.first));
        let still = lasts[0] as usize + 2 * lasts[1] as usize;
        let at = |i: usize| (self.m.place(self.m.tile_at(s.fighters[i].pos)), feet.waits.iter().position(|w| *w == wait_of(s, i)).unwrap());
        // (a slow or a stun is gone through to its end, the table for the time after does not know it)
        let deep = [x, 1 - x].iter().map(|i| wait_of(s, *i)).fold(deep, |d, w| d.max(w.held.max(w.step - 1).max(0) as usize));
        let ((a, wa), (b, wb)) = (at(x), at(1 - x));
        let places = [self.ahead(&feet, 0, a, wa, deep), self.ahead(&feet, 1, b, wb, deep)];
        let odds = if sure { Vec::new() } else { self.chances(e, s, 1 - x, &feet, &places[0], &places[1]) };
        let hot = self.pack.hot(&with[0], &with[1], deep);
        let mut from = vec![0u32; self.images.len() + 1];
        hot.iter().for_each(|h| from[h.pair as usize + 1] += 1);
        (0..self.images.len()).for_each(|k| from[k + 1] += from[k]);
        let mut l = Look { seeker: x, feet, places, with, odds, hp: Vec::new(), go: Vec::new(), still, pads, sure };
        let zone = self.zone(e, s, x, deep);
        // (counted on their side alone, else a hit would show in what we get and in what they get)
        let frost = if sure { self.frosts(e, s, x, deep) } else { Vec::new() };
        let outside = |l: &Look, t: usize, hp: &mut [f32]| {
            let wide = l.places[1][t].list.len();
            l.places[0][t].list.iter().zip(hp.chunks_mut(wide)).map(|(a, hp)| (zone[t - 1][(l.feet.can[a.1 as usize] & 1 == 0) as usize][a.0 as usize], hp)).filter(|x| x.0 > 0.0).for_each(|(z, hp)| hp.iter_mut().for_each(|x| *x -= z));
            for (k, tiles, worth) in frost.iter().filter(|f| f.0 == t).map(|f| (f.1, &f.2, f.3)) {
                for (i, (a, _)) in l.places[0][t].list.iter().enumerate() {
                    for (j, (b, _)) in l.places[1][t].list.iter().enumerate() {
                        if tiles.contains(if k == 0 { a } else { b }) {
                            hp[i * wide + j] += worth;
                        }
                    }
                }
            }
        };
        let (mut hp, mut go) = self.end(&l, deep);
        self.lay_places(&l, deep, &hot, &from, &mut hp, &mut go);
        outside(&l, deep, &mut hp);
        l.hp.push(hp);
        l.go.push(go);
        for t in (1..deep).rev() {
            let (mut hp, mut go) = self.step(&l, t, l.hp.last().unwrap());
            self.lay_places(&l, t, &hot, &from, &mut hp, &mut go);
            outside(&l, t, &mut hp);
            l.hp.push(hp);
            l.go.push(go);
        }
        l.hp.reverse();
        l.go.reverse();
        if !l.pads.is_empty() {
            // the same again with the pads there: whoever steps on one has it, and from then on they are gone
            let (hp, go) = (std::mem::take(&mut l.hp), std::mem::take(&mut l.go));
            for t in (1..=deep).rev() {
                let (mut now, mut best) = if t == deep { (hp[t - 1].clone(), go[t - 1].clone()) } else { self.step(&l, t, l.hp.last().unwrap()) };
                if t < deep {
                    self.lay_places(&l, t, &hot, &from, &mut now, &mut best);
                    outside(&l, t, &mut now);
                }
                let wide = l.places[1][t].list.len();
                for pad in l.pads.iter().filter(|p| p.clock <= t) {
                    for (j, _) in l.places[1][t].list.iter().enumerate().filter(|x| x.1 .0 == pad.tile) {
                        for k in (0..l.places[0][t].list.len()).map(|i| i * wide + j) {
                            (now[k], best[k]) = (hp[t - 1][k], go[t - 1][k]);
                        }
                    }
                }
                for pad in l.pads.iter().filter(|p| p.clock <= t) {
                    for (i, _) in l.places[0][t].list.iter().enumerate().filter(|x| x.1 .0 == pad.tile) {
                        for k in i * wide..(i + 1) * wide {
                            (now[k], best[k]) = (pad.worth + hp[t - 1][k], PAD);
                        }
                    }
                }
                l.hp.push(now);
                l.go.push(best);
            }
            l.hp.reverse();
            l.go.reverse();
        }
        Some(l)
    }

    /// The frosts on the board that go off within `deep` ticks: when, whom they can hit (0: the seeker `x`), where, and what that
    /// is worth to the seeker.
    pub(crate) fn frosts(&self, e: &Engine, s: &State, x: usize, deep: usize) -> Vec<(usize, usize, Vec<u16>, f32)> {
        let all = s.areas().iter().map(|a| {
            let (t, hits) = ((a.explodes_tick - s.tick + 1).max(1) as usize, 1 - a.owner as usize);
            let power = s.fighters[a.owner as usize].power_until >= a.explodes_tick;
            let more = e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| power).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32);
            let near = (0..self.m.tiles.len()).filter(|b| { let p = self.m.tile(self.m.tiles[*b]); chebyshev(p, a.pos) <= a.radius && e.map.in_blast(a.pos, a.radius, p) });
            (t, (hits != x) as usize, near.map(|b| b as u16).collect(), if hits == x { -1.0 } else { 1.0 } * a.damage as f32 * more)
        });
        all.filter(|f| f.0 <= deep).collect()
    }

    /// What the zone takes from fighter `x` by tile, `t` + 1 ticks from now (it moves first, then the zone bites); at the last of
    /// the ticks also what it takes until the fighter is back in, a step in two ticks: where it may step at once, and where it may not.
    fn zone(&self, e: &Engine, s: &State, x: usize, deep: usize) -> Vec<[Vec<f32>; 2]> {
        let (z, f) = (&e.rules.zone, &s.fighters[x]);
        let a_tick = (z.damage_base + z.damage_step * f.ticks_outside.div_euclid(z.damage_step_ticks)) as f32;
        let radius = |t: i32| crate::step::zone_radius_at(&e.rules, &e.map, s.tick + t);
        let far: Vec<i32> = self.m.tiles.iter().map(|t| chebyshev(self.m.tile(*t), e.map.center)).collect();
        let late = self.zone_late(e, s, deep);
        (0..deep as i32).map(|t| [2, 1].map(|sooner| far.iter().enumerate().map(|(k, far)| {
            let now = (*far > radius(t - 1)) as i32;
            // (the step back in comes before the bite of its tick)
            let back = if t + 1 == deep as i32 { (0..=ZONE_AHEAD).map(|k| 2 * (far - radius(t + k)) - sooner - k).max().unwrap_or(0).max(0) } else { 0 };
            now as f32 * a_tick + (back as f32 * a_tick).max(if t + 1 == deep as i32 { late.get(k).copied().unwrap_or(0.0) } else { 0.0 })
        }).collect())).collect()
    }

    /// What it costs to be on a tile `t` ticks from now for the zone that is about to shrink. Empty: nothing anywhere.
    pub(crate) fn zone_late(&self, e: &Engine, s: &State, t: usize) -> Vec<f32> {
        let radius = |k: i32| crate::step::zone_radius_at(&e.rules, &e.map, s.tick + t as i32 + k);
        let Some(next) = (0..=LATE.1).map(radius).find(|r| *r < radius(-1)) else { return Vec::new() };
        self.m.tiles.iter().map(|t| LATE.0 * (chebyshev(self.m.tile(*t), e.map.center) - next - 1).max(0) as f32).collect()
    }

    /// What the zone takes from fighter `x` by tile where a setup is played `t` ticks from now: its three ticks, then the way back in. Empty: nothing anywhere.
    pub(crate) fn zone_out(&self, e: &Engine, s: &State, x: usize, t: i32) -> Vec<f32> {
        let z = &e.rules.zone;
        let a_tick = (z.damage_base + z.damage_step * s.fighters[x].ticks_outside.div_euclid(z.damage_step_ticks)) as f32;
        let radius: Vec<i32> = (0..=ZONE_AHEAD).map(|k| crate::step::zone_radius_at(&e.rules, &e.map, s.tick + t + k)).collect();
        let back = |far: i32| (0..).zip(&radius).map(|(k, r)| 2 * (far - r) - 1 - k).max().unwrap_or(0);
        let out: Vec<f32> = self.m.tiles.iter().map(|t| back(chebyshev(self.m.tile(*t), e.map.center))).map(|b| if b > 0 { (b + SETUP_TICKS) as f32 * a_tick } else { 0.0 }).collect();
        if out.iter().all(|x| *x == 0.0) { Vec::new() } else { out }
    }

    /// The pads fighter `x` can be on within `REAL` ticks and have something of.
    fn pads(&self, e: &Engine, s: &State, x: usize, feet: &Feet) -> Vec<Target> {
        // (slowed or stunned: as from the nearest wait of the map once that is over)
        let w = wait_of(s, x);
        let (at, late) = self.facts.at(s, x).map_or_else(|| ((self.m.tile_at(s.fighters[x].pos), feet.near[feet.waits.iter().position(|y| *y == w).unwrap()]), w.held.max(w.step - 1).max(0) as usize), |at| (at, 0));
        let heals = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        let all = e.map.pads.iter().enumerate().map(|(k, d)| {
            let there = Facts::pad_clock(s, k);
            let clock = there.max(1);
            let worth = if d.kind == PadKind::Power { POWER } else { HEAL * heals.min(e.rules.max_hp - s.fighters[x].hp) as f32 };
            Target { tile: self.m.place(self.m.tile_at(d.pos)) as u16, clock, first: clock.max(late + self.facts.turns_to(at, d.pos)), there, worth, power: d.kind == PadKind::Power }
        });
        all.filter(|p| p.first <= self.real && p.worth > 0.0).collect()
    }

    /// What the pairs of places at the last tick gone through are worth from there on.
    fn end(&self, l: &Look, t: usize) -> (Vec<f32>, Vec<u8>) {
        let [ours, theirs] = [&l.places[0][t], &l.places[1][t]];
        let mut hp = Vec::with_capacity(ours.list.len() * theirs.list.len());
        let mut go = Vec::with_capacity(hp.capacity());
        for (a, wa) in &ours.list {
            for (b, wb) in &theirs.list {
                let (x, g) = self.later(l, *a as usize, *wa as usize, *b as usize, *wb as usize);
                hp.push(x);
                go.push(g);
            }
        }
        (hp, go)
    }

    /// `Still` for any of the seeker's tiles.
    fn later(&self, l: &Look, a: usize, wa: usize, b: usize, wb: usize) -> (f32, u8) {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let (home, mirror) = self.home[a];
        let k = ((home * w + l.feet.near[wa]) * w + l.feet.near[wb]) * n + self.mirrored[mirror][b] as usize;
        let s = &(if l.sure { &self.sure } else { &self.still })[l.still];
        let go = s.go[k];
        (s.hp[k] as f32 / PER_HP, if go >= PAD { go } else { self.m.flip_go(go as usize, self.m.mirrors[mirror]) as u8 })
    }

    /// The setups hot at tick `t` laid on the pairs of places there are then; `from`: where each pair's begin in `hot`.
    fn lay_places(&self, l: &Look, t: usize, hot: &[Hot], from: &[u32], hp: &mut [f32], go: &mut [u8]) {
        let [ours, theirs] = [&l.places[0][t], &l.places[1][t]];
        let (n, w, wide) = (self.m.tiles.len(), l.feet.n(), theirs.list.len());
        let tiles = |p: &Places| -> Vec<(usize, Vec<(usize, u16)>)> {
            let all = (0..n).map(|a| (a, (0..w).filter(|x| p.at[a * w + x] != NONE).map(|x| (x, p.at[a * w + x])).collect::<Vec<_>>()));
            all.filter(|x| !x.1.is_empty()).collect()
        };
        let (rows, cols) = (tiles(ours), tiles(theirs));
        for (a, rows) in &rows {
            for (b, cols) in &cols {
                let pair = self.pairs[a * n + b];
                if pair == u32::MAX {
                    continue;
                }
                for h in &hot[from[pair as usize] as usize..from[pair as usize + 1] as usize] {
                    if (h.from as usize) > t || (h.to as usize) < t {
                        continue;
                    }
                    let net = self.pack.at(h.place as usize).net;
                    let [us, them] = self.feet(h.place as usize, &l.feet.waits);
                    for (_, i) in rows.iter().filter(|x| us >> x.0 & 1 != 0) {
                        for (_, j) in cols.iter().filter(|x| them >> x.0 & 1 != 0) {
                            let k = *i as usize * wide + *j as usize;
                            if net > hp[k] {
                                (hp[k], go[k]) = (net, START);
                            }
                        }
                    }
                }
            }
        }
    }

    /// As `step` with the other playing its best to get away: what a turn is worth when each moves without knowing the
    /// other's move.
    fn step_sure(&self, l: &Look, t: usize, then: &[f32]) -> (Vec<f32>, Vec<u8>) {
        let (w, f) = (l.feet.n(), &l.feet);
        let [ours, theirs, ours2, theirs2] = [&l.places[0][t], &l.places[1][t], &l.places[0][t + 1], &l.places[1][t + 1]];
        let (wide, wide2) = (theirs.list.len(), theirs2.list.len());
        let theirs_to: Vec<Vec<(usize, usize)>> = theirs.list.iter().map(|(b, wb)| self.moves(f, 1, t, *b as usize, *wb as usize).map(|(g, wb2)| (g, theirs2.at[self.to[g][*b as usize] as usize * w + wb2] as usize)).collect()).collect();
        // the most and the least a move of the other's leaves, by where the seeker is then
        let ends: Vec<Vec<(f32, f32)>> = parallel(ours2.list.len(), |i| {
            let from = &then[i * wide2..][..wide2];
            theirs_to.iter().map(|to| to.iter().filter(|x| x.1 < wide2).fold((f32::MIN, f32::MAX), |s, x| (s.0.max(from[x.1]), s.1.min(from[x.1])))).collect()
        });
        let rows: Vec<(Vec<f32>, Vec<u8>)> = parallel(ours.list.len(), |i| {
            let (a, wa) = (ours.list[i].0 as usize, ours.list[i].1 as usize);
            let (mut hp, mut best) = (vec![0.0f32; wide], vec![0u8; wide]);
            let goes: Vec<(usize, usize, usize)> = self.moves(f, 0, t, a, wa).map(|(g, wa2)| (g, wa2, ours2.at[self.to[g][a] as usize * w + wa2] as usize)).collect();
            for (j, (b, wb)) in theirs.list.iter().enumerate().filter(|x| x.1 .0 as usize != a) {
                let (b, wb) = (*b as usize, *wb as usize);
                let cell = self.bump(a, f.can[wa], f.can[wb]).find(|x| x.0 == b).map(|x| x.1);
                let (hi, lo) = goes.iter().map(|g| ends[g.2][j]).fold((f32::MIN, f32::MIN), |s, x| (s.0.max(x.0), s.1.max(x.1)));
                if cell.is_none() && hi <= lo {
                    (hp[j], best[j]) = (FADE * hi, goes.iter().find(|g| ends[g.2][j].1 >= hi).map_or(0, |g| g.0 as u8));
                    continue;
                }
                // (its wait after each of its moves: where it bumps into the other it still made that move)
                let waits: Vec<usize> = if cell.is_some() { self.moves(f, 1, t, b, wb).map(|x| x.1).collect() } else { Vec::new() };
                let worth = |r: usize, c: usize| {
                    let ((ga, wa2, i2), (gb, j2)) = (goes[r], theirs_to[j][c]);
                    match cell {
                        Some(cell) => {
                            let (a2, b2) = cell[ga][gb];
                            then[ours2.at[a2 as usize * w + wa2] as usize * wide2 + theirs2.at[b2 as usize * w + waits[c]] as usize]
                        }
                        None => then[i2 * wide2 + j2],
                    }
                };
                let (x, go) = game(goes.len(), theirs_to[j].len(), &worth);
                (hp[j], best[j]) = (FADE * x, goes[go].0 as u8);
            }
            (hp, best)
        });
        let mut out = (Vec::with_capacity(ours.list.len() * wide), Vec::with_capacity(ours.list.len() * wide));
        rows.into_iter().for_each(|(hp, go)| {
            out.0.extend(hp);
            out.1.extend(go);
        });
        out
    }

    /// The turn on the board as a game of the seeker's moves (rows) against the other's, each without knowing the other's:
    /// for each move of the seeker's what it brings against the other's best mix, and for each of the other's what it leaves
    /// against the seeker's. `Look::sure` only.
    pub fn both(&self, l: &Look) -> [[f32; GOS]; 2] {
        let ((a, wa), (b, wb)) = (l.places[0][0].list[0], l.places[1][0].list[0]);
        let goes: [Vec<usize>; 2] = [(0, a, wa), (1, b, wb)].map(|(k, t, w)| self.moves(&l.feet, k, 0, t as usize, w as usize).map(|x| x.0).collect());
        let cell: Vec<Vec<f32>> = goes[0].iter().map(|x| goes[1].iter().map(|y| self.after(l, *x, *y)).collect()).collect();
        let (p, q) = crate::reach::play(goes[0].len(), goes[1].len(), &|r, c| cell[r][c], 2000);
        let mut out = [[0.0; GOS]; 2];
        goes[0].iter().enumerate().for_each(|(r, g)| out[0][*g] = cell[r].iter().zip(&q).map(|(x, q)| x * q).sum());
        goes[1].iter().enumerate().for_each(|(c, g)| out[1][*g] = cell.iter().zip(&p).map(|(x, p)| x[c] * p).sum());
        out
    }

    /// One tick back, from what the pairs of places at tick `t` + 1 are worth to those at `t`.
    fn step(&self, l: &Look, t: usize, then: &[f32]) -> (Vec<f32>, Vec<u8>) {
        if l.sure {
            return self.step_sure(l, t, then);
        }
        let (n, w, f) = (self.m.tiles.len(), l.feet.n(), &l.feet);
        let [ours, theirs, ours2, theirs2] = [&l.places[0][t], &l.places[1][t], &l.places[0][t + 1], &l.places[1][t + 1]];
        let (wide, wide2) = (theirs.list.len(), theirs2.list.len());
        // the other's move first; its places go by wait, so each run of them has the same moves
        let mut runs: Vec<(usize, usize, Vec<(usize, Vec<u16>)>)> = Vec::new();
        for run in theirs.list.chunk_by(|x, y| x.1 == y.1) {
            let (first, wb) = (runs.last().map_or(0, |r: &(usize, usize, _)| r.1), run[0].1 as usize);
            let goes = (0..GOS).filter(|g| *g == 0 || f.can[wb] >> (kind(*g) - 1) & 1 != 0);
            // (where it cannot make the move at all its odds are 0; from a frost the step costs it more)
            let wait = |b: u16, g: usize| f.next[wb][if kind(g) == 1 && f.icy(1, t, self.m.tiles[b as usize]) { 3 } else { kind(g) }];
            let to = goes.map(|g| (g, run.iter().map(|x| theirs2.at[self.to[g][x.0 as usize] as usize * w + wait(x.0, g)]).collect())).collect();
            runs.push((first, first + run.len(), to));
        }
        let on = l.go.last().unwrap();
        let clear: Vec<f32> = on.iter().map(|x| if *x == START { self.clear } else { 1.0 }).collect();
        let (mut after, mut all) = (vec![0.0f32; ours2.list.len() * wide], vec![0.0f32; wide]);
        for (i, (a, _)) in ours2.list.iter().enumerate() {
            let (from, out, odds) = (&then[i * wide2..][..wide2], &mut after[i * wide..][..wide], &l.odds[*a as usize]);
            let clear = &clear[i * wide2..][..wide2];
            all.fill(0.0);
            for (first, end, goes) in &runs {
                let (run, out, all) = (&theirs.list[*first..*end], &mut out[*first..*end], &mut all[*first..*end]);
                let can = f.can[run[0].1 as usize];
                for (g, to) in goes {
                    let p = &odds[(can * GOS + g) * n..][..n];
                    for (((out, all), x), to) in out.iter_mut().zip(all.iter_mut()).zip(run).zip(to) {
                        if let Some(from) = from.get(*to as usize) {
                            let p = p[x.0 as usize] * clear[*to as usize];
                            *out += p * from;
                            *all += p;
                        }
                    }
                }
            }
            out.iter_mut().zip(&all).filter(|x| *x.1 > 0.0).for_each(|(out, all)| *out /= all);
        }
        let (mut hp, mut best) = (vec![f32::MIN; ours.list.len() * wide], vec![0u8; ours.list.len() * wide]);
        for (i, (a, wa)) in ours.list.iter().enumerate() {
            let (a, wa) = (*a as usize, *wa as usize);
            let (hp, best) = (&mut hp[i * wide..][..wide], &mut best[i * wide..][..wide]);
            let goes: Vec<(usize, usize)> = self.moves(f, 0, t, a, wa).collect();
            for (go, wa2) in &goes {
                let src = &after[ours2.at[self.to[*go][a] as usize * w + wa2] as usize * wide..][..wide];
                for ((hp, best), x) in hp.iter_mut().zip(best.iter_mut()).zip(src) {
                    if *x > *hp {
                        (*hp, *best) = (*x, *go as u8);
                    }
                }
            }
            for wb in 0..w {
                for (b, cell) in self.bump(a, f.can[wa], f.can[wb]) {
                    let j = theirs.at[b * w + wb];
                    if j == NONE {
                        continue;
                    }
                    let (hp, best) = (&mut hp[j as usize], &mut best[j as usize]);
                    (*hp, *best) = (f32::MIN, 0);
                    for (go, wa2) in &goes {
                        let odds = &l.odds[self.seen(a, b, *go)];
                        let x = mean(self.clear, self.moves(f, 1, t, b, wb).map(|(gb, wb2)| {
                            let (a2, b2) = cell[*go][gb];
                            let k = ours2.at[a2 as usize * w + wa2] as usize * wide2 + theirs2.at[b2 as usize * w + wb2] as usize;
                            (odds[(f.can[wb] * GOS + gb) * n + b], then[k], on[k] == START)
                        }));
                        if x > *hp {
                            (*hp, *best) = (x, *go as u8);
                        }
                    }
                }
            }
            (0..w).filter(|wb| theirs.at[a * w + wb] != NONE).for_each(|wb| hp[theirs.at[a * w + wb] as usize] = 0.0);
            hp.iter_mut().for_each(|x| *x *= FADE);
        }
        (hp, best)
    }

    /// What the seeker expects after a first move of its own and one of the other's.
    pub fn after(&self, l: &Look, ours: usize, theirs: usize) -> f32 {
        self.after_on(l, ours, theirs).0
    }

    /// The same, and whether a setup is on then.
    pub fn after_on(&self, l: &Look, ours: usize, theirs: usize) -> (f32, bool) {
        let (w, (a, wa), (b, wb)) = (l.feet.n(), l.places[0][0].list[0], l.places[1][0].list[0]);
        let (a, b) = (a as usize, b as usize);
        let end = |k: usize, a: usize, w: usize, g: usize| self.moves(&l.feet, k, 0, a, w).find(|x| x.0 == g).map(|x| x.1);
        let (Some(wa2), Some(wb2)) = (end(0, a, wa as usize, ours), end(1, b, wb as usize, theirs)) else { return (0.0, false) };
        let (a2, b2) = self.meet(a, b, ours, theirs);
        let k = l.places[0][1].at[a2 * w + wa2] as usize * l.places[1][1].list.len() + l.places[1][1].at[b2 * w + wb2] as usize;
        (FADE * l.hp[0][k], l.go[0][k] == START)
    }

    /// What each first move of the seeker's is worth against the other's by its odds, in hp.
    pub fn firsts(&self, l: &Look) -> [Option<f32>; GOS] {
        let (n, (a, wa), (b, wb)) = (self.m.tiles.len(), l.places[0][0].list[0], l.places[1][0].list[0]);
        let (a, b, can) = (a as usize, b as usize, l.feet.can[wb as usize]);
        std::array::from_fn(|go| {
            self.moves(&l.feet, 0, 0, a, wa as usize).find(|x| x.0 == go)?;
            let odds = &l.odds[self.seen(a, b, go)];
            Some(self.moves(&l.feet, 1, 0, b, wb as usize).map(|(g, _)| if can == 0 { 1.0 } else { odds[(can * GOS + g) * n + b] } * self.after(l, go, g)).sum())
        })
    }

    /// The seeker's best first move by what it expects to get into, over the other's moves by their odds, and what that is.
    pub fn first(&self, l: &Look) -> (usize, f32) {
        let ((a, wa), (b, wb)) = (l.places[0][0].list[0], l.places[1][0].list[0]);
        let (a, b, n, can) = (a as usize, b as usize, self.m.tiles.len(), l.feet.can[wb as usize]);
        let worth = |go: usize| {
            let seen = self.seen(a, b, go);
            mean(self.clear, self.moves(&l.feet, 1, 0, b, wb as usize).map(|(g, _)| {
                let (hp, on) = self.after_on(l, go, g);
                (if can == 0 { 1.0 } else { l.odds[seen][(can * GOS + g) * n + b] }, hp, on)
            }))
        };
        self.moves(&l.feet, 0, 0, a, wa as usize).map(|(go, _)| (go, worth(go))).fold((0, f32::MIN), |x, y| if y.1 > x.1 { y } else { x })
    }

    fn meet(&self, a: usize, b: usize, ga: usize, gb: usize) -> (usize, usize) {
        match self.near[a].iter().find(|x| x.0 as usize == b) {
            Some((_, cell)) => (cell[ga][gb].0 as usize, cell[ga][gb].1 as usize),
            None => (self.to[ga][a] as usize, self.to[gb][b] as usize),
        }
    }

    /// Plays on from a first move of the seeker's, it by what `look` says and the other by its odds, for `ticks` ticks:
    /// what it gets into, when and how likely.
    pub fn follow(&self, l: &Look, first: usize, ticks: usize) -> Found {
        let (n, w) = (self.m.tiles.len(), l.feet.n());
        type At = (usize, usize, usize, usize);
        let ((a, wa), (b, wb)) = (l.places[0][0].list[0], l.places[1][0].list[0]);
        // (past the ticks with real waits the odds are those of a calm map)
        let calm = |a: usize, can: usize, b: usize| {
            let of = |g: usize| self.plain[((a * 4 + can) * GOS + g) * n + b];
            let most = (0..GOS).map(of).fold(f32::MIN, f32::max);
            let p: [f32; GOS] = std::array::from_fn(|g| if of(g) > f32::MIN { (of(g) - most).exp() } else { 0.0 });
            let all: f32 = p.iter().sum();
            p.map(|p| p / all)
        };
        // the seeker's move, or that something is on, in a position `t` ticks on
        let go_at = |t: usize, (a, wa, b, wb): At| {
            if t <= l.deep() {
                l.go[t - 1][l.places[0][t].at[a * w + wa] as usize * l.places[1][t].list.len() + l.places[1][t].at[b * w + wb] as usize]
            } else {
                self.later(l, a, wa, b, wb).1
            }
        };
        let spread = |t: usize, to: &mut Vec<(At, f32)>, (a, wa, b, wb): At, ga: usize, p: f32| {
            let Some((_, wa2)) = self.moves(&l.feet, 0, t, a, wa).find(|x| x.0 == ga) else { return };
            let (seen, can) = (self.seen(a, b, ga), l.feet.can[wb]);
            let late = if t >= l.deep() && can > 0 { Some(calm(seen, can, b)) } else { None };
            let from = to.len();
            for (gb, wb2) in self.moves(&l.feet, 1, t, b, wb) {
                let (a2, b2) = self.meet(a, b, ga, gb);
                let q = if can == 0 { 1.0 } else { late.map_or_else(|| l.odds[seen][(can * GOS + gb) * n + b], |o| o[gb]) };
                let at = (a2, wa2, b2, wb2);
                to.push((at, if go_at(t + 1, at) == START { q * self.clear } else { q }));
            }
            let all: f32 = to[from..].iter().map(|x| x.1).sum();
            to[from..].iter_mut().for_each(|x| x.1 *= p / all.max(1e-9));
        };
        let mut mass: Vec<(At, f32)> = Vec::new();
        spread(0, &mut mass, (a as usize, wa as usize, b as usize, wb as usize), first, 1.0);
        let mut found = Found { go: first, ..Default::default() };
        let mut ends: std::collections::HashMap<(Option<u32>, usize), (f32, [u16; 2])> = Default::default();
        for t in 1..=ticks {
            let mut next = Vec::new();
            mass.sort_unstable_by_key(|x| x.0);
            for same in mass.chunk_by(|x, y| x.0 == y.0) {
                let ((a, wa, b, wb), p) = (same[0].0, same.iter().map(|x| x.1).sum::<f32>());
                if p < 1e-5 {
                    continue;
                }
                let go = go_at(t, (a, wa, b, wb));
                if go < PAD {
                    spread(t, &mut next, (a, wa, b, wb), go as usize, p);
                    continue;
                }
                let tiles = [self.m.tiles[a], self.m.tiles[b]];
                let (what, hp) = {
                    let left = |k: usize| {
                        let ((x, power), feet) = (l.with[k], l.feet.waits[[wa, wb][k]]);
                        let run = |k: usize| x[k].saturating_sub(t as u8);
                        let lasts = l.still >> k & 1 != 0;
                        ([feet.held as u8, feet.step as u8, feet.dash as u8, run(3), run(4), run(5)], if lasts { 15 } else { (power - t as i32).max(0) })
                    };
                    let pad = l.pads.iter().find(|p| go == PAD && p.tile as usize == a);
                    if let Some(p) = pad { (None, p.worth) } else { match self.pack.best(tiles[0] as usize, tiles[1] as usize, query(&left(0), &left(1))) {
                        Some(on) => (Some(on.place as u32), self.pack.win(on).net),
                        None => (None, 0.0),
                    } }
                };
                found.odds += p;
                found.ticks += p * t as f32;
                found.hp += p * hp;
                ends.entry((what, t)).or_insert((0.0, tiles)).0 += p;
            }
            mass = next;
        }
        found.ticks /= found.odds.max(1e-9);
        found.hp /= found.odds.max(1e-9);
        found.ends = ends.into_iter().map(|((what, t), (p, tiles))| (what, t, p, tiles)).collect();
        found.ends.sort_by(|a, b| b.2.total_cmp(&a.2));
        found.ends.truncate(5);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::turn_of;
    use crate::setupbook::weapons;
    use crate::turn::{AttackIn, TargetIn};
    use crate::RawTurn;

    /// Slowed, stunned and with frost on the board: every move of both leads where the engine puts them, with the wait it gives them.
    #[test]
    fn waits_of_slowed_and_stunned_fighters_are_the_engines() {
        let e = Engine::shipped("columns-21");
        let (pack, _) = Pack::new(&e, "");
        let c = Crossing::new(&e, Facts::of(&e), &pack, vec![0.0; habits::WEIGHTS]);
        let kinds = weapons(&e);
        let mut r = 7u64;
        let mut dice = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 20) as usize % n
        };
        let (mut slowed, mut stunned, mut icy, mut seen) = (0, 0, 0, 0);
        for game in 0..300 {
            let mut s = e.new_match(game);
            // (next to each other, so that pushes and frosts land)
            let near: Vec<_> = c.m.tiles.iter().map(|t| c.m.tile(*t)).collect();
            s.fighters[0].pos = near[dice(near.len())];
            let by: Vec<_> = near.iter().filter(|p| chebyshev(**p, s.fighters[0].pos) == 1).collect();
            s.fighters[1].pos = *by[dice(by.len())];
            for _ in 0..40 {
                if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
                    break;
                }
                let f = c.feet_of(&e, &s, [0, 1]);
                let at = [0, 1].map(|i| (c.m.place(c.m.tile_at(s.fighters[i].pos)), f.waits.iter().position(|w| *w == wait_of(&s, i)).unwrap()));
                let goes = [0, 1].map(|i| c.moves(&f, i, 0, at[i].0, at[i].1).collect::<Vec<_>>());
                for go in 0..GOS {
                    for i in 0..2 {
                        assert_eq!(goes[i].iter().any(|g| g.0 == go), habits::may(&e, &s, i, go), "{:?} {go}", s.fighters[i]);
                    }
                }
                for (ga, wa) in &goes[0] {
                    for (gb, wb) in &goes[1] {
                        let mut n = s;
                        // (frosts that go off, pads and the zone change hp only)
                        e.step(&mut n, &[turn_of(*ga), turn_of(*gb)]);
                        if n.fighters.iter().any(|f| !f.alive) {
                            continue;
                        }
                        let (a, b) = c.meet(at[0].0, at[1].0, *ga, *gb);
                        assert_eq!([c.m.tile(c.m.tiles[a]), c.m.tile(c.m.tiles[b])], [n.fighters[0].pos, n.fighters[1].pos]);
                        assert_eq!([f.waits[*wa], f.waits[*wb]], [wait_of(&n, 0), wait_of(&n, 1)], "{ga} {gb} {:?}", s.fighters);
                        seen += 1;
                    }
                }
                slowed += f.waits[at[0].1].step.max(f.waits[at[1].1].step).gt(&1) as usize;
                stunned += s.fighters.iter().any(|x| x.state == crate::state::FState::Stunned) as usize;
                icy += f.slows.iter().any(|x| !x.is_empty()) as usize;
                // on with any moves, a push or a frost
                let turns: [RawTurn; 2] = [0, 1].map(|i| {
                    let mut t = turn_of(goes[i][dice(goes[i].len())].0);
                    let kind = kinds[1 + dice(2)];
                    if dice(2) == 0 {
                        t.attack = AttackIn::Named { attack: kind as u8, target: TargetIn::Tile(s.fighters[1 - i].pos) };
                    }
                    t
                });
                e.step(&mut s, &turns);
            }
        }
        assert!(slowed > 200 && stunned > 200 && icy > 200 && seen > 10_000, "{slowed} {stunned} {icy} {seen}");
    }
}

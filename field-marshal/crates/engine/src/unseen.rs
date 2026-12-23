//! The turns in which neither fighter sees the other: where they can be, where they think we are, what their shots
//! from out of sight cost us move by move, and what ours are worth.
//!
//! What is known of a fighter that is out of sight is a [`Guess`]: how likely each tile is with each wait of its feet. In
//! sight it is one position. From then on it spreads tick by tick over the moves the fighter has, by how often real ones
//! make them out of sight (`habits::Part::Dark`), and is narrowed by everything we are told: the tiles we see without it,
//! the tile a shot of theirs was fired from and when, a pad we find empty and when it was taken. One that leads, has the
//! power-up or knows our dash spent comes after us more, one that knows us powered less (`STAND`; `bin/hidstep`).
//!
//! They hold the same picture of us. Sight goes both ways, so it starts from the same moment, and we know where they can
//! be, so also what they can see. A shot at someone out of sight is aimed where that picture says it meets the most
//! ([`Aim`]: only what it hits before the one it is shot at sees it and has a way out left, `dangers::late_hits`).

use crate::geom::{chebyshev, P};
use crate::habits::{self, FEET, ZONE};
use crate::map::PadKind;
use crate::stillworth::Worth;
use crate::movemap::dangers::{Dodge, Late};
use crate::movemap::facts::Facts;
use crate::movemap::{parallel, Board, Mirror, MoveMap, Wait, GOS};
use crate::observe::{can_see, View};
use crate::rules::AttackKind;
use crate::state::FState;
use crate::step::zone_radius_at;
use crate::Engine;
use std::collections::VecDeque;
use std::sync::OnceLock;

/// The ticks kept to go back to when a shot or a pad tells where they were.
const PAST: usize = 48;
/// Ticks of flight looked at: what a shot meets later than that is not counted.
pub const FLIGHT: usize = 4;

/// How often songbird shoots at someone out of sight: the share of the turns with the gun ready in which it does (`bin/unseen`).
pub const FIRES: f32 = 0.6;
/// Songbird does in that many, our own bots in 0.075. So it is learned in the game: what is taken for likely before anything is
/// known, and how many shots that counts for.
const FIRES_FIRST: f32 = 0.3;
const FIRST_COUNTS: f32 = 1.0;
/// Which aim it takes: how much each meets as a share of the best one, to this power, which grows by the second number for every `e` times the best one meets
/// more than a tenth; all but a part `ANY` that goes anywhere. In a part `KNOWS` of its shots it goes by where we really were before the turn, not by its picture
/// of us. Counted from 6,000 of its shots each on columns and pillars, half of the games to fit and half to test: a shot of its is on us 0.09 times on pillars,
/// said 0.06, and 0.08 on columns, said 0.08 (`hidbot --aims`).
const KEEN: (f32, f32) = (1.24, 0.19);
const ANY: f32 = 0.06;
const KNOWS: f32 = 0.18;
/// A tile they are on less likely than this is left out.
const LEAST: f32 = 0.0003;
/// The turns in which a shot of theirs is reckoned with, and the ticks our own moves are planned for.
const TURNS: usize = 3;
pub(crate) const PLAN: usize = 5;
/// Songbird's shots hit this much more often than `Unseen::risk` says (39 for 25 in 60 games).
const REAL: f32 = 1.5;
/// In the settled tables: hp a tick from songbird's shots without an aim, up to this many tiles away (1,674 games, columns-guns6-dec23.json).
const BLIND: [(i32, f32); 6] = [(2, 0.491), (4, 0.237), (6, 0.148), (8, 0.1), (12, 0.043), (99, 0.033)];

/// How likely a fighter is on each tile with each wait: by tile (its place in `MoveMap::tiles`), then wait. Adds up to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess(pub Vec<f32>);

/// One way to shoot at someone who does not see it coming, from one tile.
#[derive(Clone, Debug)]
pub struct Aim {
    /// the shortest direction to aim in
    pub dir: P,
    pub hits: Vec<Late>,
}

/// All aims of a map in one piece: what each hits as places in a [`Sums`].
struct Aims {
    /// the sets of waits there are
    sets: Vec<u32>,
    /// by the shooter's tile, its first aim; by aim, its direction and its first hit
    first: Vec<u32>,
    dir: Vec<P>,
    from: Vec<u32>,
    hits: Vec<u32>,
    /// by aim and tick of its flight, the place the shot is on after it (`NOWHERE`: over, or not above the floor)
    flights: Vec<[u16; FLIGHT]>,
}

const NOWHERE: u16 = u16::MAX;

/// A shot they may have fired out of our sight.
#[derive(Clone, Copy)]
struct Shot {
    aim: u32,
    /// ticks it has flown
    flown: u8,
    chance: f32,
}

/// Where they are after each of the next ticks, where they think we are, and where they would if they knew where we are now.
pub type Next = [Vec<Guess>; 3];

/// Numbers by tick, set of waits and tile: how likely someone is there then with one of these waits.
type Sums = Vec<f32>;

/// The same for where they think we are and where they would if they knew, one after the other as in `Next`.
type Both = [Sums; 2];

/// What stays the same for a map.
pub struct Tables<'a> {
    pub e: &'a Engine,
    pub m: &'a MoveMap,
    pub facts: &'a Facts,
    /// tiles and waits
    pub n: usize,
    pub w: usize,
    weights: Vec<f32>,
    /// how much the habits count beside the rest, and the rest (`COMES`)
    habit: f32,
    comes: [f32; COMES],
    /// what the weights make of every move, no pad near its time and the zone wide: by the home of the one it hides from, by
    /// what it may do and move, by its tile (`habits::sums`)
    plain: Vec<f32>,
    /// by move and tile, where it leads
    pub(crate) to: Vec<Vec<u16>>,
    /// by wait: what it may do (1 step, 2 dash, 3 both), and the wait after standing, a step, a dash
    can: Vec<usize>,
    next: Vec<[usize; 3]>,
    /// by tile, what is seen from there, by place
    pub sees: Vec<Vec<bool>>,
    /// by pad, tile and wait: the turns to it
    pub(crate) turns: Vec<Vec<u8>>,
    aims: Aims,
    /// how much a fighter that waits on a tile sees, and from how many tiles out of its sight one with everything ready can
    /// come and shoot so that it is hit whatever it does, or dash beside it and push it into a wall
    pub outlook: Vec<Outlook>,
    pub(crate) dodge: Dodge<'a>,
    seen_from: Vec<Board>,
    /// by tick, from the first on at which a fighter can be late: what the zone takes at the least from one that stands on a tile with a wait after its turn on
    /// that tick, on it and on all the ticks after it, in hp (`zone_costs`)
    zone: (i32, Vec<Vec<u8>>),
}

/// `Tables::zone`, worked out from the last tick back. (That the hp it takes grows with the ticks in a row outside is left out.)
fn zone_costs(e: &Engine, m: &MoveMap, to: &[Vec<u16>], next: &[[usize; 3]]) -> (i32, Vec<Vec<u8>>) {
    let (n, w, full) = (m.tiles.len(), next.len(), zone_radius_at(&e.rules, &e.map, 0));
    let far: Vec<i32> = m.tiles.iter().map(|t| chebyshev(m.tile(*t), e.map.center)).collect();
    let mut by_tick: Vec<Vec<u8>> = vec![vec![0; n * w]];
    for tick in (0..e.rules.max_ticks).rev() {
        // (the zone of a tick is the one that the tick before left)
        let radius = zone_radius_at(&e.rules, &e.map, tick - 1);
        let then = by_tick.last().unwrap();
        let now: Vec<u8> = (0..n).flat_map(|a| {
            let lost = if far[a] > radius { e.rules.zone.damage_base as u8 } else { 0 };
            next.iter().map(move |x| {
                let of = |kind: usize, moves: std::ops::Range<usize>| if x[kind] == usize::MAX { u8::MAX } else { moves.map(|g| then[to[g][a] as usize * w + x[kind]]).min().unwrap() };
                lost.saturating_add(of(0, 0..1).min(of(1, 1..9)).min(of(2, 9..GOS)))
            }).collect::<Vec<_>>()
        }).collect();
        if radius == full && now.iter().all(|x| *x == 0) {
            by_tick.reverse();
            return (tick + 1, by_tick);
        }
        by_tick.push(now);
    }
    by_tick.reverse();
    (0, by_tick)
}

/// The wait of the gun, and how often its shots turn.
fn gun_of(e: &Engine) -> (i32, i32) {
    e.rules.attacks.iter().find_map(|a| match a.kind { AttackKind::Projectile { bounces, .. } => Some((a.cooldown, bounces)), _ => None }).unwrap()
}

/// How often they fire from out of sight when they can, by the waits after their move, for a fighter that fires as often as
/// `fires` on the whole. Songbird, 120 games: 84% of its turns with a step and 86% of those with a dash, 34% when it stands with
/// its dash ready and 53% with its dash waiting, none in the turn after a dash; 60% of all.
fn share(fires: f32, after: &Wait, dash: i32) -> f32 {
    let more = match after {
        w if w.held > 0 || w.step > 0 => 1.25,
        w if w.dash == dash - 2 => return 0.0,
        w if w.dash > 0 => -0.3,
        _ => -1.05,
    };
    let odds = fires / (1.0 - fires) * f32::exp(more);
    odds / (1.0 + odds)
}

/// A turn on, in which it is fired as often as `fires` if it is ready: how likely it is ready then, in one tick, in two ...
fn loaded(now: &[f32], fires: f32) -> Vec<f32> {
    let mut then = [&now[1..], &[now[0] * fires]].concat();
    then[0] += now[0] * (1.0 - fires);
    then
}

fn kind(go: usize) -> usize {
    (go > 0) as usize + (go > 8) as usize
}

/// How likely each aim from a tile is the one of a shot fired from there out of sight (`KEEN`): `meets`, how likely each meets us where they think we are, and where
/// we are.
fn aims_taken(meets: [&[f32]; 2], share: &mut Vec<f32>) {
    let n = meets[0].len();
    share.clear();
    share.resize(n, ANY / n as f32);
    for (meets, part) in meets.iter().zip([1.0 - KNOWS, KNOWS]) {
        let best = meets.iter().copied().fold(1e-6, f32::max);
        let keen = (KEEN.0 + KEEN.1 * (best.max(1e-3) / 0.1).ln()).max(0.1);
        // (most meet nothing: what is left of those keeps a tile from which no aim meets anything from being none)
        let none = 1e-4f32.powf(keen);
        let odds = |x: f32| if x > 0.0 { (x / best + 1e-4).powf(keen) } else { none };
        let all: f32 = meets.iter().map(|x| odds(*x)).sum();
        share.iter_mut().zip(*meets).for_each(|(s, x)| *s += (1.0 - ANY) * part * odds(*x) / all);
    }
}

impl<'a> Tables<'a> {
    /// `weights`: those of `habits::Part::Dark`, and after them how much they count and `COMES` (without: 1 and nothing).
    pub fn new(e: &'a Engine, facts: &'a Facts, mut weights: Vec<f32>) -> Tables<'a> {
        let rest = weights.split_off(habits::WEIGHTS);
        let habit = rest.first().copied().unwrap_or(1.0);
        let comes = std::array::from_fn(|k| rest.get(1 + k).copied().unwrap_or(0.0));
        let m = facts.m;
        let (n, w) = (m.tiles.len(), m.n_waits());
        let place = |t: u16| m.place(t) as u16;
        let to: Vec<Vec<u16>> = (0..GOS).map(|go| m.tiles.iter().map(|t| place(m.alone(*t, go))).collect()).collect();
        let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
        let next: Vec<[usize; 3]> = (0..w).map(|x| [0, 1, 9].map(|g| m.may(open, x, g).unwrap_or(usize::MAX))).collect();
        let can = next.iter().map(|n| (n[1] != usize::MAX) as usize | ((n[2] != usize::MAX) as usize) << 1).collect();
        let homes: Vec<usize> = m.homes.iter().map(|t| m.place(*t)).collect();
        let plain = habits::sums_of(facts, e, &crate::crossing::calm(e), 0, &weights, habits::Part::Dark, &homes);
        let sees = m.tiles.iter().map(|a| m.tiles.iter().map(|b| can_see(&e.rules, &e.map, m.tile(*a), m.tile(*b))).collect()).collect();
        let turns = e.map.pads.iter().map(|p| (0..n * w).map(|k| facts.turns_to((m.tiles[k / w], k % w), p.pos).min(255) as u8).collect()).collect();
        let dodge = Dodge::without_aims(e, m);
        let seen: Vec<Board> = parallel(n, |i| dodge.seen_from(m.tile(m.tiles[i])));
        let at_home = parallel(m.homes.len(), |h| aims(&dodge, m.tile(m.homes[h]), &seen));
        let aims: Vec<Vec<Aim>> = parallel(n, |i| {
            let (home, x) = m.home_of(m.tiles[i]);
            at_home[m.homes.binary_search(&home).unwrap()].iter().map(|a| mirrored(m, a, x)).collect()
        });
        let mut aims = Aims::new(n, &aims);
        aims.flights = (0..n).flat_map(|b| aims.of(b).map(move |a| (b, a))).map(|(b, a)| {
            let f = dodge.flight(m.tile(m.tiles[b]), aims.dir[a], FLIGHT);
            std::array::from_fn(|k| f[k].map_or(NOWHERE, |p| p as u16))
        }).collect();
        let outlook = (0..n).map(|a| Outlook::new(e, facts, a)).collect();
        let zone = zone_costs(e, m, &to, &next);
        Tables { e, m, facts, n, w, weights, habit, comes, plain, to, can, next, sees, turns, aims, outlook, dodge, seen_from: seen, zone }
    }

    /// What the zone takes at the least from a fighter that stands at this place with this wait after its turn on `tick`, on that tick and all after it.
    pub fn zone_from(&self, tick: i32, at: usize, wait: usize) -> f32 {
        let (first, by_tick) = &self.zone;
        by_tick.get((tick - first).max(0) as usize).map_or(0.0, |z| z[at * self.w + wait] as f32)
    }

    /// How big it is.
    pub fn about(&self) -> String {
        let a = &self.aims;
        let bytes = 4 * (a.hits.len() + a.from.len() + self.plain.len()) + 8 * a.dir.len();
        format!("{:.0} aims a tile, {:.1} hits an aim, {} sets of waits, {:.1} MB", a.dir.len() as f32 / self.n as f32, a.hits.len() as f32 / a.dir.len() as f32, a.sets.len(), bytes as f32 / 1e6)
    }

    /// The shot fired from tile `from` in this direction.
    pub fn aim(&self, from: P, dir: P) -> Aim {
        Aim { dir, hits: self.dodge.late_by_tick(from, dir, &self.dodge.aimed(from, dir), &self.seen_from, FLIGHT).0 }
    }

    /// The tick of its flight from which on a shot from here can't be got out of the way of any more by someone who doesn't see it coming before, and who stands so
    /// after each of the ticks (place, and what step and dash wait for and how long it is held, as in `setupbook::Waits`). None: it can.
    pub fn too_late(&self, from: P, dir: P, stood: &[(P, [u8; 3])]) -> Option<usize> {
        let on = |h: &Late| stood.get(h.tick as usize).is_some_and(|(p, w)| self.m.place(self.m.tile_at(*p)) == h.tile as usize && h.waits >> self.like(*w) & 1 != 0);
        self.aim(from, dir).hits.iter().filter(|h| on(h)).map(|h| h.tick as usize).min()
    }

    /// The wait on the list most like this one.
    fn like(&self, [held, step, dash]: [u8; 3]) -> usize {
        self.near((step as i32).min(1), dash as i32, held > 0)
    }

    /// As `meets`, with whoever is hit or has seen the shot taken out before the rest moves on.
    pub fn meets_once(&self, from: P, dir: P, g: &Guess, at: usize, tick: i32, pads: &[i32]) -> f32 {
        let (hits, seen) = self.dodge.late_by_tick(from, dir, &self.dodge.aimed(from, dir), &self.seen_from, FLIGHT);
        let odds = self.odds(at, &Known { tick, pads: pads.to_vec(), missing: 0.0, stand: [0.0; STAND] });
        let (mut g, mut sum) = (g.clone(), 0.0);
        for (k, seen) in seen.iter().enumerate() {
            g = self.step(&g, &odds);
            for h in hits.iter().filter(|h| h.tick as usize == k) {
                for x in (0..self.w).filter(|x| h.waits >> x & 1 != 0) {
                    sum += std::mem::take(&mut g.0[h.tile as usize * self.w + x]);
                }
            }
            for (t, tile) in self.m.tiles.iter().enumerate().filter(|t| seen[*t.1 as usize >> 6] >> (t.1 & 63) & 1 != 0) {
                let _ = tile;
                g.0[t * self.w..][..self.w].fill(0.0);
            }
        }
        sum
    }

    /// Where someone is after each of the next `FLIGHT` ticks. `from`: the tile of the one it hides from.
    fn ahead(&self, g: &Guess, from: usize, known: &Known) -> Vec<Guess> {
        let odds = self.odds(from, known);
        let mut out = vec![self.step(g, &odds)];
        while out.len() < PLAN {
            out.push(self.step(out.last().unwrap(), &odds));
        }
        out
    }

    /// The guesses of some ticks one after the other as `Aims` asks for them.
    fn sums(&self, there: &[Guess]) -> Sums {
        let (n, w, sets) = (self.n, self.w, &self.aims.sets);
        let mut out = vec![0.0f32; there.len() * sets.len() * n];
        let on: Vec<[f32; 32]> = sets.iter().map(|s| std::array::from_fn(|x| (s >> x & 1) as f32)).collect();
        for (g, out) in there.iter().zip(out.chunks_mut(sets.len() * n)) {
            for (tile, row) in g.0.chunks(w).enumerate() {
                if row.iter().sum::<f32>() < 1e-6 {
                    continue;
                }
                let mut wide = [0.0f32; 24];
                wide[..w].copy_from_slice(row);
                for (k, on) in on.iter().enumerate() {
                    let mut sum = [0.0f32; 8];
                    for i in 0..3 {
                        (0..8).for_each(|j| sum[j] += wide[i * 8 + j] * on[i * 8 + j]);
                    }
                    out[k * n + tile] = sum.iter().sum();
                }
            }
        }
        out
    }

    fn both(&self, next: &Next) -> Both {
        [self.sums(&next[1]), self.sums(&next[2])]
    }

    /// How likely each aim from this tile is the one of a shot they fire from there out of sight, by where they think we are from then on and where we are.
    fn aimed(&self, from: usize, sums: [&[f32]; 2], share: &mut Vec<f32>) {
        let meets = sums.map(|sums| self.aims.of(from).map(|a| self.aims.meets(a, sums)).collect::<Vec<f32>>());
        aims_taken([&meets[0], &meets[1]], share);
    }

    /// How likely a shot meets someone who is on these places after each tick of its flight.
    pub fn meets(&self, a: &Aim, there: &[Guess]) -> f32 {
        let of = |h: &Late| {
            let Some(g) = there.get(h.tick as usize) else { return 0.0 };
            let row = &g.0[h.tile as usize * self.w..][..self.w];
            row.iter().enumerate().filter(|x| h.waits >> x.0 & 1 != 0).map(|x| x.1).sum::<f32>()
        };
        a.hits.iter().map(of).sum()
    }

    /// Every aim from this tile (its place), with how likely it meets someone who is on these places.
    pub fn all_aims(&self, tile: usize, there: &[Guess]) -> Vec<(P, f32)> {
        let sums = self.sums(&there[..FLIGHT.min(there.len())]);
        self.aims.of(tile).map(|a| (self.aims.dir[a], self.aims.meets(a, &sums))).collect()
    }

    /// How likely each move is for a fighter on each tile: by what it may do and move, then tile. `from`: the tile of the
    /// one it hides from.
    pub(crate) fn odds(&self, from: usize, b: &Known) -> Vec<f32> {
        let (m, n, e) = (self.m, self.n, self.e);
        let (home, x) = m.home_of(m.tiles[from]);
        let rows = &self.plain[m.homes.binary_search(&home).unwrap() * 4 * GOS * n..][..4 * GOS * n];
        let image: Vec<usize> = m.tiles.iter().map(|t| m.place(m.image(*t, x))).collect();
        let flips: [usize; GOS] = std::array::from_fn(|g| m.flip_go(g, x));
        let far = |tick: i32| -> Vec<f32> {
            let r = zone_radius_at(&e.rules, &e.map, tick);
            m.tiles.iter().map(|t| (chebyshev(m.tile(*t), e.map.center) - r).max(0) as f32).collect()
        };
        let zone = [far(b.tick + 1), far(b.tick + 16)];
        let pads = [(PadKind::Power, 1.0), (PadKind::Health, b.missing)].map(|(k, by)| {
            let due: Vec<usize> = (0..e.map.pads.len()).filter(|p| e.map.pads[*p].kind == k && b.pads[*p] < 20).collect();
            let on: Vec<usize> = e.map.pads.iter().filter(|p| p.kind == k).map(|p| m.place(m.tile_at(p.pos))).collect();
            (due, on, by)
        });
        let feet = |can: usize| m.waits.iter().position(|w| w.held == 0 && w.step == (can & 1 == 0) as i32 && w.dash == 5 * (can & 2 == 0) as i32).unwrap_or(0);
        let [near, sight, dash]: [f32; 3] = std::array::from_fn(|k| {
            let by = &self.comes[k * (1 + STAND)..][..1 + STAND];
            by[0] + by[1..].iter().zip(&b.stand).map(|x| x.0 * x.1).sum::<f32>()
        });
        let away: Vec<f32> = m.tiles.iter().map(|t| chebyshev(m.tile(*t), m.tile(m.tiles[from])) as f32).collect();
        let mut out = vec![0.0f32; 4 * GOS * n];
        out[..n].fill(1.0);
        for can in 1..4 {
            let wait = feet(can);
            for t in 0..n {
                let mut x = [f32::MIN; GOS];
                let mut most = f32::MIN;
                for (go, x) in x.iter_mut().enumerate() {
                    let plain = rows[(can * GOS + flips[go]) * n + image[t]];
                    if plain == f32::MIN {
                        continue;
                    }
                    let (to, then) = (self.to[go][t] as usize, self.next[wait][kind(go)]);
                    *x = plain;
                    for (k, z) in zone.iter().enumerate() {
                        *x += self.weights[ZONE.start + k] * z[to];
                    }
                    for (k, (due, on, by)) in pads.iter().enumerate().filter(|p| !p.1 .0.is_empty()) {
                        let near = |t: usize, w: usize| due.iter().map(|p| self.turns[*p][t * self.w + w]).min().unwrap() as f32;
                        *x += self.weights[FEET + k] * by * (near(t, wait) - 1.0 - near(to, then)).clamp(-4.0, 4.0);
                        *x += self.weights[FEET + 2 + k] * by * on.contains(&to) as u8 as f32;
                    }
                    *x = *x * self.habit + near * (away[t] - away[to]) + sight * self.sees[from][to] as u8 as f32 + dash * (go > 8) as u8 as f32;
                    most = most.max(*x);
                }
                let mut all = 0.0;
                for x in x.iter_mut().filter(|x| **x > f32::MIN) {
                    *x = (*x - most).exp();
                    all += *x;
                }
                (0..GOS).filter(|g| x[*g] > f32::MIN).for_each(|g| out[(can * GOS + g) * n + t] = x[g] / all);
            }
        }
        out
    }

    /// Where a fighter is a tick later.
    pub(crate) fn step(&self, g: &Guess, odds: &[f32]) -> Guess {
        let mut out = vec![0.0; g.0.len()];
        for (t, row) in g.0.chunks(self.w).enumerate() {
            for (x, p) in row.iter().enumerate().filter(|x| *x.1 > 1e-7) {
                let can = self.can[x];
                for go in 0..GOS {
                    let then = self.next[x][kind(go)];
                    if then != usize::MAX {
                        out[self.to[go][t] as usize * self.w + then] += p * odds[(can * GOS + go) * self.n + t];
                    }
                }
            }
        }
        Guess(out)
    }

    fn at(&self, p: P, wait: usize) -> Guess {
        let mut g = vec![0.0; self.n * self.w];
        g[self.m.place(self.m.tile_at(p)) * self.w + wait] = 1.0;
        Guess(g)
    }

    /// Anywhere it can't be seen from `from`, all alike.
    fn anywhere(&self, from: usize) -> Guess {
        let mut g = Guess((0..self.n * self.w).map(|k| (!self.sees[from][k / self.w] && k / self.w != from) as u8 as f32).collect());
        g.whole();
        g
    }

    /// The wait of the map nearest to this one (the map knows none that is stunned or slowed).
    pub fn near(&self, step: i32, dash: i32, held: bool) -> usize {
        let far = |w: &Wait| 100 * (w.held != held as i32) as i32 + 10 * (w.step - step).abs() + (w.dash - dash).abs();
        (0..self.w).min_by_key(|x| far(&self.m.waits[*x])).unwrap()
    }
}

impl Aims {
    fn new(n: usize, aims: &[Vec<Aim>]) -> Aims {
        let mut sets: Vec<u32> = aims.iter().flatten().flat_map(|a| a.hits.iter().map(|h| h.waits)).collect();
        sets.sort_unstable();
        sets.dedup();
        let mut out = Aims { sets, first: vec![0], dir: Vec::new(), from: vec![0], hits: Vec::new(), flights: Vec::new() };
        for a in aims {
            for a in a {
                out.dir.push(a.dir);
                for h in &a.hits {
                    let set = out.sets.binary_search(&h.waits).unwrap();
                    out.hits.push(((h.tick as usize * out.sets.len() + set) * n + h.tile as usize) as u32);
                }
                out.from.push(out.hits.len() as u32);
            }
            out.first.push(out.dir.len() as u32);
        }
        out
    }

    fn of(&self, tile: usize) -> std::ops::Range<usize> {
        self.first[tile] as usize..self.first[tile + 1] as usize
    }

    fn hits(&self, aim: usize) -> &[u32] {
        &self.hits[self.from[aim] as usize..self.from[aim + 1] as usize]
    }

    /// How likely this aim meets someone who is there, by its places in `sums` (from the tick on in which it is fired).
    fn meets(&self, aim: usize, sums: &[f32]) -> f32 {
        self.hits(aim).iter().filter_map(|h| sums.get(*h as usize)).sum()
    }
}

/// What a tile is like to wait on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outlook {
    /// tiles in sight
    pub sees: u16,
    /// tiles out of sight from which it can be shot at within a step
    pub shot: u16,
    /// tiles out of sight from which a dash and a push throw it into a wall
    pub slam: u16,
}

impl Outlook {
    fn new(e: &Engine, facts: &Facts, a: usize) -> Outlook {
        let m = facts.m;
        let at = m.tiles[a];
        let p = m.tile(at);
        let hidden: Vec<u16> = m.tiles.iter().copied().filter(|b| *b != at && !can_see(&e.rules, &e.map, p, m.tile(*b))).collect();
        let bit = |b: &Board, t: u16| b[t as usize >> 6] >> (t & 63) & 1 != 0;
        let blind = facts.hit_from((at, 0));
        let push = e.rules.attacks.iter().find_map(|a| match a.kind { AttackKind::Burst { push, .. } => Some(push), _ => None }).unwrap_or(0);
        // from beside it, on the side away from a wall that is near enough
        let slams = |b: u16| {
            let q = m.tile(b);
            let d = [p[0] - q[0], p[1] - q[1]];
            chebyshev(p, q) == 1 && (1..=push).any(|k| !m.is_floor([p[0] + d[0] * k, p[1] + d[1] * k]))
        };
        Outlook {
            sees: (m.tiles.len() - 1 - hidden.len()) as u16,
            shot: hidden.iter().filter(|b| (0..9).any(|g| bit(blind, m.alone(**b, g)))).count() as u16,
            slam: hidden.iter().filter(|b| (9..GOS).any(|g| slams(m.alone(**b, g)))).count() as u16,
        }
    }

    /// The better the higher: the share of the map it sees less that from which it can be surprised.
    pub fn worth(&self, tiles: usize) -> f32 {
        (self.sees as f32 - self.shot as f32 - self.slam as f32) / tiles as f32
    }
}

impl Guess {
    /// Made to add up to 1. False: nothing was left.
    fn whole(&mut self) -> bool {
        let all: f32 = self.0.iter().sum();
        if all < 1e-9 {
            return false;
        }
        self.0.iter_mut().for_each(|p| *p /= all);
        true
    }

    /// Weighed by what is known of each tile. False (and as it was): that leaves nothing.
    fn narrowed(&mut self, w: usize, by: impl Fn(usize, usize) -> f32) -> bool {
        let was = self.0.clone();
        self.0.iter_mut().enumerate().for_each(|(k, p)| *p *= by(k / w, k % w));
        if self.whole() {
            return true;
        }
        self.0 = was;
        false
    }

    /// By tile alone.
    pub fn tiles(&self, w: usize) -> Vec<f32> {
        self.0.chunks(w).map(|r| r.iter().sum()).collect()
    }
}

fn mirrored(m: &MoveMap, a: &Aim, x: Mirror) -> Aim {
    let dir = [if x.x { -a.dir[0] } else { a.dir[0] }, if x.y { -a.dir[1] } else { a.dir[1] }];
    Aim { dir, hits: a.hits.iter().map(|h| Late { tile: m.place(m.image(m.tiles[h.tile as usize], x)) as u16, ..*h }).collect() }
}

/// Every way to shoot from `from` that is not worse than another one whatever the one shot at does.
fn aims(d: &Dodge, from: P, sees: &[Board]) -> Vec<Aim> {
    let mut all: Vec<Aim> = d.aims_from(from).iter().map(|(dir, t)| Aim { dir: *dir, hits: d.late_by_tick(from, *dir, t, sees, FLIGHT).0 }).filter(|a| !a.hits.is_empty()).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.hits.iter().map(|h| h.waits.count_ones()).sum::<u32>()));
    let mut kept: Vec<Aim> = Vec::new();
    for a in all {
        let within = |b: &Aim| a.hits.iter().all(|h| b.hits.iter().any(|g| g.tick == h.tick && g.tile == h.tile && h.waits & !g.waits == 0));
        if !kept.iter().any(within) {
            kept.push(a);
        }
    }
    kept
}

/// What of the way two fighters stand to each other makes the one out of sight come or stay away: its lead in hp (by 50, at most 75), whether it has
/// the power-up, whether the other has it, whether the other's dash is spent, and whether it is out of sight for no more than 3 turns.
const STAND: usize = 5;
/// By what a move does, a step nearer (or away), one into the other's sight and a dash: how much it counts always, and by each of `STAND`.
const COMES: usize = 3 * (1 + STAND);

/// What a guess hangs on beside the tiles.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    tick: i32,
    /// by pad, the ticks until something is on it
    pads: Vec<i32>,
    /// the share of its hp the fighter lacks
    missing: f32,
    /// how the two stand to each other
    stand: [f32; STAND],
}

#[derive(Clone)]
pub(crate) struct Tick {
    /// our tile, by place
    pub(crate) at: usize,
    pub(crate) known: Known,
    them: Guess,
}

/// Both pictures through a game, from what one fighter is told.
#[derive(Clone)]
pub struct Unseen<'a> {
    pub t: &'a Tables<'a>,
    /// where they are
    pub them: Guess,
    /// where they think we are
    pub us: Guess,
    /// the tick they were last in sight, if ever
    pub seen: Option<i32>,
    /// ticks until their gun may be ready again, as far as we know
    pub gun: i32,
    /// how likely it is ready now, in one tick, in two ...: what they fire out of our sight we are not told
    loads: Vec<f32>,
    /// the shots they may have fired in the turns before
    flying: Vec<Shot>,
    /// the share of the turns with the gun ready in which they fire out of sight, as far as this game tells: the shots of these
    /// that came into our sight, and how many would have if they fired in every one
    pub fires: f32,
    came: f32,
    could: f32,
    /// both over the next ticks, worked out when it is asked for
    then: OnceLock<(Next, Both)>,
    pub(crate) tick: i32,
    pub(crate) past: VecDeque<Tick>,
    shots: Vec<u32>,
    /// their hp and the ticks to which their power-up and the wait of their dash last, as far as we know
    pub(crate) hp: i32,
    power: i32,
    pub(crate) dash: i32,
    /// where we last know them to have been (by place), and when
    pub(crate) last: Option<(usize, i32)>,
    /// by pad, the ticks until something is on it
    pub pads: Vec<i32>,
    /// where we are with which wait; our hp and the tick to which our power-up lasts
    pub(crate) me: Option<(P, usize)>,
    /// the same whatever we wait for: slowed or stunned too
    feet: Option<(P, Wait)>,
    pub(crate) mine: (i32, i32),
}

impl<'a> Unseen<'a> {
    pub fn new(t: &'a Tables<'a>) -> Unseen<'a> {
        let nowhere = Guess(vec![0.0; t.n * t.w]);
        let mut loads = vec![0.0; gun_of(t.e).0 as usize];
        loads[0] = 1.0;
        Unseen { t, loads, flying: Vec::new(), fires: FIRES_FIRST, came: 0.0, could: 0.0, then: OnceLock::new(), them: nowhere.clone(), us: nowhere, seen: None, gun: 0, tick: i32::MIN, past: VecDeque::new(), shots: Vec::new(), hp: t.e.rules.max_hp, power: 0, dash: 0, last: None, pads: vec![i32::MAX; t.e.map.pads.len()], me: None, feet: None, mine: (0, 0) }
    }

    /// What we are told before each turn, in sight or not.
    pub fn told(&mut self, v: &View) {
        let t = self.t;
        let at = t.m.place(t.m.tile_at(v.me.pos));
        // (what a pad is doing is told when it is in sight and runs on from there)
        let gone = (v.tick - self.tick).max(1);
        if self.tick == i32::MIN {
            let first = t.e.new_match(0);
            self.pads = (0..t.e.map.pads.len()).map(|p| Facts::pad_clock(&first, p) as i32).collect();
            let start = t.e.map.spawns.iter().find(|p| v.tick == 0 && **p != v.me.pos);
            self.them = start.map_or(t.anywhere(at), |p| t.at(*p, 0));
            self.us = t.at(v.me.pos, 0);
        } else {
            self.pads.iter_mut().for_each(|c| *c = (*c - gone).max(0));
            self.gun = (self.gun - gone).max(0);
            // (one they fired as they went out of sight too: in sight we would have been told)
            if v.enemy.is_none() && gone == 1 {
                self.fire_unseen();
            } else {
                self.flying.clear();
                (0..gone.min(20)).for_each(|_| self.loads = loaded(&self.loads, 0.0));
            }
        }
        let mut taken = Vec::new();
        for p in &v.pickups {
            let k = p.id as usize - 1;
            if p.ready_in > 0 && self.pads[k] == 0 && at != t.m.place(t.m.tile_at(p.pos)) {
                taken.push((k, v.tick + p.ready_in - self.respawn(p.kind)));
            }
            self.pads[k] = p.ready_in;
        }
        // (whoever took it has it)
        for (k, turn) in &taken {
            let r = t.e.rules.pickups.as_ref();
            match t.e.map.pads[*k].kind {
                PadKind::Health => self.hp = (self.hp + r.and_then(|p| p.health).map_or(0, |h| h.amount)).min(t.e.rules.max_hp),
                PadKind::Power => self.power = turn + 1 + r.and_then(|p| p.power).map_or(0, |p| p.duration),
            }
            if self.last.map_or(true, |l| l.1 < *turn) {
                self.last = Some((t.m.place(t.m.tile_at(t.e.map.pads[*k].pos)), *turn));
            }
        }
        self.mine = (v.me.hp, v.tick + v.me.power_ticks_left.unwrap_or(0));
        let lead = (self.hp - v.me.hp) as f32 / 50.0;
        let has = |until: i32| (until > v.tick) as u8 as f32;
        let early = self.seen.map_or(0.0, |s| (v.tick - s <= 3) as u8 as f32);
        let stand = [lead.clamp(-1.5, 1.5), has(self.power), has(self.mine.1), (v.me.cd_dash > 0) as u8 as f32, early];
        let known = Known { tick: v.tick, pads: self.pads.clone(), missing: (t.e.rules.max_hp - self.hp) as f32 / t.e.rules.max_hp as f32, stand };
        let ours = Known { missing: (v.me.max_hp - v.me.hp) as f32 / v.me.max_hp as f32, stand: [-stand[0], stand[2], stand[1], has(self.dash), early], ..known.clone() };
        // both a tick on
        self.then = OnceLock::new();
        if self.tick != i32::MIN {
            let likeliest = self.likeliest();
            // (they went by where we were before our move)
            let before = self.past.back().filter(|_| gone == 1);
            let theirs = before.map_or_else(|| t.odds(at, &known), |p| t.odds(p.at, &p.known));
            let odds = t.odds(likeliest, &ours);
            for _ in 0..gone.min(20) {
                self.them = t.step(&self.them, &theirs);
                self.us = t.step(&self.us, &odds);
            }
        }
        self.tick = v.tick;
        let slow = Wait { step: v.me.cd_move, dash: v.me.cd_dash, held: if v.me.state == FState::Idle { 0 } else { v.me.state_ticks_left } };
        self.me = t.m.waits.iter().position(|w| *w == slow).map(|w| (v.me.pos, w));
        self.feet = Some((v.me.pos, slow));
        if let Some(o) = &v.enemy {
            // what its step waits for is not told: as far as that follows from where we took it to be
            let (tile, dash) = (t.m.place(t.m.tile_at(o.pos)), o.dash_cooldown);
            let held = o.state == FState::Recovering;
            let fits = |x: usize| t.m.waits[x].dash == dash && (t.m.waits[x].held > 0) == held;
            if !self.them.narrowed(t.w, |b, x| (b == tile && fits(x)) as u8 as f32) {
                let mut g = t.at(o.pos, t.near(0, dash, held));
                g.0.iter_mut().zip(t.at(o.pos, t.near(1, dash, held)).0).for_each(|(a, b)| *a = (*a + b) / 2.0);
                self.them = g;
            }
            self.us = t.at(v.me.pos, t.near(v.me.cd_move, v.me.cd_dash, v.me.state == FState::Recovering));
            self.hp = o.hp;
            self.power = v.tick + o.power_ticks_left.unwrap_or(0);
            self.dash = v.tick + dash;
            self.last = Some((tile, v.tick));
            self.seen = Some(v.tick);
        } else {
            self.narrow(at);
            self.not_fired(at);
        }
        let shots = self.fired(v);
        self.fires = ((FIRST_COUNTS + self.came) / (FIRST_COUNTS / FIRES_FIRST + self.could)).clamp(0.02, 0.9);
        self.past.push_back(Tick { at, known, them: self.them.clone() });
        if self.past.len() > PAST {
            self.past.pop_front();
        }
        if v.enemy.is_none() {
            // where a shot or a pad says they were: from there on again
            for (tile, fired) in shots {
                if self.last.map_or(true, |l| l.1 < fired) {
                    self.last = Some((tile, fired));
                }
                self.again(fired + 1, |b, _| (b == tile) as u8 as f32);
            }
            for (pad, turn) in taken {
                let p = t.e.map.pads[pad].pos;
                self.again(turn + 1, |b, x| {
                    let d = chebyshev(t.m.tile(t.m.tiles[b]), p);
                    if d == 0 { 1.0 } else if d <= 2 && t.m.waits[x].held > 0 { 0.2 } else { 0.0 }
                });
            }
        }
    }

    fn respawn(&self, k: PadKind) -> i32 {
        let p = self.t.e.rules.pickups.as_ref();
        match k {
            PadKind::Health => p.and_then(|p| p.health).map_or(0, |h| h.respawn),
            PadKind::Power => p.and_then(|p| p.power).map_or(0, |h| h.respawn),
        }
    }

    /// `next` and what of us it puts where a shot hits.
    fn then(&self) -> &(Next, Both) {
        self.then.get_or_init(|| {
            let next = self.next();
            let sums = self.t.both(&next);
            (next, sums)
        })
    }

    /// Where they are after each of the next ticks, as far as we know, and where they think we are.
    pub fn next(&self) -> Next {
        let now = self.past.back().unwrap();
        let us = |g: &Guess| self.t.ahead(g, self.likeliest(), &now.known);
        let known = self.nearly().map(|(pos, wait)| us(&self.t.at(pos, wait)));
        let thought = us(&self.us);
        [self.t.ahead(&self.them, now.at, &now.known), thought.clone(), known.unwrap_or(thought)]
    }

    /// How likely they are on each tile with each wait after turn `k` from now (0: the one to come).
    pub(crate) fn after(&self, k: usize) -> &[f32] {
        &self.then().0[0][k].0
    }

    /// How likely their gun is ready after turn `k` from now, in one tick more, in two ...
    pub fn their_gun(&self, k: usize) -> Vec<f32> {
        (0..=k).fold(self.loads.clone(), |l, _| loaded(&l, self.fires))
    }

    /// By turn from the one to come on, place and wait: the hp their shots from out of sight take there on average.
    pub(crate) fn blind_by_turn(&self) -> Option<Vec<Vec<f32>>> {
        let hp = self.blind_hp()?;
        let (next, sums) = self.then();
        let mut danger = self.danger(next, sums);
        danger.iter_mut().flatten().for_each(|h| *h *= hp);
        Some(danger)
    }

    /// The same where our feet really stood, turn by turn from the one to come: the place, and what step and dash wait for and how long we are held (`setupbook::Waits`).
    pub fn blind_on(&self, stood: &[(P, [u8; 3])]) -> Option<Vec<f32>> {
        let (t, by) = (self.t, self.blind_by_turn()?);
        let at = |p: P, w: [u8; 3]| t.m.place(t.m.tile_at(p)) * t.w + t.like(w);
        Some(stood.iter().zip(&by).map(|((p, w), hp)| hp[at(*p, *w)]).collect())
    }

    /// Every aim they have for a shot they fire in this turn from here: how much it meets where they think we are and where they would if they knew, how likely
    /// `aimed` has it, and whether it hits us where we really stood, turn by turn as in `blind_on`; and the place of the one in this direction, or of one that hits
    /// all it does. None: it hits nobody.
    pub fn their_aims(&self, from: P, dir: P, stood: &[(P, [u8; 3])]) -> Option<(usize, Vec<([f32; 3], bool)>)> {
        let (t, sums) = (self.t, &self.then().1);
        let one = t.aims.sets.len() * t.n;
        let b = t.m.place(t.m.tile_at(from));
        let parts = |h: u32| (h as usize / one, t.aims.sets[h as usize % one / t.n], h as usize % t.n);
        let at: Vec<(usize, usize)> = stood.iter().map(|(p, w)| (t.m.place(t.m.tile_at(*p)), t.like(*w))).collect();
        let on_us = |a: usize| t.aims.hits(a).iter().map(|h| parts(*h)).any(|(k, waits, tile)| at.get(k).is_some_and(|x| x.0 == tile && waits >> x.1 & 1 != 0));
        let real = t.aim(from, dir).hits;
        let does = |a: usize, h: &Late| t.aims.hits(a).iter().map(|g| parts(*g)).any(|(k, waits, tile)| k == h.tick as usize && tile == h.tile as usize && h.waits & !waits == 0);
        let found = t.aims.of(b).position(|a| real.iter().all(|h| does(a, h))).filter(|_| !real.is_empty())?;
        let mut share = Vec::new();
        t.aimed(b, [&sums[0], &sums[1]], &mut share);
        Some((found, t.aims.of(b).zip(share).map(|(a, s)| ([t.aims.meets(a, &sums[0]), t.aims.meets(a, &sums[1]), s], on_us(a))).collect()))
    }

    /// The hp one of their shots takes, times how much oftener they hit than said (`REAL`).
    fn blind_hp(&self) -> Option<f32> {
        let gun = self.t.e.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Projectile { .. }))?;
        let more = self.t.e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| self.power > self.tick).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32);
        Some(REAL * gun.damage as f32 * more)
    }

    /// Where we are, with the wait on the list that is most like ours: slowed or stunned there is none.
    pub(crate) fn nearly(&self) -> Option<(P, usize)> {
        self.me.or_else(|| self.feet.map(|(pos, w)| (pos, self.t.near(w.step.min(1), w.dash, w.held > 0))))
    }

    /// The tick to which their power-up lasts, as far as we know.
    pub fn their_power(&self) -> i32 {
        self.power
    }

    /// How likely each of their moves is by habit from this place with this wait, and where it ends with which wait. None: a move there isn't.
    pub fn their_moves(&self, odds: &[f32], at: usize, wait: usize) -> [Option<(f32, usize, usize)>; GOS] {
        let t = self.t;
        std::array::from_fn(|g| {
            let p = odds[(t.can[wait] * GOS + g) * t.n + at];
            (p > 0.0).then(|| (p, t.to[g][at] as usize, t.next[wait][kind(g)]))
        })
    }

    /// How the two of us stand to each other, for what is out of sight of us (`STAND`).
    pub fn stand(&self) -> [f32; STAND] {
        self.past.back().map_or([0.0; STAND], |p| p.known.stand)
    }

    /// Their odds as the next step of the picture has them, for `their_moves`.
    pub fn their_odds(&self) -> Vec<f32> {
        let now = self.past.back().unwrap();
        self.t.odds(now.at, &now.known)
    }

    /// A turn on: what they may have fired in the one just over is in the air now.
    fn fire_unseen(&mut self) {
        self.then();
        let (next, sums) = std::mem::take(&mut self.then).into_inner().unwrap();
        let mut flying = std::mem::take(&mut self.flying);
        let on = self.fire(&next, &sums, 0, self.loads[0], |aim, chance| flying.push(Shot { aim: aim as u32, flown: 0, chance }));
        flying.iter_mut().for_each(|s| s.flown += 1);
        flying.retain(|s| (s.flown as usize) < FLIGHT);
        self.flying = flying;
        self.loads = loaded(&self.loads, on);
    }

    /// What would be in our sight by now, or would have hit us, was not fired. `at`: where we are.
    fn not_fired(&mut self, at: usize) {
        let (t, reload) = (self.t, self.loads.len());
        let one = t.aims.sets.len() * t.n;
        let us = self.me.map(|m| m.1);
        let mut none = vec![0.0f32; reload];
        self.flying.retain(|s| {
            let (aim, k) = (s.aim as usize, s.flown as usize - 1);
            let on = t.aims.flights[aim][k];
            let hit = |h: &u32| *h as usize / one == k && *h as usize % t.n == at && us.is_some_and(|x| t.aims.sets[*h as usize % one / t.n] >> x & 1 != 0);
            let gone = on != NOWHERE && t.sees[at][on as usize] || t.aims.hits(aim).iter().any(hit);
            if gone {
                none[reload - s.flown as usize] += s.chance;
            }
            !gone
        });
        self.could += none.iter().sum::<f32>() / self.fires;
        self.loads.iter_mut().zip(none).for_each(|(l, x)| *l = (*l - x).max(0.0));
        let all: f32 = self.loads.iter().sum();
        if all > 1e-3 {
            self.loads.iter_mut().for_each(|l| *l /= all);
            self.flying.iter_mut().for_each(|s| s.chance /= all);
        }
    }

    /// The shots they fire in this turn from now and how likely each is, if their gun is ready with the chance `ready`; how often they fire in all with it ready.
    fn fire(&self, next: &Next, sums: &Both, turn: usize, ready: f32, mut shot: impl FnMut(usize, f32)) -> f32 {
        let one = self.t.aims.sets.len() * self.t.n;
        let sums = [&sums[0][turn * one..], &sums[1][turn * one..]];
        let mut share = Vec::new();
        let from = self.from(&next[0][turn].0);
        for (b, p) in from.iter().enumerate().filter(|x| *x.1 > LEAST) {
            self.t.aimed(b, sums, &mut share);
            self.t.aims.of(b).zip(&share).for_each(|(a, x)| shot(a, p * ready * x));
        }
        from.iter().sum()
    }

    /// By tile, how likely they fire from there with a loaded gun, where `then` says where they are after their move.
    fn from(&self, then: &[f32]) -> Vec<f32> {
        let shares: Vec<f32> = self.t.m.waits.iter().map(|x| share(self.fires, x, self.t.e.rules.dash_cooldown)).collect();
        then.chunks(self.t.w).map(|r| r.iter().zip(&shares).map(|x| x.0 * x.1).sum()).collect()
    }

    /// By our place and wait after each of the next ticks: how many of their shots from out of sight hit there on average, those
    /// that may be in the air already with them.
    fn danger(&self, next: &Next, sums: &Both) -> Vec<Vec<f32>> {
        let t = self.t;
        let one = t.aims.sets.len() * t.n;
        let mut hits = vec![0.0f32; PLAN * one];
        for s in &self.flying {
            let before = s.flown as usize * one;
            t.aims.hits(s.aim as usize).iter().filter(|h| **h as usize >= before).for_each(|h| hits[*h as usize - before] += s.chance);
        }
        let mut loads = self.loads.clone();
        for turn in 0..TURNS {
            let on = self.fire(next, sums, turn, loads[0], |aim, p| {
                t.aims.hits(aim).iter().for_each(|h| if let Some(x) = hits.get_mut(turn * one + *h as usize) { *x += p });
            });
            // (a second shot comes too late to matter here)
            loads = loaded(&loads, on);
        }
        hits.chunks(one).map(|hits| {
            let mut out = vec![0.0f32; t.n * t.w];
            for (set, hits) in t.aims.sets.iter().zip(hits.chunks(t.n)) {
                for (tile, p) in hits.iter().enumerate().filter(|x| *x.1 > 0.0) {
                    (0..t.w).filter(|x| set >> x & 1 != 0).for_each(|x| out[tile * t.w + x] += p);
                }
            }
            out
        }).collect()
    }

    /// By our move: how many of their shots from out of sight hit us on average, in this turn's tick and in all of the next
    /// ones if we then go where the fewest do. None: we can't make it now.
    pub fn risk(&self, next: &Next, me: (P, usize)) -> [Option<(f32, f32)>; GOS] {
        let (danger, least) = self.safest(next, &self.t.both(next));
        let (t, a) = (self.t, self.t.m.place(self.t.m.tile_at(me.0)));
        std::array::from_fn(|g| {
            let to = t.to[g][a] as usize * t.w + t.m.may(t.m.tiles[a], me.1, g)?;
            Some((danger[0][to], danger[0][to] + least[1][to]))
        })
    }

    /// `risk` in hp for the board as it is, over all the ticks planned for, slowed or stunned too.
    pub fn risk_hp(&self) -> Option<[Option<f32>; GOS]> {
        let hp = self.blind_hp()?;
        let (pos, wait) = self.feet?;
        let (next, sums) = self.then();
        let (danger, least) = self.safest(next, sums);
        let at = self.t.m.place(self.t.m.tile_at(pos));
        Some(std::array::from_fn(|g| self.hits_after(&danger, &least, 0, at, wait, g).map(|h| h * hp)))
    }

    /// What the position after each of our moves is worth from there on, in hp, over where they can be then, without the shots from out of sight that
    /// are in the tables on average for the turns `risk_hp` looks at.
    pub fn settled(&self, worth: &Worth) -> Option<[Option<f32>; GOS]> {
        let (t, m) = (self.t, self.t.m);
        let (pos, wait) = self.feet?;
        let at = m.place(m.tile_at(pos));
        let them = &self.then().0[0][0].0;
        let left = [self.mine.1, self.power].map(|p| p - self.tick - 1);
        Some(std::array::from_fn(|g| {
            let (step, dash, held) = t.dodge.waited((wait.step, wait.dash, wait.held), kind(g), false)?;
            m.may(m.tiles[at], 0, g)?;
            let to = t.to[g][at] as usize;
            Some(worth.over(to, t.near(step.min(1), dash, held > 0), them, left) + self.blind_on_average(to))
        }))
    }

    /// What the settled tables take for shots without an aim in the next turns, with us on tile `to`.
    fn blind_on_average(&self, to: usize) -> f32 {
        let (t, m) = (self.t, self.t.m);
        let at = m.tile(m.tiles[to]);
        self.then().0[0].iter().take(TURNS).map(|next| {
            next.tiles(t.w).iter().enumerate().filter(|x| *x.1 > 1e-4 && !t.sees[to][x.0]).map(|(b, p)| {
                let far = chebyshev(at, m.tile(m.tiles[b]));
                p * BLIND.iter().find(|x| far <= x.0).map_or(0.0, |x| x.1)
            }).sum::<f32>()
        }).sum()
    }

    /// How many of their shots hit us on average from tick `k` on if we make this move then and go the safest way after it.
    fn hits_after(&self, danger: &[Vec<f32>], least: &[Vec<f32>], k: usize, at: usize, wait: Wait, go: usize) -> Option<f32> {
        let (t, m) = (self.t, self.t.m);
        let (step, dash, held) = t.dodge.waited((wait.step, wait.dash, wait.held), kind(go), false)?;
        let (to, then) = (t.to[go][at] as usize, Wait { step, dash, held });
        m.may(m.tiles[at], 0, go)?;
        let on = m.waits.iter().position(|w| *w == then);
        let near = on.unwrap_or_else(|| t.near(step.min(1), dash, held > 0));
        let later = match on {
            _ if k + 1 == PLAN => 0.0,
            Some(x) => least[k + 1][to * t.w + x],
            None => (0..GOS).filter_map(|g| self.hits_after(danger, least, k + 1, to, then, g)).fold(f32::MAX, f32::min),
        };
        Some(danger[k][to * t.w + near] + later)
    }

    /// `shots` for the board as it is.
    pub fn best_shots(&self) -> Option<[Option<(P, f32)>; GOS]> {
        Some(self.shots(&self.then().0, self.me?))
    }

    /// The danger by tick and place, and by tick the least of it that is still to come from there.
    fn safest(&self, next: &Next, sums: &Both) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
        let t = self.t;
        let danger = self.danger(next, sums);
        let mut least = vec![vec![0.0f32; t.n * t.w]; PLAN + 1];
        for k in (1..PLAN).rev() {
            least[k] = (0..t.n * t.w).map(|at| self.goes(at).map(|(_, to)| danger[k][to] + least[k + 1][to]).fold(f32::MAX, f32::min)).collect();
        }
        (danger, least)
    }

    fn goes(&self, at: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (t, a, x) = (self.t, at / self.t.w, at % self.t.w);
        (0..GOS).filter(move |g| t.next[x][kind(*g)] != usize::MAX).map(move |g| (g, t.to[g][a] as usize * t.w + t.next[x][kind(g)]))
    }

    /// The way of least danger, tick by tick: places and waits.
    pub fn way(&self, next: &Next, me: (P, usize)) -> Vec<(usize, usize)> {
        let (danger, least) = self.safest(next, &self.t.both(next));
        let mut at = self.t.m.place(self.t.m.tile_at(me.0)) * self.t.w + me.1;
        (0..PLAN).map(|k| {
            at = self.goes(at).map(|x| x.1).min_by(|a, b| (danger[k][*a] + least[k + 1][*a]).total_cmp(&(danger[k][*b] + least[k + 1][*b]))).unwrap();
            (at / self.t.w, at % self.t.w)
        }).collect()
    }

    /// Our best shot at where they can be, fired after each of our moves (not after a dash): the aim and how likely it is a
    /// sure hit.
    pub fn shots(&self, next: &Next, me: (P, usize)) -> [Option<(P, f32)>; GOS] {
        let t = self.t;
        let a = t.m.place(t.m.tile_at(me.0));
        let sums = t.sums(&next[0][..FLIGHT]);
        std::array::from_fn(|g| {
            if g > 8 {
                return None;
            }
            t.m.may(t.m.tiles[a], me.1, g)?;
            t.aims.of(t.to[g][a] as usize).map(|x| (t.aims.dir[x], t.aims.meets(x, &sums))).max_by(|x, y| x.1.total_cmp(&y.1))
        })
    }

    /// By tile (its place), how likely it is the one they fire from if they do in this turn, and how likely their best shot from there
    /// meets us.
    pub fn best_from(&self) -> Vec<(f32, f32)> {
        let (t, next) = (self.t, self.next());
        let sums = t.sums(&next[1][..FLIGHT]);
        let from = self.from(&next[0][0].0);
        let all = from.iter().sum::<f32>().max(1e-9);
        from.iter().enumerate().map(|(b, p)| {
            let p = p / all;
            (p, if p > 1e-6 { t.aims.of(b).map(|a| t.aims.meets(a, &sums)).fold(0.0, f32::max) } else { 0.0 })
        }).collect()
    }

    /// What we made of a shot they fire in this turn: how likely they fire from that tile if they do, how likely their gun is
    /// ready, and how much the shot meets of what their best one from there would.
    pub fn made_of(&self, from: P, dir: P) -> (f32, f32, f32) {
        let (t, next) = (self.t, self.next());
        let b = t.m.place(t.m.tile_at(from));
        let all = self.from(&next[0][0].0);
        let there = all[b] / all.iter().sum::<f32>().max(1e-9);
        let best = t.all_aims(b, &next[1]).iter().map(|a| a.1).fold(1e-6, f32::max);
        (there, self.loads[0], t.meets(&t.aim(from, dir), &next[1]) / best)
    }

    /// Everywhere they can be with which wait and how likely, the likeliest first.
    pub fn places(&self) -> Vec<(P, Wait, f32)> {
        let (m, w) = (self.t.m, self.t.w);
        let mut all: Vec<_> = self.them.0.iter().enumerate().filter(|x| *x.1 > 1e-6).map(|(k, p)| (m.tile(m.tiles[k / w]), m.waits[k % w], *p)).collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        all
    }

    /// The `n` tiles they are likeliest on, each with its likeliest wait there; how likely each is among these.
    pub fn likely(&self, n: usize) -> Vec<(P, Wait, f32)> {
        let mut out: Vec<(P, Wait, f32)> = Vec::new();
        for (at, wait, p) in self.places() {
            match out.iter_mut().find(|x| x.0 == at) {
                Some(x) => x.2 += p,
                None => out.push((at, wait, p)),
            }
        }
        out.sort_by(|a, b| b.2.total_cmp(&a.2));
        out.truncate(n);
        let all: f32 = out.iter().map(|x| x.2).sum();
        out.iter_mut().for_each(|x| x.2 /= all);
        out
    }

    /// The tile they are most likely on, by place.
    pub fn likeliest(&self) -> usize {
        self.them.tiles(self.t.w).iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
    }

    /// We see them on none of the tiles in our sight, and they don't see us.
    fn narrow(&mut self, at: usize) {
        let t = self.t;
        if !self.them.narrowed(t.w, |b, _| (!t.sees[at][b] && b != at) as u8 as f32) {
            self.them = t.anywhere(at);
        }
        let there = self.them.tiles(t.w);
        let mut seen = vec![0.0f32; t.n];
        for (b, p) in there.iter().enumerate().filter(|x| *x.1 > 1e-4) {
            t.sees[b].iter().zip(&mut seen).filter(|x| *x.0).for_each(|x| *x.1 += p);
        }
        if !self.us.narrowed(t.w, |a, _| (1.0 - seen[a]).max(0.0)) {
            self.us = t.at(t.m.tile(t.m.tiles[at]), 0);
        }
    }

    /// Their shots new in sight that have not turned yet: the tile each was fired from, and in which turn.
    fn fired(&mut self, v: &View) -> Vec<(usize, i32)> {
        let e = self.t.e;
        let (reload, full) = gun_of(e);
        let mut out = Vec::new();
        for p in v.projectiles.iter().filter(|p| p.owner != v.me.id && p.speed > 0) {
            if self.shots.contains(&p.id) {
                continue;
            }
            self.shots.push(p.id);
            if p.bounces_left != full {
                // (from out of sight all the same)
                self.came += v.enemy.is_none() as u8 as f32;
                continue;
            }
            let axis = ((p.target[0] - p.origin[0]).abs() < (p.target[1] - p.origin[1]).abs()) as usize;
            let far = (p.exact_pos[axis] - p.origin[axis] * 1000).abs();
            let age = ((far + p.speed * 1000 - 1) / (p.speed * 1000)).max(1);
            self.gun = self.gun.max(reload - age);
            let from = self.t.m.place(self.t.m.tile_at(p.origin));
            if self.past.iter().rev().find(|x| x.known.tick <= v.tick - age).is_some_and(|x| !self.t.sees[x.at][from]) {
                self.came += 1.0;
            }
            // (then they had no other shot since)
            if age <= reload {
                self.flying.clear();
                self.loads.fill(0.0);
                self.loads[(reload - age) as usize] = 1.0;
            }
            out.push((self.t.m.place(self.t.m.tile_at(p.origin)), v.tick - age));
        }
        out
    }

    /// Their places from the board of tick `from` on once more, weighed there by `by`.
    fn again(&mut self, from: i32, by: impl Fn(usize, usize) -> f32) {
        let t = self.t;
        if self.seen.is_some_and(|s| from <= s) {
            return;
        }
        let Some(k) = self.past.iter().position(|p| p.known.tick == from) else { return };
        if !self.past[k].them.narrowed(t.w, &by) {
            // (not where we thought at all: with any wait there)
            let mut g = Guess((0..t.n * t.w).map(|k| by(k / t.w, k % t.w)).collect());
            if !g.whole() {
                return;
            }
            self.past[k].them = g;
        }
        for k in k + 1..self.past.len() {
            let (at, before) = (self.past[k].at, &self.past[k - 1]);
            let odds = t.odds(before.at, &before.known);
            let mut g = t.step(&self.past[k - 1].them, &odds);
            if !g.narrowed(t.w, |b, _| (!t.sees[at][b] && b != at) as u8 as f32) {
                g = t.anywhere(at);
            }
            self.past[k].them = g;
        }
        self.them = self.past.back().unwrap().them.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The odds and the dangers of a board and of its mirror image are the same, on the map's middle lines too.
    #[test]
    fn a_mirrored_board_is_the_same() {
        let e = Engine::shipped("columns-21");
        let facts = Facts::of_feet(&e);
        let odds = include_bytes!("../data/unseen-columns-21.f32").chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let t = Tables::new(&e, &facts, odds);
        let (m, n) = (t.m, t.n);
        let known = |x: Mirror| {
            let mut pads = vec![0; e.map.pads.len()];
            for (k, d) in e.map.pads.iter().enumerate() {
                let to = m.tile(m.image(m.tile_at(d.pos), x));
                pads[e.map.pads.iter().position(|p| p.pos == to).unwrap()] = 7 * k as i32;
            }
            Known { tick: 230, pads, missing: 0.4, stand: [0.5, 1.0, 0.0, 1.0, 0.0] }
        };
        let plain = Mirror { x: false, y: false };
        let middle = |a: &usize| m.mirrors.iter().filter(|x| m.image(m.tiles[*a], **x) == m.tiles[*a]).count() > 1;
        let on: Vec<usize> = (0..n).filter(middle).collect();
        assert!(on.len() > 20, "{} tiles on the middle lines", on.len());
        for from in on.iter().copied().chain((0..n).step_by(23)) {
            let is = t.odds(from, &known(plain));
            for x in &m.mirrors {
                let place = |a: usize| m.place(m.image(m.tiles[a], *x));
                let want = t.odds(place(from), &known(*x));
                for (k, p) in is.iter().enumerate() {
                    let (can, go, tile) = (k / n / GOS, k / n % GOS, k % n);
                    let q = want[(can * GOS + m.flip_go(go, *x)) * n + place(tile)];
                    assert!((p - q).abs() < 1e-3, "from {:?} mirrored {x:?}: move {go} of a fighter on {:?} that may {can} is {p}, mirrored {q}", m.tile(m.tiles[from]), m.tile(m.tiles[tile]));
                }
            }
        }
        // the aims as well: as many from every tile and its image, that hit as much
        for a in 0..n {
            for x in &m.mirrors {
                let sum = |a: usize| (t.aims.of(a).len(), t.aims.of(a).map(|k| t.aims.hits(k).len()).sum::<usize>());
                assert_eq!(sum(a), sum(m.place(m.image(m.tiles[a], *x))));
            }
        }
    }

    /// The aims are taken as strictly as songbird takes them. The numbers: 4,600 of its shots from out of sight, from the half of the games that nothing was fitted
    /// on. By map and by how likely the best aim of the tile meets us: that chance on average, how many aims meet us not at all, up to 0.1, 0.3, 0.6, 0.9 times and
    /// as often as the best one, how often those do beside it on average, and how many of its shots went into the first two and into the last two of these.
    /// (Taken as it was before, by e to the power of 3.5 times that, half of its shots went into the first two: a shot was on us 2.5 times as often as said on pillars.)
    #[test]
    fn songbird_takes_the_aims_that_meet_us() {
        let counted: [(f32, [usize; 6], [f32; 6], f32, f32); 8] = [
            (0.026, [58, 38, 10, 6, 3, 3], [0.0, 0.027, 0.174, 0.438, 0.730, 1.0], 0.198, 0.478),
            (0.092, [58, 48, 8, 5, 2, 2], [0.0, 0.018, 0.181, 0.434, 0.738, 1.0], 0.161, 0.564),
            (0.243, [60, 48, 6, 4, 3, 2], [0.0, 0.013, 0.187, 0.428, 0.752, 1.0], 0.117, 0.662),
            (0.559, [60, 41, 6, 4, 4, 4], [0.0, 0.014, 0.177, 0.465, 0.746, 1.0], 0.113, 0.774),
            (0.030, [71, 44, 12, 7, 4, 2], [0.0, 0.023, 0.180, 0.429, 0.742, 1.0], 0.123, 0.441),
            (0.094, [65, 57, 10, 6, 4, 3], [0.0, 0.022, 0.177, 0.434, 0.748, 1.0], 0.166, 0.458),
            (0.236, [71, 49, 9, 7, 4, 4], [0.0, 0.017, 0.181, 0.435, 0.751, 1.0], 0.134, 0.585),
            (0.555, [66, 45, 11, 9, 6, 6], [0.0, 0.018, 0.200, 0.430, 0.746, 1.0], 0.088, 0.685),
        ];
        for (best, many, beside, far, near) in counted {
            let meets: Vec<f32> = many.iter().zip(beside).flat_map(|(n, x)| std::iter::repeat_n(x * best, *n)).collect();
            let mut share = Vec::new();
            aims_taken([&meets, &meets], &mut share);
            assert!((share.iter().sum::<f32>() - 1.0).abs() < 1e-4);
            let said = |on: &dyn Fn(f32) -> bool| share.iter().zip(&meets).filter(|x| on(x.1 / best)).map(|x| x.0).sum::<f32>();
            let (low, high) = (said(&|x| x <= 0.1), said(&|x| x > 0.6));
            assert!((low - far).abs() < 0.08, "best aim {best}: {low:.3} of the shots on aims that hardly meet us, counted {far}");
            assert!((high - near).abs() < 0.12, "best aim {best}: {high:.3} of the shots on the good aims, counted {near}");
        }
    }
}

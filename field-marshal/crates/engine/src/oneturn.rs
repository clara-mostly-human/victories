//! The one pass on the board: from what is there now, with the real waits of both, to the settled tables (`onepass`).
//! It is gone through once for each of our own weapons that is ready, with that weapon used, and once with none.

use std::cell::OnceCell;
use super::hot::Ready;
use super::icy::Waiting;
use super::padtables::Coming;
use super::settled::Mix;
use super::{answered, caught, first, more, First, OnePass, Started, SEEN};
use crate::shots::{shortest, Danger, FLIGHT};
use crate::crossing::{kind, Cell, Crossing, Feet, Places, Target, FADE, NONE};
use crate::geom::{chebyshev, DIR_VEC, P};
use crate::healths::Missing;
use crate::late::Late;
use crate::habits::{may, ARMED, FAR, FEET, KINDS};
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{parallel, turn_of, wait_of, Board, MoveMap, Wait, GOS};
use crate::rules::AttackKind;
use crate::setupbook::{waits, weapons, Waits};
use crate::setuppack::query;
use crate::state::{Area, State};
use crate::step::fly_on;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// How often a move into a frost about to go off is made, as a share of what habit says.
const ICY: f32 = 0.05;
/// What setups with gun, push and frost bring a tick in the settled tables, which have every weapon ready: what a tick without one costs beside
/// its own hits, in hp.
const SETUPS_WITH: [f32; 3] = [0.15, 0.28, 0.08];
/// How far away a push or a shot can still hit in the turn it is made, in tiles: both dash, and the push or the first tick of the shot.
const STRIKE_NEAR: i32 = 8;
/// How often a shot hits all the same that the one it is aimed at could have stepped out of (270 columns games from tick 400 on).
const LAPSE: f32 = 0.08;
/// How far away a shot is fired that has to be got out of the way of, in tiles.
const SHOT_FAR: i32 = 2 * FLIGHT as i32;
/// How far a frost is thrown, in tiles.
const FROST_FAR: i32 = 7;

/// One of our weapons used, or none: the board after it; where the frost is thrown, and what it brings beside its own hit; the moves it is for, a bit each.
type Run = (Option<usize>, State, Option<(P, f32)>, u32);
/// At most so many tiles are looked at to throw a frost at.
const TILES: usize = 4;

/// One of our moves with one of our weapons, or none.
#[derive(Clone, Debug)]
pub struct Way {
    pub go: usize,
    pub attack: Option<usize>,
    /// where the frost is thrown
    pub aim: Option<P>,
    /// what we can expect to get and what they get
    pub ours: f32,
    pub theirs: f32,
}

/// A move of the other's, how often it is made as a share of what habit says, and what the position after it is worth to us and to them.
#[derive(Clone, Copy, Debug)]
pub struct After {
    pub go: usize,
    pub often: f32,
    pub ours: f32,
    pub theirs: f32,
    /// what of theirs is their gun and their push, each less what is left of it once it is used in this very turn
    pub keeps: [f32; 2],
}

/// How often a push that is ready is used in a turn in which it brings so many hp by how the one it hits usually moves: counted in 400 columns games (songbird's
/// share is the same).
pub(crate) fn taken(brings: f32) -> f32 {
    const COUNTED: [(f32, f32); 6] = [(0.0, 0.0), (6.5, 0.06), (10.0, 0.16), (14.5, 0.42), (20.0, 0.5), (25.0, 0.56)];
    let k = COUNTED.iter().skip(1).position(|x| brings < x.0).map_or(COUNTED.len() - 2, |k| k);
    let ((a, x), (b, y)) = (COUNTED[k], COUNTED[k + 1]);
    x + (y - x) * ((brings - a) / (b - a)).clamp(0.0, 1.0)
}

/// What a gun or a push does to the one it is used on in this very turn.
#[derive(Clone, Copy, Default)]
struct Blow {
    hp: f32,
    /// into a wall
    slam: bool,
    /// the place it is thrown to
    to: usize,
    /// what the place it is thrown to and being held there changes in what we get and what they get, by the settled tables
    thrown: [f32; 2],
}

/// The other's gun or push in this very turn.
struct Strike {
    /// how often it is used, the move it goes with then, and what it does to us by our move: the move and the aim that hit most by how we move
    used: f32,
    with: usize,
    habit: [Blow; GOS],
    /// by our move and theirs: the same with the aim that hits just that move
    hits: [[Blow; GOS]; GOS],
}

/// A weapon of theirs that is ready at one of the ticks ahead, for one pair of places.
struct Arm<'a> {
    /// how often it is used by habit
    used: f32,
    /// what a use brings in later ticks, and what it costs that it has to load again
    later: f32,
    late: f32,
    /// by our move: what it takes in that very tick, the usual way and the worst
    hits: Option<&'a [[u8; 2]; GOS]>,
}

/// What hits whoever stands there at one of the ticks: 0 us, 1 them.
struct Hit {
    t: usize,
    who: usize,
    tiles: Vec<bool>,
    hp: f32,
    /// how often a move into it is made
    eps: f32,
}

/// The ticks from the board on.
struct Pass {
    feet: Feet,
    places: [Vec<Places>; 2],
    /// what each waits for and how long its power-up lasts, we first
    with: [(Waits, i32); 2],
    /// what the settled tables are read with at the last tick gone through
    settled: Mix,
    /// by our place and theirs at each tick from the first on: our setup that is on and theirs
    on: Vec<[Vec<f32>; 2]>,
    /// by tick (0: this turn), what the weapons that are ready then make of their odds: by kind of move and `Kept::class`
    armed: Vec<[Vec<f32>; 3]>,
    /// by their place at each tick and each of its moves (`Goes`), what the pads make of it; empty: nothing
    goes: Vec<Goes>,
    /// the pads each can have by then, and the tiles of all of them (`PADS` at most)
    pads: [Vec<Target>; 2],
    filled: Vec<u16>,
    /// the power pads that are there after the last tick gone through or come later, if nobody takes them before, and their bit if one can
    coming: Vec<(Coming, Option<usize>)>,
    /// the health pads that lie there then, if nobody takes them before (as `Healths` has them), and their bit if one can
    lying: Vec<(usize, Option<usize>)>,
    /// how much hp the two miss, for what the health pads add
    missing: Option<Missing>,
    /// what the zone leaves of their worth, for us and for them by place
    visits: Option<[Vec<f32>; 2]>,
    /// by tick: how the settled tables are read with the power-ups as they are, with one just taken by us, by them
    power: Vec<[Mix; 3]>,
    hits: Vec<Hit>,
    /// what the zone takes from us (`Crossing::zone`)
    zone: Vec<[Vec<f32>; 2]>,
    /// what it takes where a setup is played at each tick (`Crossing::zone_out`)
    out: Vec<Vec<f32>>,
    /// with `OnePass::ring`: by tick from 1 on, by place and wait of `feet`, what the zone takes on that tick, on the last one with all it
    /// takes later; and by place what it takes from one held there by a setup from then on
    ring: Option<Vec<Vec<f32>>>,
    /// the tick of the position
    begins: i32,
    held: Vec<Vec<f32>>,
    /// what the zone costs them by where they are at the last tick (`Crossing::zone_late`)
    late: Vec<f32>,
    /// by fighter, tile and wait at the last tick: what the frosts take that go off later (`later_frosts`)
    frozen: [Vec<f32>; 2],
    /// what the dash waits right after one
    dashed: i32,
    /// by tick, side and pair of places: `OnePass::caught`, worked out where it is first asked for (the same whichever pads are there)
    caught: Vec<[Vec<OnceCell<f32>>; 2]>,
}

/// What a pair of places is worth, in hp: what we get and what they get by setups, pads, what is on the board and the settled tables, then what our
/// gun, push and frost still bring that have not been used by then, and theirs.
type Worth = [f32; 8];

pub(super) fn ours_of(x: &Worth) -> f32 {
    x[0] + x[2] + x[3] + x[4]
}
pub(super) fn theirs_of(x: &Worth) -> f32 {
    x[1] + x[5] + x[6] + x[7]
}

/// By our place and theirs at one tick.
#[derive(Clone, Default)]
struct Tick {
    hp: Vec<Worth>,
    /// whether we start a setup there
    begun: Vec<bool>,
}

/// The moves of all of the other's places at a tick, one after another.
struct Goes {
    /// by place, where its moves begin; one more for the end
    from: Vec<u32>,
    go: Vec<u8>,
    /// its place a tick later, with nobody in the way, and its wait then
    to: Vec<u16>,
    wait: Vec<u8>,
    /// what the pads make of its odds
    pull: Vec<f32>,
}

/// What the live turn looks up, worked out once a map.
pub struct Kept {
    /// by the other's move, our tile and its own: how near it is, how much nearer the move brings it, whether next to us and in sight of us
    class: Vec<u8>,
    /// by our tile and theirs: its place in `Crossing::near`
    near: Vec<u16>,
    /// by our tile and place in `Crossing::near`, by what the other may do: our moves that can end elsewhere because of one of its
    clash: Vec<Vec<[u32; 4]>>,
}

const CLASSES: usize = FAR * 7 * 4;
/// The pads a turn is worked out with at most, the nearest first: every one more takes the ticks ahead twice as often.
const PADS: usize = 2;
/// The ticks a power-up just taken lasts.
const POWER_TICKS: i32 = 50;

/// How long the power-ups of both still last `t` ticks from now.
fn left(with: &[(Waits, i32); 2], t: usize) -> [i32; 2] {
    [0, 1].map(|k| (with[k].1 - t as i32).max(0))
}

impl Kept {
    pub fn new(e: &Engine, c: &Crossing) -> Kept {
        let n = c.m.tiles.len();
        let at = |t: usize| c.m.tile(c.m.tiles[t]);
        let far: Vec<u8> = (0..n * n).map(|k| chebyshev(at(k / n), at(k % n)) as u8).collect();
        let sees: Vec<bool> = parallel(n, |a| (0..n).map(|b| crate::observe::can_see(&e.rules, &e.map, at(b), at(a))).collect::<Vec<_>>()).concat();
        let class = (0..GOS * n * n).map(|k| {
            let (g, a, b) = (k / (n * n), k / n % n, k % n);
            let to = c.to[g][b] as usize;
            let (d, then) = (far[a * n + b] as usize, far[a * n + to] as usize);
            let closer = (d as i32 - then as i32 + 3).clamp(0, 6) as usize;
            (((crate::habits::bucket(d as i32) * 7 + closer) * 2 + (then <= 1) as usize) * 2 + sees[a * n + to] as usize) as u8
        }).collect();
        let mut near = vec![NONE; n * n];
        (0..n).for_each(|a| c.near[a].iter().enumerate().for_each(|(k, x)| near[a * n + x.0 as usize] = k as u16));
        let clash = parallel(n, |a| c.near[a].iter().map(|(b, cell)| {
            let mut out = [0u32; 4];
            for (ga, row) in cell.iter().enumerate() {
                for (gb, to) in row.iter().enumerate().filter(|x| *x.1 != (c.to[ga][a], c.to[x.0][*b as usize])) {
                    let _ = to;
                    (0..4).filter(|can| gb == 0 || can >> (kind(gb) - 1) & 1 != 0).for_each(|can| out[can] |= 1 << ga);
                }
            }
            out
        }).collect());
        Kept { class, near, clash }
    }
}

/// What `OnePass::there` reads the tables with at the beginning of a tick.
pub(super) struct Then<'a> {
    begins: i32,
    settled: &'a Mix,
    /// the tables of the end of the game, and how the settled ones are read with nobody powered
    closing: Option<(&'a Late, Mix)>,
    /// the power pads and the health pads that count
    coming: Vec<Coming>,
    lying: Vec<usize>,
    missing: Option<&'a Missing>,
    /// what the zone leaves of the health pads' worth, for us and for them by place
    visits: Option<&'a [Vec<f32>; 2]>,
    /// how much more the hits of the two are
    pay: [f32; 2],
}

/// What the places after some ticks are worth (`OnePass::ends`).
pub struct Ends<'a> {
    o: &'a OnePass<'a>,
    /// which of the tables' waits a wait is, by step, dash and held (`WAITS` of each)
    waits: Vec<u8>,
    mix: Mix,
    /// by fighter, ours first: how much more its hits are, and for how long its gun, push and frost still load
    pay: [f32; 2],
    late: [[usize; 3]; 2],
    coming: Vec<Coming>,
    /// the power pads that count, by their number on the map; which of them nobody has taken is a bit each
    pub pads: Vec<usize>,
    /// where each can be: the tile and the wait
    pub lists: [Vec<(u16, u8)>; 2],
    /// by the pads still there, our place and theirs
    pub worth: Vec<Vec<f32>>,
}

/// More than any wait.
const WAITS: usize = 16;

/// Which of the tables' waits comes nearest to one, by step, dash and held.
pub fn near_waits(m: &MoveMap) -> Vec<u8> {
    let find = |ok: &dyn Fn(&Wait) -> bool| m.waits.iter().position(|w| ok(w));
    let one = |k: usize| {
        let w = Wait { step: (k / WAITS / WAITS) as i32, dash: (k / WAITS % WAITS) as i32, held: (k % WAITS) as i32 };
        let dash = w.dash.max(w.held);
        find(&|x| *x == w).or_else(|| find(&|x| x.held == 0 && x.step == w.step.max(w.held).min(1) && x.dash == dash)).or_else(|| find(&|x| x.held == 0 && x.step == 0 && x.dash == dash)).unwrap_or(0) as u8
    };
    (0..WAITS * WAITS * WAITS).map(one).collect()
}

/// The place of a fighter that stands there and waits so. `waits`: `near_waits`.
fn near_place(m: &MoveMap, waits: &[u8], at: P, w: Wait) -> (u16, u8) {
    (m.place(m.tile_at(at)) as u16, wait_nr(waits, w))
}

/// Which of the tables' waits this one is taken for.
pub(crate) fn wait_nr(waits: &[u8], w: Wait) -> u8 {
    waits[[w.step, w.dash, w.held].iter().fold(0, |k, v| k * WAITS + (*v).clamp(0, WAITS as i32 - 1) as usize)]
}

impl Ends<'_> {
    /// The place of a fighter that stands there and waits so.
    pub fn place(&self, at: P, w: Wait) -> (u16, u8) {
        near_place(self.o.c.m, &self.waits, at, w)
    }

    /// What our place and theirs are worth, `there`: the pads still there.
    pub fn of(&self, there: usize, (a, wa): (u16, u8), (b, wb): (u16, u8)) -> f32 {
        let (o, c) = (self.o, self.o.c);
        let (n, w, a, wa, b, wb) = (c.m.tiles.len(), c.m.n_waits(), a as usize, wa as usize, b as usize, wb as usize);
        let k = c.number((a, wa), (b, wb));
        let (g, l) = o.settled.at(k, &self.mix);
        let mut v = g - l;
        if there != 0 {
            let coming: Vec<Coming> = self.coming.iter().enumerate().filter(|x| there >> x.0 & 1 != 0).map(|x| *x.1).collect();
            let more = o.pads.as_ref().unwrap().at(&coming, k, (a, wa), (b, wb));
            v += more[0] - more[1];
        }
        for (side, place) in [(a * n + b) * w + wb, (b * n + a) * w + wa].into_iter().enumerate() {
            let late: f32 = (0..3).map(|i| o.late(side, i, o.hot.of(side, i, place), self.late[side][i], [(a, wa), (b, wb)])).sum();
            v += self.pay[side] * if side == 0 { late } else { -late };
        }
        v
    }
}

impl OnePass<'_> {
    /// Every way to play this turn for fighter `x` of `s`. `replies`: the odds of the other's moves of this very turn, `habit`: of ours, as the other
    /// sees us.
    pub fn ways(&self, e: &Engine, s: &State, x: usize, replies: &[(usize, f32)], habit: &[(usize, f32)], threads: usize) -> Vec<Way> {
        let strikes = self.strikes(e, s, x, habit);
        let kinds = weapons(e);
        let us = waits(s, x, &kinds).0;
        let mut runs: Vec<Run> = vec![(None, *s, None, u32::MAX)];
        // (what a frost brings on one that has no dash to leave with)
        let powered = more(e, waits(s, x, &kinds).1 > 0);
        let [a, b] = [x, 1 - x].map(|i| self.c.m.place(self.c.m.tile_at(s.fighters[i].pos)));
        let them = waits(s, 1 - x, &kinds).0;
        let caught = self.caught(0, [a, b], [wait_of(s, x), wait_of(s, 1 - x)], [us, them], 0);
        for (k, attack) in kinds.into_iter().enumerate().filter(|k| us[0] == 0 && us[3 + k.0] == 0) {
            let mut n = *s;
            n.fighters[x].cd_attack[attack] = e.rules.attacks[attack].cooldown;
            if k != 2 {
                runs.push((Some(attack), n, None, u32::MAX));
                continue;
            }
            for (aim, hits, moves) in self.aimed(e, s, x, attack, replies) {
                let mut n = n;
                if self.put(e, &mut n, x, attack, aim) {
                    runs.push((Some(attack), n, Some((aim, powered * (caught - hits * e.rules.attacks[attack].damage as f32).max(0.0))), moves));
                }
            }
        }
        // (all as deep as the deepest)
        let least = if self.own == 2 { runs.iter().map(|r| self.blast(&r.1, x)).max().unwrap_or(0) } else { 0 };
        // (the other moves without knowing which weapon we use this very turn, so its odds are those of the turn without one)
        let plain = self.leads(e, &runs[0].1, x, None, least);
        let known = self.blind.then(|| self.answers(&plain, replies, habit));
        let fires = runs.iter().any(|r| r.0 == Some(kinds[0])).then(|| self.fires(e, s, x, known.as_deref().unwrap_or(replies))).unwrap_or_default();
        let one = |r: &Run| self.run(e, s, r, least, x, replies, habit, &strikes, known.as_deref(), &plain, &fires);
        let first = one(&runs[0]);
        let others = &runs[1..];
        let others: Vec<Way> = if threads > 1 { std::thread::scope(|sc| others.iter().map(|r| sc.spawn(move || one(r))).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect()) } else { others.iter().flat_map(one).collect() };
        first.into_iter().chain(others).collect()
    }

    /// What our gun brings in this very turn by our move, and where it is aimed then: by how the other moves this turn, and as well as it can get out of the way from there on
    /// (`fires`). Empty: not asked for.
    fn fires(&self, e: &Engine, s: &State, x: usize, replies: &[(usize, f32)]) -> Vec<(usize, f32, P)> {
        let Some(dash) = self.fires else { return Vec::new() };
        let c = self.c;
        let place = |p: P| c.m.place(c.m.tile_at(p));
        let feet = c.feet_of(e, s, [x, 1 - x]);
        let wait = feet.waits.iter().position(|w| *w == wait_of(s, 1 - x)).unwrap();
        let from = s.fighters[1 - x].pos;
        let next: Vec<(usize, usize, usize)> = c.moves(&feet, 1, 0, place(from), wait).map(|(h, w)| (h, c.to[h][place(from)] as usize, w)).collect();
        let odds = |h: usize| if next.len() == 1 { 1.0 } else { replies.iter().find(|r| r.0 == h).map_or(0.0, |r| r.1) };
        let all: f32 = next.iter().map(|n| odds(n.0)).sum::<f32>().max(1e-9);
        let attack = weapons(e)[0];
        let hp = e.rules.attacks[attack].damage as f32 * more(e, waits(s, x, &weapons(e)).1 > 0);
        let mut at: Vec<usize> = next.iter().map(|n| n.1).collect();
        at.sort_unstable();
        at.dedup();
        (0..GOS).filter(|go| may(e, s, x, *go)).filter_map(|go| {
            let here = c.landing(go, s.fighters[x].pos);
            let mut dirs: Vec<P> = at.iter().map(|t| c.m.tile(c.m.tiles[*t])).filter(|t| *t != here).map(|t| shortest([t[0] - here[0], t[1] - here[1]])).collect();
            dirs.sort_unstable();
            dirs.dedup();
            let brings = |d: P| {
                let way = c.flies(e, attack, here, d);
                // (nothing hits a fighter in the turn it dashes)
                let after = |b: usize, w: usize| if way[1..].iter().any(|t| t.contains(&(b as u16))) { c.flees(&feet, 1, &way, 1, b, w, hp, dash).max(LAPSE * hp) } else { 0.0 };
                next.iter().map(|(h, b, w)| odds(*h) * if *h < 9 && way[0].contains(&(*b as u16)) { hp } else { after(*b, *w) }).sum::<f32>() / all
            };
            dirs.into_iter().map(|d| (go, brings(d), [here[0] + d[0], here[1] + d[1]])).max_by(|a, b| a.1.total_cmp(&b.1))
        }).collect()
    }

    /// Where setups would be started this turn (`started`).
    pub fn started_now(&self, e: &Engine, s: &State, x: usize) -> Started {
        let who = [x, 1 - x];
        self.started(who.map(|i| self.c.m.place(self.c.m.tile_at(s.fighters[i].pos))), who.map(|i| wait_of(s, i)), who.map(|i| waits(s, i, &weapons(e)).1 > 0))
    }

    /// The tiles a frost can be thrown at from each place of `from`, and how likely it hits there.
    pub fn throws_at(&self, e: &Engine, s: &State, x: usize, attack: usize, replies: &[(usize, f32)], from: &[P]) -> Vec<Vec<(P, f32)>> {
        let AttackKind::Area { fuse, .. } = e.rules.attacks[attack].kind else { return Vec::new() };
        let c = self.c;
        let t = c.target(e, s, 1 - x, fuse as usize + 1);
        let odds = c.odds_from(e, s, 1 - x, c.m.place(c.m.tile_at(s.fighters[x].pos)), &t);
        let mut known: Vec<(P, f32)> = Vec::new();
        let mut hits = |at: P, danger: &Danger| match known.iter().find(|k| k.0 == at) {
            Some(k) => k.1,
            None => { known.push((at, c.risk(&t, danger, &odds, Some(replies), ICY))); known.last().unwrap().1 }
        };
        from.iter().map(|from| c.aims(e, attack, *from, &t).iter().map(|a| (a.0, hits(a.0, &a.1))).collect()).collect()
    }

    /// Where a frost is thrown, how likely it hits there, and with which moves (a bit each): for every move the tile it hits likeliest at of those in reach from
    /// where the move ends, `TILES` in all at most.
    fn aimed(&self, e: &Engine, s: &State, x: usize, attack: usize, replies: &[(usize, f32)]) -> Vec<(P, f32, u32)> {
        let best = |l: &[(P, f32)]| l.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1));
        if !self.moved {
            return self.throws_at(e, s, x, attack, replies, &[s.fighters[x].pos]).iter().filter_map(|l| best(l)).map(|(at, hits)| (at, hits, u32::MAX)).collect();
        }
        let goes: Vec<usize> = (0..GOS).filter(|go| may(e, s, x, *go)).collect();
        let from: Vec<P> = goes.iter().map(|go| self.c.landing(*go, s.fighters[x].pos)).collect();
        let mut lists = self.throws_at(e, s, x, attack, replies, &from);
        let mut out: Vec<(P, f32, u32)> = Vec::new();
        let there = s.fighters[1 - x].pos;
        if self.tiles == 1 {
            lists.iter_mut().for_each(|l| l.retain(|a| a.0 == there));
        } else if self.tiles == 3 {
            for (go, l) in goes.iter().zip(&lists) {
                for (at, hits) in l {
                    match out.iter_mut().find(|o| o.0 == *at) {
                        Some(o) => o.2 |= 1 << go,
                        None => out.push((*at, *hits, 1 << go)),
                    }
                }
            }
            return out;
        }
        // (the tile that is the best of the most moves first; a move takes the best of the tiles taken, or none)
        while out.len() < TILES {
            let left: Vec<(P, f32)> = lists.iter().filter(|l| !l.iter().any(|a| out.iter().any(|o| o.0 == a.0 && o.1 >= 0.8 * best(l).unwrap().1))).filter_map(|l| best(l)).collect();
            let Some(next) = left.iter().max_by_key(|a| left.iter().filter(|b| b.0 == a.0).count()) else { break };
            out.push((next.0, next.1, 0));
        }
        for (go, l) in goes.iter().zip(&lists) {
            if let Some(k) = (0..out.len()).filter(|k| l.iter().any(|a| a.0 == out[*k].0)).max_by(|a, b| out[*a].1.total_cmp(&out[*b].1)) {
                out[k].2 |= 1 << go;
            }
        }
        out.retain(|o| o.2 != 0);
        if self.tiles == 2 && !out.iter().any(|o| o.0 == there) {
            // (with every move that can throw it there)
            let hits = lists.iter().flatten().find(|a| a.0 == there).map(|a| a.1);
            let moves = goes.iter().zip(&lists).filter(|l| l.1.iter().any(|a| a.0 == there)).map(|l| 1 << l.0).sum();
            out.extend(hits.map(|hits| (there, hits, moves)));
        }
        out
    }

    /// Puts a frost thrown at `at` on the board of `s`; false if there is no room for it.
    fn put(&self, e: &Engine, s: &mut State, x: usize, attack: usize, at: P) -> bool {
        let AttackKind::Area { fuse, radius, slow, .. } = e.rules.attacks[attack].kind else { return false };
        let n = s.n_areas as usize;
        if n == s.areas.len() {
            return false;
        }
        s.areas[n] = Area { id: s.next_projectile_id, owner: x as u8, attack: attack as u8, pos: at, origin: s.fighters[x].pos, launched_tick: s.tick, explodes_tick: s.tick + fuse, radius, damage: e.rules.attacks[attack].damage, slow };
        s.n_areas += 1;
        true
    }

    /// What every pair of places both can be on after `ticks` more ticks is worth to fighter `x` of `s` less what it is worth to the other, by the settled tables,
    /// the power pads still to come and the weapons as they are if none is used by then.
    pub fn ends(&self, e: &Engine, s: &State, x: usize, ticks: usize) -> Ends<'_> {
        let c = self.c;
        let feet = c.feet_of(e, s, [x, 1 - x]);
        let with = [x, 1 - x].map(|i| waits(s, i, &weapons(e)));
        let at = |i: usize| (c.m.place(c.m.tile_at(s.fighters[i].pos)), feet.waits.iter().position(|w| *w == wait_of(s, i)).unwrap());
        let lists = [(0, x), (1, 1 - x)].map(|(who, i)| {
            let (tile, wait) = at(i);
            let last = c.ahead(&feet, who, tile, wait, ticks).pop().unwrap();
            let mut l: Vec<(u16, u8)> = last.list.iter().map(|(t, w)| (*t, feet.near[*w as usize] as u8)).collect();
            l.sort_unstable();
            l.dedup();
            l
        });
        let coming = self.pads.as_ref().map_or(Vec::new(), |t| t.coming(s, ticks));
        let pads = self.pads.as_ref().map_or(Vec::new(), |t| coming.iter().map(|x| t.pad(x.0)).collect());
        let mut out = Ends { o: self, waits: near_waits(c.m), mix: self.settled.mix(left(&with, ticks)), pay: with.map(|w| more(e, w.1 > ticks as i32)), late: with.map(|w| [0, 1, 2].map(|i| (w.0[3 + i] as usize).saturating_sub(ticks))), coming, pads, lists, worth: Vec::new() };
        out.worth = (0..1usize << out.pads.len()).map(|there| out.lists[0].iter().flat_map(|a| out.lists[1].iter().map(|b| out.of(there, *a, *b)).collect::<Vec<_>>()).collect()).collect();
        out
    }

    /// The odds of the other's moves of this very turn, `replies` by habit, bent by what each brings it against ours (`OnePass::answer`).
    fn answers(&self, leads: &[(usize, Vec<After>)], replies: &[(usize, f32)], habit: &[(usize, f32)]) -> Vec<(usize, f32)> {
        let [bend, pull] = self.answer;
        if pull == 0.0 {
            return replies.to_vec();
        }
        let share = |go: usize| habit.iter().find(|q| q.0 == go).map_or(0.0, |q| q.1.powf(bend));
        let all: f32 = leads.iter().map(|x| share(x.0)).sum();
        let brings = |h: usize| leads.iter().map(|(go, after)| share(*go) * after.iter().find(|x| x.go == h).map_or(0.0, |x| x.theirs - x.ours)).sum::<f32>() / all.max(1e-9);
        let worth: Vec<f32> = replies.iter().map(|r| brings(r.0)).collect();
        let most = worth.iter().copied().fold(f32::MIN, f32::max);
        let odds: Vec<f32> = replies.iter().zip(&worth).map(|(r, x)| r.1.powf(bend) * (pull * (x - most)).exp()).collect();
        let all: f32 = odds.iter().sum();
        replies.iter().zip(odds).map(|(r, q)| (r.0, q / all.max(1e-9))).collect()
    }

    /// `known`: the odds of the other's moves of this turn; none: as it would answer this very weapon. `plain`: what `OnePass::leads` says of the turn without a weapon.
    #[allow(clippy::too_many_arguments)]
    fn run(&self, e: &Engine, s: &State, (attack, then, aim, moves): &Run, least: usize, x: usize, replies: &[(usize, f32)], habit: &[(usize, f32)], strikes: &[Option<Strike>; 2], known: Option<&[(usize, f32)]>, plain: &[(usize, Vec<After>)], fires: &[(usize, f32, P)]) -> Vec<Way> {
        let c = self.c;
        let mean = self.mean_now(e, s, x);
        let icy = aim.map(|_| c.facts.slows(s, 1 - x).first().copied().unwrap_or_default());
        let near = |i: usize| c.m.place(c.m.tile_at(s.fighters[i].pos));
        let (a, b) = (near(x), near(1 - x));
        let feet = c.feet_of(e, s, [x, 1 - x]);
        let wb = feet.near[feet.waits.iter().position(|w| *w == wait_of(s, 1 - x)).unwrap()];
        let [gun, push, _] = weapons(e).map(|k| *attack == Some(k));
        let (me, more) = (x, more(e, waits(s, x, &weapons(e)).1 > 0));
        let now = self.started_now(e, s, x);
        let out = self.ring.as_ref().map_or_else(|| c.zone_out(e, s, x, 0).get(a).copied().unwrap_or(0.0), |r| r.held(s.tick, a));
        let leads = if attack.is_none() { plain.to_vec() } else { self.leads(e, then, x, icy, least) };
        let answers = known.map_or_else(|| self.answers(&leads, replies, habit), <[_]>::to_vec);
        let replies = &answers[..];
        let leads = if push && self.thrown { self.after_push(e, s, x, leads) } else if push && self.slams { self.after_slam(e, s, x, leads, plain) } else { leads };
        leads.into_iter().filter(|x| moves >> x.0 & 1 != 0).map(|(go, after)| {
            let odds = |h: usize| if after.len() == 1 { 1.0 } else { replies.iter().find(|r| r.0 == h).map_or(0.0, |r| r.1) };
            let plain = || after.iter().map(|x| (odds(x.go) * x.often, x.ours, x.theirs));
            let (g, l) = if strikes.iter().all(Option::is_none) {
                answered(self.guard, plain())
            } else {
                // (one that slams us is a setup of theirs)
                let hit = |x: &After, k: usize, by: Blow| if by.slam && !self.thrown {
                    let burns = if self.slams { self.burns(s, me, go, x.go) } else { [0.0; 2] };
                    let [g, l] = self.paid.they_start([0.0, by.hp], self.paid.rest([x.ours - burns[1], x.theirs - burns[0]], mean), now);
                    (g + burns[1], l + if self.slams { self.ring.as_ref().map_or(out, |r| r.held(s.tick, by.to)) } else { out })
                } else {
                    (x.ours + by.thrown[0], x.theirs + by.hp + by.thrown[1] - x.keeps[k])
                };
                let habit = answered(0.0, plain());
                let (mut by_habit, mut left) = ((0.0, 0.0), 1.0f32);
                let mut worst = plain().map(|x| (x.1, x.2)).min_by(|x, y| (x.0 - x.1).total_cmp(&(y.0 - y.1))).unwrap();
                for (k, strike) in strikes.iter().enumerate().filter_map(|(k, x)| Some((k, x.as_ref()?))) {
                    let (g, l) = after.iter().find(|x| x.go == strike.with).map_or(habit, |x| hit(x, k, strike.habit[go]));
                    let used = strike.used.min(left);
                    (by_habit, left) = ((by_habit.0 + used * g, by_habit.1 + used * l), left - used);
                    for (g, l) in after.iter().map(|x| hit(x, k, strike.hits[go][x.go])) {
                        if g - l < worst.0 - worst.1 {
                            worst = (g, l);
                        }
                    }
                }
                let mix = |habit: f32, by_habit: f32, worst: f32| (1.0 - self.guard) * (left * habit + by_habit) + self.guard * worst;
                (mix(habit.0, by_habit.0, worst.0), mix(habit.1, by_habit.1, worst.1))
            };
            let fires = fires.iter().find(|f| gun && f.0 == go);
            let now = if let Some(f) = fires {
                f.1
            } else if gun {
                // (it is fired from where the move ends, at where the other is now and goes blindly)
                more * self.hot.of(0, 0, (c.to[go][a] as usize * c.m.tiles.len() + b) * c.m.n_waits() + wb).shot()
            } else if push {
                self.pushed(e, s, x, go, replies)
            } else {
                aim.map_or(0.0, |x| x.1)
            };
            let uses = [gun, push, aim.is_some(), kind(go) == 2].iter().zip(self.uses).filter(|x| *x.0).map(|x| x.1).sum::<f32>();
            Way { go, attack: *attack, aim: aim.map(|x| x.0).or(fires.map(|f| f.2)), ours: g + now + uses, theirs: l }
        }).collect()
    }

    /// What the gun and the push of the other's can do in this very turn; none for one that is not ready or can't reach us. `habit`: the odds of our moves.
    fn strikes(&self, e: &Engine, s: &State, x: usize, habit: &[(usize, f32)]) -> [Option<Strike>; 2] {
        let (c, [us, them]) = (self.c, [x, 1 - x].map(|i| s.fighters[i].pos));
        let wait = waits(s, 1 - x, &weapons(e)).0;
        if self.steady.is_some() || wait[0] > 0 || chebyshev(us, them) > if self.flown.is_some() { SHOT_FAR } else { STRIKE_NEAR } {
            return [None, None];
        }
        let place = |p: P| c.m.place(c.m.tile_at(p));
        let feet = c.feet_of(e, s, [x, 1 - x]);
        let wait_now = feet.waits.iter().position(|w| *w == wait_of(s, x)).unwrap();
        let wa = feet.near[wait_now];
        let next: Vec<(usize, usize)> = c.moves(&feet, 0, 0, place(us), wait_now).collect();
        let at = (place(them) * c.m.tiles.len() + place(us)) * c.m.n_waits() + wa;
        let [ours, theirs] = [x, 1 - x].map(|i| (0..GOS).filter(|g| may(e, s, i, *g)).map(|g| (g, c.landing(g, s.fighters[i].pos))).collect::<Vec<_>>());
        let after = |go: usize, h: usize, attack: AttackIn| {
            let (mut n, mut turns) = (*s, [turn_of(go); 2]);
            turns[1 - x] = RawTurn { attack, ..turn_of(h) };
            e.step(&mut n, &turns);
            n
        };
        let thrown = self.throws_to(e, s, x);
        let bare: Vec<State> = ours.iter().flat_map(|(go, _)| theirs.iter().map(|(h, _)| after(*go, *h, AttackIn::None))).collect();
        [0, 1].map(|k| {
            let attack = weapons(e)[k];
            let reach = match e.rules.attacks[attack].kind {
                AttackKind::Projectile { speed, .. } => speed,
                _ => i32::MAX,
            };
            if wait[3 + k] > 0 {
                return None;
            }
            let shot = e.rules.attacks[attack].damage as f32 * more(e, waits(s, 1 - x, &weapons(e)).1 > 0);
            // (a push needs no aim)
            let mut aims: Vec<TargetIn> = if k == 0 { ours.iter().map(|x| TargetIn::Tile(x.1)).collect() } else { vec![TargetIn::Missing] };
            aims.dedup();
            let (mut hits, mut with, mut most) = ([[Blow::default(); GOS]; GOS], (0, [Blow::default(); GOS]), 0.0);
            for (j, (h, from)) in theirs.iter().enumerate() {
                for aim in &aims {
                    let (mut one, mut brings) = ([Blow::default(); GOS], 0.0);
                    let flight = self.flown.zip(match aim { TargetIn::Tile(at) if at != from => Some(at), _ => None }).map(|(dash, at)| (dash, c.flies(e, attack, *from, shortest([at[0] - from[0], at[1] - from[1]]))));
                    for (i, (go, to)) in ours.iter().enumerate().filter(|x| flight.is_some() || chebyshev(x.1 .1, *from) <= reach) {
                        if chebyshev(*to, *from) > reach {
                            let (dash, way) = flight.as_ref().unwrap();
                            let wait = next.iter().find(|x| x.0 == *go).map_or(wait_now, |x| x.1);
                            one[*go].hp = c.flees(&feet, 0, way, 1, place(*to), wait, shot, *dash);
                            brings += one[*go].hp * habit.iter().find(|q| q.0 == *go).map_or(0.0, |q| q.1);
                            if one[*go].hp > hits[*go][*h].hp {
                                hits[*go][*h] = one[*go];
                            }
                            continue;
                        }
                        let (without, n) = (&bare[i * theirs.len() + j], after(*go, *h, AttackIn::Named { attack: attack as u8, target: *aim }));
                        let hp = self.hit(s.tick, without, &n, x);
                        one[*go] = Blow { hp, slam: hp > 0.0 && wait_of(&n, x).held > wait_of(without, x).held, to: place(n.fighters[x].pos), thrown: thrown(without, &n) };
                        brings += (hp + one[*go].thrown[1]) * habit.iter().find(|q| q.0 == *go).map_or(0.0, |q| q.1);
                        if hp > hits[*go][*h].hp {
                            hits[*go][*h] = one[*go];
                        }
                    }
                    if brings > most {
                        (with, most) = ((*h, one), brings);
                    }
                }
            }
            let used = self.hot.of(1, k, at).used;
            let used = if k == 1 && self.taken > 0 { used.max(taken(most)) } else { used };
            hits.iter().flatten().any(|h| h.hp > 0.0).then_some(Strike { used, with: with.0, habit: with.1, hits })
        })
    }

    /// What a push that throws one of the two somewhere else, and holds it there, changes in what we (`x` of `s`) get and what they get, by the settled tables of the
    /// next tick: from the board without it and the one with it. Without `thrown` only what the zone takes from there on, with `shoved`.
    fn throws_to<'t>(&'t self, e: &'t Engine, s: &State, x: usize) -> impl Fn(&State, &State) -> [f32; 2] + 't {
        let mix = self.settled.mix(left(&[x, 1 - x].map(|i| waits(s, i, &weapons(e))), 1));
        let ring = self.ring.as_ref().filter(|r| self.shoved && r.on(s.tick));
        let near = if self.thrown || ring.is_some() { near_waits(self.c.m) } else { Vec::new() };
        let tick = s.tick;
        move |without, with| {
            let at = |s: &State, i: usize| (s.fighters[i].pos, wait_of(s, i));
            if (0..2).all(|i| at(without, i) == at(with, i)) {
                return [0.0; 2];
            }
            if !self.thrown {
                let takes = |s: &State, i: usize| ring.map_or(0.0, |r| { let (place, wait) = near_place(self.c.m, &near, s.fighters[i].pos, wait_of(s, i)); r.from(tick, place as usize, wait as usize) });
                return [1 - x, x].map(|i| takes(with, i) - takes(without, i));
            }
            // (the weapons as they are after the push at both places)
            let with_now = [x, 1 - x].map(|i| waits(with, i, &weapons(e)));
            let pay = with_now.map(|w| more(e, w.1 > 0));
            let (n, w) = (self.c.m.tiles.len(), self.c.m.n_waits());
            let worth = |s: &State| {
                let [(a, wa), (b, wb)] = [x, 1 - x].map(|i| near_place(self.c.m, &near, s.fighters[i].pos, wait_of(s, i))).map(|(p, w)| (p as usize, w as usize));
                let (g, l) = self.settled(&mix, a, wa, b, wb);
                let late = |side: usize, place: usize| (0..3).map(|i| self.late(side, i, self.hot.of(side, i, place), with_now[side].0[3 + i] as usize, [(a, wa), (b, wb)])).sum::<f32>() * pay[side];
                (g + late(0, (a * n + b) * w + wb), l + late(1, (b * n + a) * w + wa))
            };
            let ((g0, l0), (g1, l1)) = (worth(without), worth(with));
            [FADE * (g1 - g0), FADE * (l1 - l0)]
        }
    }

    /// Their gun and push of this very turn, for programs that count: how often each is used by habit, the move it goes with then, what that brings by our
    /// habit, and the most hp it can take from us by our move and theirs.
    pub fn strikes_now(&self, e: &Engine, s: &State, x: usize, habit: &[(usize, f32)]) -> [Option<(f32, usize, f32, [[f32; GOS]; GOS])>; 2] {
        self.strikes(e, s, x, habit).map(|x| x.map(|x| {
            let brings = habit.iter().map(|(go, q)| q * x.habit[*go].hp).sum();
            (x.used, x.with, brings, x.hits.map(|row| row.map(|h| h.hp)))
        }))
    }

    /// `leads` with those our push hits where it throws them, and held.
    fn after_push(&self, e: &Engine, s: &State, x: usize, mut leads: Vec<(usize, Vec<After>)>) -> Vec<(usize, Vec<After>)> {
        if chebyshev(s.fighters[x].pos, s.fighters[1 - x].pos) > STRIKE_NEAR {
            return leads;
        }
        let thrown = self.throws_to(e, s, x);
        let push = AttackIn::Named { attack: weapons(e)[1] as u8, target: TargetIn::Missing };
        for (go, after) in &mut leads {
            for one in after {
                let [without, with] = [AttackIn::None, push].map(|attack| {
                    let (mut n, mut turns) = (*s, [turn_of(one.go); 2]);
                    turns[x] = RawTurn { attack, ..turn_of(*go) };
                    e.step(&mut n, &turns);
                    n
                });
                let [g, l] = thrown(&without, &with);
                (one.ours, one.theirs) = (one.ours + g, one.theirs + l);
            }
        }
        leads
    }

    /// `leads` with those our push slams the other in as a setup of ours that wins so much (what it takes at once is in them then, not in `pushed`).
    fn after_slam(&self, e: &Engine, s: &State, x: usize, mut leads: Vec<(usize, Vec<After>)>, without: &[(usize, Vec<After>)]) -> Vec<(usize, Vec<After>)> {
        if chebyshev(s.fighters[x].pos, s.fighters[1 - x].pos) > STRIKE_NEAR {
            return leads;
        }
        let slams: Vec<(usize, usize, f32, P)> = leads.iter().flat_map(|(go, after)| after.iter().map(move |a| (*go, a.go))).filter_map(|(go, h)| self.slam(e, s, x, go, h).map(|(hp, to)| (go, h, hp, to))).collect();
        if slams.is_empty() {
            return leads;
        }
        // (what each gets after it goes by the place as it is worth `without` the push)
        let (mean, now) = (self.mean_now(e, s, x), self.started_now(e, s, x));
        for (go, h, hp, to) in slams {
            let find = |l: &[(usize, Vec<After>)]| l.iter().find(|l| l.0 == go).and_then(|l| l.1.iter().position(|a| a.go == h).map(|k| l.1[k]));
            let (Some(then), Some(after)) = (find(without), leads.iter_mut().find(|l| l.0 == go).and_then(|l| l.1.iter_mut().find(|a| a.go == h))) else { continue };
            // (without what the zone takes from where they are now: that comes by where they are after it)
            let burns = self.burns(s, x, go, h);
            let [g, l] = self.paid.we_start([hp, 0.0], self.paid.rest([then.ours - burns[1], then.theirs - burns[0]], mean), now);
            let zone = [self.ring.as_ref().map_or(0.0, |r| r.held(s.tick, self.c.m.place(self.c.m.tile_at(to)))), burns[0]];
            (after.ours, after.theirs) = (g + zone[0], l + zone[1]);
        }
        leads
    }

    /// The hp an attack took from fighter `i` on `tick`, from the board without it and the one with it: what the zone takes on the tick where it throws it is counted with
    /// the ticks after it (`Ring`).
    fn hit(&self, tick: i32, without: &State, with: &State, i: usize) -> f32 {
        let zone = |s: &State| self.ring.as_ref().map_or(0.0, |r| r.now(tick, self.c.m.place(self.c.m.tile_at(s.fighters[i].pos))));
        (without.fighters[i].hp - with.fighters[i].hp) as f32 - zone(with) + zone(without)
    }

    /// What the zone takes, from this turn on, from us with our move `go` and from the other with its move `h`: it is in what a position is worth, for the other side.
    fn burns(&self, s: &State, x: usize, go: usize, h: usize) -> [f32; 2] {
        [(x, go), (1 - x, h)].map(|(i, go)| self.ring.as_ref().filter(|r| r.on(s.tick)).map_or(0.0, |r| r.from(s.tick, self.c.m.place(self.c.m.tile_at(self.c.landing(go, s.fighters[i].pos))), r.ready)))
    }

    /// Whether our push with our move `go` slams the other where it moves by `h`: what it takes at once, and where the other is then.
    fn slam(&self, e: &Engine, s: &State, x: usize, go: usize, h: usize) -> Option<(f32, P)> {
        let push = AttackIn::Named { attack: weapons(e)[1] as u8, target: TargetIn::Missing };
        let [without, with] = [AttackIn::None, push].map(|attack| {
            let (mut n, mut turns) = (*s, [turn_of(h); 2]);
            turns[x] = RawTurn { attack, ..turn_of(go) };
            e.step(&mut n, &turns);
            n
        });
        let hp = self.hit(s.tick, &without, &with, 1 - x);
        (hp > 0.0 && wait_of(&with, 1 - x).held > wait_of(&without, 1 - x).held).then_some((hp, with.fighters[1 - x].pos))
    }

    /// What our push brings in this very turn, with our move `go`, where the other moves by `replies`.
    fn pushed(&self, e: &Engine, s: &State, x: usize, go: usize, replies: &[(usize, f32)]) -> f32 {
        if chebyshev(s.fighters[x].pos, s.fighters[1 - x].pos) > STRIKE_NEAR {
            return 0.0;
        }
        let push = AttackIn::Named { attack: weapons(e)[1] as u8, target: TargetIn::Missing };
        let thrown = self.throws_to(e, s, x);
        // (`after_push` has it already with `thrown`)
        let brings = |h: usize| {
            let [without, with] = [AttackIn::None, push].map(|attack| {
                let (mut n, mut turns) = (*s, [turn_of(h); 2]);
                turns[x] = RawTurn { attack, ..turn_of(go) };
                e.step(&mut n, &turns);
                n
            });
            self.hit(s.tick, &without, &with, 1 - x) + if self.thrown { 0.0 } else { thrown(&without, &with)[0] }
        };
        let all: f32 = replies.iter().map(|r| r.1).sum();
        replies.iter().filter(|r| r.1 > 0.0 && !(self.slams && !self.thrown && self.slam(e, s, x, go, r.0).is_some())).map(|(h, q)| q * brings(*h)).sum::<f32>() / all.max(1e-9)
    }

    /// By each move of fighter `x` and each of the other's: what the position after them is worth to both. `icy`: the tiles a step from which is
    /// slowed for the other in this very turn, where a frost of ours on the board of `s` is not thrown yet. `least`: how many ticks to look ahead at least, if there is time.
    pub fn leads(&self, e: &Engine, s: &State, x: usize, icy: Option<Board>, least: usize) -> Vec<(usize, Vec<After>)> {
        let c = self.c;
        let p = self.lay_out(e, s, x, icy, least);
        let now = self.back_to_now(e, &p);
        let first = now.last().unwrap();
        let ((a, wa), (b, wb)) = (p.places[0][0].list[0], p.places[1][0].list[0]);
        let (a, wa, b, wb, w, wide, n) = (a as usize, wa as usize, b as usize, wb as usize, p.feet.n(), p.places[1][1].list.len(), c.m.tiles.len());
        let theirs: Vec<(usize, usize)> = c.moves(&p.feet, 1, 0, b, wb).collect();
        let late = [0, 1].map(|k| (self.hot.loads[k] as usize).saturating_sub(p.places[0].len() - 1));
        c.moves(&p.feet, 0, 0, a, wa).map(|(go, wa2)| (go, theirs.iter().map(|(h, wb2)| {
            let (a2, b2) = c.meet(a, b, go, *h);
            let k = p.places[0][1].at[a2 * w + wa2] as usize * wide + p.places[1][1].at[b2 * w + wb2] as usize;
            let all = now.len() - 1;
            let took = self.over(&p, all, 0, 0, a, go, a2).map(|d| (0, d)).or_else(|| self.over(&p, all, 1, 0, b, *h, b2).map(|d| (1, d)));
            let first = took.map_or(first, |(_, pad)| &now[all & !p.bit(pad)]);
            let worth = took.map_or(first.hp[k], |(side, pad)| self.took(&p, side, pad, 1, k, first));
            let seats = [(a2, p.feet.near[wa2]), (b2, p.feet.near[*wb2])];
            let used = |k: usize| self.late(1, k, self.hot.of(1, k, (b2 * n + a2) * c.m.n_waits() + p.feet.near[wa2]), late[k], seats);
            After { go: *h, often: p.shy(1, (b2 as u16, *wb2 as u8)) * if first.begun[k] { c.clear } else { 1.0 }, ours: FADE * ours_of(&worth), theirs: FADE * theirs_of(&worth), keeps: [0, 1].map(|k| FADE * (worth[5 + k] - used(k))) }
        }).collect())).collect()
    }

    /// Up to which tick the frosts on the board make it worth looking: until one goes off that one of the two is in or a step from without a dash (0: none is).
    fn blast(&self, s: &State, x: usize) -> usize {
        let new = |a: &&Area| self.own > 0 || a.launched_tick < s.tick || a.owner as usize != x;
        let near = |a: &&Area| s.fighters.iter().any(|f| f.cd_dash > 1 && chebyshev(f.pos, a.pos) <= a.radius + 1);
        s.areas().iter().filter(new).filter(near).map(|a| ((a.explodes_tick - s.tick + 1).max(1) as usize).min(self.follow[0])).max().unwrap_or(0)
    }

    /// Who can be where at each tick, with what, and what is on the board.
    fn lay_out(&self, e: &Engine, s: &State, x: usize, icy: Option<Board>, least: usize) -> Pass {
        let c = self.c;
        let kinds = weapons(e);
        let with: [(Waits, i32); 2] = [x, 1 - x].map(|i| waits(s, i, &kinds));
        let mut feet = c.feet_of(e, s, [x, 1 - x]);
        if let (Some(icy), Some(first)) = (icy, feet.slows[1].first_mut()) {
            *first = icy;
        }
        let mut pads = [c.pads(e, s, x, &feet), c.pads(e, s, 1 - x, &feet)];
        pads.iter_mut().for_each(|l| l.retain(|d| d.first <= self.deep));
        let mut near: Vec<(usize, u16)> = pads.iter().flatten().map(|d| (d.first, d.tile)).collect();
        near.sort();
        let mut filled: Vec<u16> = Vec::new();
        near.iter().for_each(|d| if filled.len() < PADS && !filled.contains(&d.1) { filled.push(d.1) });
        pads.iter_mut().for_each(|l| l.retain(|d| filled.contains(&d.tile)));
        // (as many ticks for every weapon used or not, for they are held against each other; longer where one of the two is slowed or stunned)
        let deep = [x, 1 - x].iter().map(|i| wait_of(s, *i)).fold(self.steady.unwrap_or(self.deep), |d, w| d.max(w.held.max(w.step - 1).max(0) as usize));
        let at = |i: usize| (c.m.place(c.m.tile_at(s.fighters[i].pos)), feet.waits.iter().position(|w| *w == wait_of(s, i)).unwrap());
        let ((a, wa), (b, wb)) = (at(x), at(1 - x));
        // (and up to the tick a frost goes off that one of the two is in or a step from without a dash: past the last tick it is taken to walk out with nobody
        // in the way. Not where that would take too long.)
        let blast = self.blast(s, x).max(least).max(deep);
        let mut places = [c.ahead(&feet, 0, a, wa, blast), c.ahead(&feet, 1, b, wb, blast)];
        let ways = |who: usize, t: usize| places[who][t].list.iter().map(|(a, w)| c.moves(&feet, who, t, *a as usize, *w as usize).count()).sum::<usize>();
        let mut sum = 0;
        let deep = (1..blast).take_while(|t| { sum += (ways(0, *t) * ways(1, *t)) << filled.len(); *t < deep || sum <= self.follow[1] }).last().map_or(1, |t| t + 1).max(deep);
        places.iter_mut().for_each(|p| p.truncate(deep + 1));
        let zone = if self.ring.is_none() { c.zone(e, s, x, deep) } else { Vec::new() };
        let settled = self.settled.mix(left(&with, deep));
        let on = self.on_board(&feet, &places, &with);
        let lead = (s.fighters[1 - x].hp - s.fighters[x].hp) as f32 / 30.0;
        let armed = (0..deep).map(|t| self.armed(&with, t as u8, lead)).collect();
        let goes = (0..deep).map(|t| self.goes(e, s, x, &feet, &places, t)).collect();
        let power = if self.settled.running() && pads.iter().flatten().any(|p| p.power) {
            (0..=deep).map(|t| { let [us, them] = left(&with, t); [[us, them], [POWER_TICKS, them], [us, POWER_TICKS]].map(|l| self.settled.mix(l)) }).collect()
        } else {
            Vec::new()
        };
        let bit = |k: usize| filled.iter().position(|t| *t as usize == c.m.place(c.m.tile_at(e.map.pads[k].pos))).map(|k| 1 << k);
        let coming = self.pads.as_ref().map_or(Vec::new(), |t| t.coming(s, deep).into_iter().map(|x| (x, bit(t.pad(x.0)))).collect());
        let lying = self.healths.as_ref().map_or(Vec::new(), |t| t.lying(s, deep).into_iter().map(|x| (x.0, bit(x.1))).collect());
        let missing = self.healths.as_ref().map(|t| t.missing([x, 1 - x].map(|i| s.fighters[i].hp)));
        let visits = self.healths.as_ref().zip(self.ring.as_ref()).and_then(|(t, r)| t.left(e, c, r, s.tick + deep as i32 - 1, &lying, [x, 1 - x].map(|i| s.fighters[i].hp)));
        let frozen = [0, 1].map(|who| self.later_frosts.map_or(Vec::new(), |dash| self.frozen(e, s, x, &feet, who, deep, dash)));
        let hits = self.hits_on_board(e, s, x, deep);
        let caught = (0..deep).map(|t| [0, 1].map(|side| if with[side].0[5] as usize <= t { vec![OnceCell::new(); places[0][t].list.len() * places[1][t].list.len()] } else { Vec::new() })).collect();
        let dashed = e.rules.dash_cooldown - 1;
        let Some(r) = &self.ring else {
            let out = (0..=deep as i32).map(|t| c.zone_out(e, s, x, t)).collect();
            return Pass { frozen, power, places, with, settled, on, armed, goes, pads, filled, coming, lying, missing, visits, hits, zone, late: c.zone_late(e, s, deep), out, ring: None, held: Vec::new(), begins: s.tick, dashed, caught, feet };
        };
        let (n, w) = (c.m.tiles.len(), feet.n());
        let last = s.tick + deep as i32 - 1;
        let (ring, held) = if r.on(last + 1) {
            // (the place at tick t is the one after the turn on tick `s.tick` + t - 1)
            let by_tick = (0..=deep).map(|t| {
                let tick = s.tick + t as i32 - 1;
                (0..n * w).map(|k| if t == 0 { 0.0 } else if t == deep { r.from(tick, k / w, feet.near[k % w]) } else { r.now(tick, k / w) }).collect()
            }).collect::<Vec<Vec<f32>>>();
            (Some(by_tick), (0..=deep as i32).map(|t| (0..n).map(|a| r.held(s.tick + t, a)).collect()).collect())
        } else {
            (None, Vec::new())
        };
        Pass { frozen, power, places, with, settled, on, armed, goes, pads, filled, coming, lying, missing, visits, hits, zone: Vec::new(), late: Vec::new(), out: Vec::new(), ring, held, begins: s.tick, dashed, caught, feet }
    }

    /// What the frosts on the board that go off after tick `deep` take from fighter `who` (0: us) by its tile and wait at that tick, where it leaves as well as it
    /// can with nobody in the way; a `dash` on the way out costs so many hp. Empty: there are none.
    fn frozen(&self, e: &Engine, s: &State, x: usize, feet: &Feet, who: usize, deep: usize, dash: f32) -> Vec<f32> {
        let (c, w, dashed) = (self.c, feet.n(), e.rules.dash_cooldown - 1);
        let all: Vec<_> = c.frosts(e, s, x, usize::MAX).into_iter().filter(|f| f.0 > deep && f.1 == who).collect();
        let last = all.iter().map(|f| f.0).max().unwrap_or(deep);
        let mut now: Vec<f32> = if last == deep { Vec::new() } else { vec![0.0; c.m.tiles.len() * w] };
        for t in (deep + 1..=last).rev() {
            for (_, _, tiles, hp) in all.iter().filter(|f| f.0 == t) {
                tiles.iter().for_each(|a| (0..w).filter(|k| feet.waits[*k].dash != dashed).for_each(|k| now[*a as usize * w + k] += hp.abs()));
            }
            now = (0..now.len()).map(|k| c.moves(feet, who, t - 1, k / w, k % w).map(|(go, wait)| now[c.to[go][k / w] as usize * w + wait] + if kind(go) == 2 { dash } else { 0.0 }).fold(f32::MAX, f32::min)).collect();
        }
        now
    }

    /// The frosts and the shots on the board.
    fn hits_on_board(&self, e: &Engine, s: &State, x: usize, deep: usize) -> Vec<Hit> {
        let (m, n) = (self.c.m, self.c.m.tiles.len());
        let board = |tiles: &mut dyn Iterator<Item = usize>| { let mut b = vec![false; n]; tiles.for_each(|t| b[t] = true); b };
        let mut out: Vec<Hit> = self.c.frosts(e, s, x, deep).into_iter().map(|(t, who, tiles, hp)| Hit { t, who, tiles: board(&mut tiles.iter().map(|t| *t as usize)), hp: hp.abs(), eps: ICY }).collect();
        for shot in s.projectiles() {
            let power = waits(s, shot.owner as usize, &weapons(e)).1;
            let (mut p, mut tiles) = (*shot, Vec::new());
            for t in 1..=deep {
                let on = fly_on(&e.map, &mut p, &mut tiles);
                out.push(Hit { t, who: (shot.owner as usize == x) as usize, tiles: board(&mut tiles.iter().map(|t| m.place(m.tile_at(*t)))), hp: shot.damage as f32 * more(e, power >= t as i32), eps: SEEN });
                if !on {
                    break;
                }
            }
        }
        out
    }

    /// What the places after this turn are worth, by which of the pads (`Pass::filled`, a bit each) are still there: none first, all of them last.
    fn back_to_now(&self, e: &Engine, p: &Pass) -> Vec<Tick> {
        let deep = p.places[0].len() - 1;
        let pay = |t: usize| p.with.map(|w| more(e, w.1 > t as i32));
        let mut then: Vec<Tick> = Vec::new();
        for t in (1..=deep).rev() {
            let mut now: Vec<Tick> = Vec::with_capacity(1 << p.filled.len());
            for there in 0..1usize << p.filled.len() {
                let mut here = if t < deep {
                    let mut here = self.back(p, t, &then, there, pay(t));
                    self.come_first(p, t, &p.on[t - 1], pay(t), self.settled.mean(left(&p.with, t)), &mut here);
                    self.beside(p, t, &mut here);
                    here
                } else if let (Some(end), true) = (now.first(), p.coming.is_empty() && p.lying.is_empty()) {
                    // (nothing taken yet)
                    end.clone()
                } else {
                    let mut end = self.end(p, t, pay(t), there);
                    self.beside(p, t, &mut end);
                    end
                };
                // whoever steps on a pad has it, and from then on that one is gone
                let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
                let wide = theirs.len();
                for (side, pad) in p.pads.iter().enumerate().flat_map(|(k, l)| l.iter().map(move |d| (k, d))).filter(|d| d.1.clock <= t && there & p.bit(d.1) != 0) {
                    let mut take = |k: usize| here.hp[k] = self.took(p, side, pad, t, k, &now[there & !p.bit(pad)]);
                    if side == 0 {
                        ours.iter().enumerate().filter(|x| x.1 .0 == pad.tile).for_each(|(i, _)| (i * wide..(i + 1) * wide).for_each(&mut take));
                    } else {
                        theirs.iter().enumerate().filter(|x| x.1 .0 == pad.tile).for_each(|(j, _)| (0..ours.len()).for_each(|i| take(i * wide + j)));
                    }
                }
                now.push(here);
            }
            then = now;
        }
        then
    }

    /// What pair of places `k` at tick `t` is worth where fighter `side` of the pass (0: us) has just taken a pad: `gone` has it with the pads gone.
    fn took(&self, p: &Pass, side: usize, pad: &Target, t: usize, k: usize, gone: &Tick) -> Worth {
        let mut now = gone.hp[k];
        if let Some(power) = p.power.get(t).filter(|_| pad.power) {
            // (a power-up: what the settled tables make of having it, right there)
            let wide = p.places[1][t].list.len();
            let ((a, wa), (b, wb)) = (p.places[0][t].list[k / wide], p.places[1][t].list[k % wide]);
            let near = |w: u8| p.feet.near[w as usize];
            let [without, with] = [&power[0], &power[1 + side]].map(|mix| self.settled(mix, a as usize, near(wa), b as usize, near(wb)));
            (now[0], now[1]) = (now[0] + with.0 - without.0, now[1] + with.1 - without.1);
        } else {
            now[side] += pad.worth;
        }
        now
    }

    /// The pad a dash `go` from tile `a` that ends on `to` takes on its way at tick `t`, of those that are still `there`. (The one it ends on is counted there.)
    fn over<'p>(&self, p: &'p Pass, there: usize, side: usize, t: usize, a: usize, go: usize, to: usize) -> Option<&'p Target> {
        if there == 0 || kind(go) < 2 {
            return None;
        }
        let at = |t: usize| self.c.m.tile(self.c.m.tiles[t]);
        let (from, far, d) = (at(a), chebyshev(at(a), at(to)), DIR_VEC[go - 9]);
        let on = |pad: &&Target| (1..far).any(|k| at(pad.tile as usize) == [from[0] + d[0] * k, from[1] + d[1] * k]);
        p.pads[side].iter().filter(|x| x.there <= t && there & p.bit(x) != 0).find(on)
    }

    /// The setups that are on at each tick from the first on, by our place and theirs: ours and theirs on us.
    fn on_board(&self, feet: &Feet, places: &[Vec<Places>; 2], with: &[(Waits, i32); 2]) -> Vec<[Vec<f32>; 2]> {
        let c = self.c;
        let (n, w) = (c.m.tiles.len(), feet.n());
        // by what a setup asks of a wait: the waits that will do, a bit each
        let field = |x: &Wait| [x.held, x.step, x.dash];
        let masks: [[[u128; 16]; 3]; 2] = std::array::from_fn(|side| std::array::from_fn(|k| std::array::from_fn(|v| {
            feet.waits.iter().enumerate().filter(|x| if side == 0 { v == 15 || field(x.1)[k] <= v as i32 } else { field(x.1)[k].min(15) >= v as i32 }).map(|x| 1u128 << x.0).sum()
        })));
        // by tile: the waits a fighter can have there
        let tiles = |p: &Places| -> Vec<(usize, u128)> {
            let all = (0..n).map(|a| (a, (0..w).filter(|x| p.at[a * w + x] != NONE).map(|x| 1u128 << x).sum::<u128>()));
            all.filter(|x| x.1 != 0).collect()
        };
        let bits = |mut b: u128| std::iter::from_fn(move || (b != 0).then(|| { let k = b.trailing_zeros() as usize; b &= b - 1; k }));
        (1..places[0].len()).map(|t| {
            let (ours, theirs) = (&places[0][t], &places[1][t]);
            let wide = theirs.list.len();
            let (rows, cols) = (tiles(ours), tiles(theirs));
            let run = |x: &(Waits, i32)| { let mut y = x.0; y[..3].fill(0); (3..6).for_each(|k| y[k] = y[k].saturating_sub(t as u8)); (y, (x.1 - t as i32).max(0)) };
            // (what the feet of either wait for is asked by the masks, so here they will do for any setup)
            let open = |(x, p): (Waits, i32)| { let mut y = x; y[..3].fill(15); (y, p) };
            let with = [run(&with[0]), run(&with[1])];
            [0, 1].map(|side| {
                let mut out = vec![0.0f32; ours.list.len() * wide];
                let ask = query(&with[side], &open(with[1 - side]));
                for (a, here) in &rows {
                    for (b, there) in &cols {
                        let pair = c.pairs[if side == 0 { a * n + b } else { b * n + a }];
                        if pair == u32::MAX {
                            continue;
                        }
                        for place in c.pack.of_pair(pair as usize).filter(|k| c.pack.fits(*k, ask)) {
                            let [seeker, other] = c.pack.asks_of_feet(place);
                            let of = |side: usize, f: [u8; 3]| masks[side][0][f[0] as usize] & masks[side][1][f[1] as usize] & masks[side][2][f[2] as usize];
                            let (seeker, other) = (of(0, seeker), of(1, other));
                            let (us, them) = if side == 0 { (here & seeker, there & other) } else { (here & other, there & seeker) };
                            if us == 0 || them == 0 {
                                continue;
                            }
                            let net = c.pack.at(place).net;
                            for i in bits(us) {
                                let row = ours.at[a * w + i] as usize * wide;
                                for j in bits(them) {
                                    // (the ones that win more come first)
                                    let hp = &mut out[row + theirs.at[b * w + j] as usize];
                                    if *hp == 0.0 {
                                        *hp = net;
                                    }
                                }
                            }
                        }
                    }
                }
                out
            })
        }).collect()
    }

    /// What the weapons that are ready `t` ticks from now, the power-ups and the hp (`lead`: how much more the other has) make of the odds of the
    /// other's moves, beside those with every weapon ready and none of the rest: by kind of move and class.
    fn armed(&self, with: &[(Waits, i32); 2], t: u8, lead: f32) -> [Vec<f32>; 3] {
        let v = &self.c.habits;
        // (its own weapons first, then ours; one that is ready a tick later counts as ready)
        let off: Vec<usize> = (0..6).filter(|f| with[if *f < 3 { 1 } else { 0 }].0[3 + f % 3].saturating_sub(t) > 1).collect();
        let power: Vec<usize> = [1, 0].iter().enumerate().filter(|x| with[*x.1].1 > t as i32).map(|x| 6 + x.0).collect();
        std::array::from_fn(|kind| (0..CLASSES).map(|class| {
            let (bucket, closer, near, sees) = (class / 28, class / 4 % 7, class / 2 % 2 == 1, class % 2 == 1);
            let closer = closer as f32 - 3.0;
            let sort = if kind == 0 { 0 } else { 1 + 3 * (kind - 1) + (1.0 + if closer == 0.0 { 0.0 } else { -closer.signum() }) as usize };
            let is = |x: bool| x as u8 as f32;
            let of = |f: usize| v[ARMED + (f * FAR + bucket) * KINDS + sort] + match f {
                0 => v[FEET + 14] * is(sees),
                1 => v[FEET + 10] * is(near) + v[FEET + 12] * closer,
                3 => v[FEET + 15] * is(sees),
                4 => v[FEET + 11] * is(near) + v[FEET + 13] * closer,
                6 => v[FEET + 16] * closer,
                7 => v[FEET + 17] * closer,
                _ => 0.0,
            };
            (power.iter().map(|f| of(*f)).sum::<f32>() - off.iter().map(|f| of(*f)).sum::<f32>() + v[FEET + 18] * lead.clamp(-2.0, 2.0) * closer).exp()
        }).collect())
    }

    /// The other's moves at tick `t` (0: this turn).
    fn goes(&self, e: &Engine, s: &State, x: usize, feet: &Feet, places: &[Vec<Places>; 2], t: usize) -> Goes {
        let c = self.c;
        let (theirs, theirs2) = (&places[1][t], &places[1][t + 1]);
        let mut out = Goes { from: vec![0], go: Vec::new(), to: Vec::new(), wait: Vec::new(), pull: Vec::new() };
        let f = &s.fighters[1 - x];
        let missing = (e.rules.max_hp - f.hp) as f32 / e.rules.max_hp as f32;
        let pads: Vec<(usize, P, f32)> = e.map.pads.iter().enumerate().filter(|(k, _)| Facts::pad_clock(s, *k).saturating_sub(t) < 20).map(|(_, d)| if d.kind == PadKind::Power { (0, d.pos, 1.0) } else { (1, d.pos, missing) }).collect();
        let nearest = |kind: usize, at: (u16, usize)| pads.iter().filter(|p| p.0 == kind).map(|p| c.facts.turns_to(at, p.1) as f32).fold(f32::MAX, f32::min);
        for (b, wb) in &theirs.list {
            let (b, wb) = (*b as usize, *wb as usize);
            let was = [0, 1].map(|k| if pads.is_empty() { f32::MAX } else { nearest(k, (c.m.tiles[b], feet.near[wb])) });
            for (g, wb2) in c.moves(feet, 1, t, b, wb) {
                let to = c.to[g][b] as usize;
                let mut pull = 0.0;
                for k in (0..2).filter(|k| was[*k] < 99.0) {
                    let by = pads.iter().find(|p| p.0 == k).map_or(0.0, |p| p.2);
                    pull += c.habits[FEET + k] * by * (was[k] - 1.0 - nearest(k, (c.m.tiles[to], feet.near[wb2]))).clamp(-4.0, 4.0);
                    if pads.iter().any(|p| p.0 == k && p.1 == c.m.tile(c.m.tiles[to])) {
                        pull += c.habits[FEET + 2 + k] * by;
                    }
                }
                out.go.push(g as u8);
                out.to.push(theirs2.at[to * feet.n() + wb2]);
                out.wait.push(wb2 as u8);
                out.pull.push(if pull == 0.0 { 1.0 } else { pull.exp() });
            }
            out.from.push(out.go.len() as u32);
        }
        out
    }

    /// What we and they get in a position with every weapon ready: our tile and wait, theirs.
    pub fn settled(&self, mix: &Mix, a: usize, wa: usize, b: usize, wb: usize) -> (f32, f32) {
        self.settled.at(self.c.number((a, wa), (b, wb)), mix)
    }

    /// The settled table at the last tick gone through, with what the power pads add that nobody has taken by then (`there`: of those in reach).
    fn end(&self, p: &Pass, t: usize, pay: [f32; 2], there: usize) -> Tick {
        let c = self.c;
        let coming: Vec<Coming> = p.coming.iter().filter(|x| x.1.is_none_or(|bit| there & bit != 0)).map(|x| x.0).collect();
        let lying: Vec<usize> = p.lying.iter().filter(|x| x.1.is_none_or(|bit| there & bit != 0)).map(|x| x.0).collect();
        let late = [0, 1].map(|side| [0, 1, 2].map(|i| (p.with[side].0[3 + i] as usize).saturating_sub(t)));
        let then = self.then(p.begins + t as i32, &p.settled, coming, lying, p.missing.as_ref(), p.visits.as_ref(), pay);
        let mut out = Tick::default();
        for (a, wa) in &p.places[0][t].list {
            for (b, wb) in &p.places[1][t].list {
                let seats = [(*a as usize, p.feet.near[*wa as usize]), (*b as usize, p.feet.near[*wb as usize])];
                let k = c.number(seats[0], seats[1]);
                let mut here = self.there(&then, k, seats, late);
                here[0] += p.late.get(*b as usize).copied().unwrap_or(0.0);
                let frozen = [(a, wa), (b, wb)].map(|(tile, wait)| *tile as usize * p.feet.n() + *wait as usize);
                here[1] += p.frozen[0].get(frozen[0]).copied().unwrap_or(0.0);
                here[0] += p.frozen[1].get(frozen[1]).copied().unwrap_or(0.0);
                out.hp.push(here);
                out.begun.push(self.settled.begins(k, &p.settled));
            }
        }
        out
    }

    /// What holds for every place the two can be at when tick `begins` begins, for `there`.
    pub(super) fn then<'p>(&'p self, begins: i32, settled: &'p Mix, coming: Vec<Coming>, lying: Vec<usize>, missing: Option<&'p Missing>, visits: Option<&'p [Vec<f32>; 2]>, pay: [f32; 2]) -> Then<'p> {
        let closing = self.closing.as_ref().filter(|x| x.on(begins)).map(|x| (x, self.settled.mix([0, 0])));
        Then { begins, settled, closing, coming, lying, missing, visits, pay }
    }

    /// What the settled tables say of a position (`k`: its number, `seats`: our place and wait, theirs), without what the zone takes: what we get and they, and what the
    /// weapons change in it that load for `late` ticks more, ours and theirs.
    pub(super) fn there(&self, p: &Then, k: usize, seats: [(usize, usize); 2], late: [[usize; 3]; 2]) -> [f32; 8] {
        let (c, [(a, wa), (b, wb)]) = (self.c, seats);
        let (mut g, mut l) = self.settled.at(k, p.settled);
        if let Some((closing, plain)) = &p.closing {
            if let (Some(ours), Some(theirs)) = (closing.at(c, p.begins, seats[0], seats[1]), closing.at(c, p.begins, seats[1], seats[0])) {
                // (what a power-up changes comes on top; what the zone takes after this tick is in these tables, and whoever asks adds it to every place)
                let plain = self.settled.at(k, plain);
                let zone = seats.map(|x| self.ring.as_ref().map_or(0.0, |r| r.after(p.begins - 1, x.0, x.1)));
                (g, l) = ((ours + g - plain.0).max(0.0) - zone[1], (theirs + l - plain.1).max(0.0) - zone[0]);
            }
        }
        if let (Some(pads), false) = (&self.pads, p.coming.is_empty()) {
            let more = pads.at(&p.coming, k, seats[0], seats[1]);
            (g, l) = (g + more[0], l + more[1]);
        }
        if let (Some(healths), Some(missing), false) = (&self.healths, p.missing, p.lying.is_empty()) {
            let more = healths.at(&p.lying, missing, |side| if side == 0 { k } else { c.number(seats[1], seats[0]) }, seats);
            let left = p.visits.map_or([1.0; 2], |x| [x[0][a], x[1][b]]);
            (g, l) = (g + left[0] * more[0], l + left[1] * more[1]);
        }
        let mut here = [g, l, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        if self.steady.is_none() {
            let (n, w) = (c.m.tiles.len(), c.m.n_waits());
            let places = [(a * n + b) * w + wb, (b * n + a) * w + wa];
            for (side, i) in (0..2).flat_map(|s| (0..3).map(move |i| (s, i))) {
                here[2 + 3 * side + i] = p.pay[side] * self.late(side, i, self.hot.of(side, i, places[side]), late[side][i], seats);
            }
        }
        here
    }

    /// What the settled table says of the position as it is, for us and for them, and what our gun, push and frost and theirs change in it by how long they load.
    pub fn parts(&self, e: &Engine, s: &State, x: usize) -> [[f32; 4]; 2] {
        self.parts_by(e, s, x, &near_waits(self.c.m))
    }

    /// The same, `near`: `near_waits`.
    pub(crate) fn parts_by(&self, e: &Engine, s: &State, x: usize, near: &[u8]) -> [[f32; 4]; 2] {
        let c = self.c;
        let guns = weapons(e);
        let with = [x, 1 - x].map(|i| waits(s, i, &guns));
        let seats = [x, 1 - x].map(|i| near_place(c.m, near, s.fighters[i].pos, wait_of(s, i))).map(|(a, w)| (a as usize, w));
        let (n, w) = (c.m.tiles.len(), c.m.n_waits());
        let (g, l) = self.settled.at(c.number((seats[0].0, seats[0].1 as _), (seats[1].0, seats[1].1 as _)), &self.settled.mix(left(&with, 0)));
        let seats = seats.map(|(a, w)| (a, w as usize));
        let ((a, wa), (b, wb)) = (seats[0], seats[1]);
        let places = [(a * n + b) * w + wb, (b * n + a) * w + wa];
        [(0, g), (1, l)].map(|(side, table)| {
            let late = |i: usize| more(e, with[side].1 > 0) * self.late(side, i, self.hot.of(side, i, places[side]), with[side].0[3 + i] as usize, seats);
            [table, late(0), late(1), late(2)]
        })
    }

    /// What weapon `i` (gun, push, frost) being ready only in `late` ticks from the last tick gone through makes of what the settled table says there: the
    /// table has its hits as they come on average, ready or not, and its setups as with every weapon ready. For a push there are tables of it (`Cooling`), by
    /// the `seats`: our tile and wait, theirs.
    fn late(&self, side: usize, i: usize, x: Ready, late: usize, seats: [(usize, usize); 2]) -> f32 {
        if let (Some(push), 1) = (&self.cooling, i) {
            return push.at(late, self.c.number(seats[side], seats[1 - side]));
        }
        let share = self.hot.share(i, x.used);
        let usual = (1.0 - share) * self.hot.loads[i] as f32 / 2.0;
        x.hp * share * (usual - late as f32) - SETUPS_WITH[i] * late as f32
    }

    /// How far a frost has to be thrown from the one tile to the other, if it can be.
    fn throws(&self, a: usize, b: usize) -> Option<i32> {
        let (m, n) = (self.c.m, self.c.m.tiles.len());
        let far = chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[b]));
        (self.kept.class[a * n + b] & 1 != 0 && far <= FROST_FAR).then_some(far)
    }

    /// What a frost thrown now brings fighter `side` (0: us) on one that can't leave: the places of the thrower and the other, what their feet wait for, and all
    /// their waits `t` ticks ago.
    fn caught(&self, side: usize, at: [usize; 2], feet: [Wait; 2], with: [Waits; 2], t: u8) -> f32 {
        let Some(apart) = self.throws(at[0], at[1]).filter(|_| self.caught[side] > 0.0) else { return 0.0 };
        let arms = with.map(|w| [w[3], w[4], w[5]].map(|x| x.saturating_sub(t)));
        self.caught[side] * match &self.icy {
            Some(icy) => {
                let m = self.c.m;
                let [a, b] = at.map(|i| m.tile(m.tiles[i]));
                icy.adds(Waiting { feet: feet[0], arms: arms[0] }, Waiting { feet: feet[1], arms: arms[1] }, at[1], [a[0] - b[0], a[1] - b[1]])
            }
            None => caught(feet[1], apart, arms[0][1] as usize),
        }
    }

    /// How often the other takes the answer that is worst for us at tick `t`.
    fn guard_at(&self, t: usize) -> f32 {
        if t < self.plan { self.guard } else { 0.0 }
    }

    /// How often who plays by habit makes each of its moves where fighter `x` of `s` stands.
    pub fn usual(&self, e: &Engine, s: &State, x: usize) -> [f32; GOS] {
        let (c, y) = (self.c, 1 - x);
        let feet = c.feet_of(e, s, [x, y]);
        let at = |i: usize| c.m.place(c.m.tile_at(s.fighters[i].pos));
        let can = feet.waits.iter().position(|w| *w == wait_of(s, x)).map_or(0, |w| feet.can[w]);
        std::array::from_fn(|go| self.odds[(wait_of(s, y).dash == 0) as usize].of(at(y), can as usize, go)[at(x)])
    }

    /// Whose setup is first, and what the weapons bring at a tick.
    fn come_first(&self, p: &Pass, t: usize, on: &[Vec<f32>; 2], pay: [f32; 2], mean: [f32; 2], now: &mut Tick) {
        let c = self.c;
        let (n, w, deep) = (c.m.tiles.len(), c.m.n_waits(), p.places[0].len() - 1);
        let ready = p.with.map(|w| [0, 1, 2].map(|i| w.0[3 + i] as usize <= t));
        let guard = self.guard_at(t);
        let power = p.with.map(|w| w.1 > t as i32);
        let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
        for (i, (a, wa0)) in ours.iter().enumerate() {
            let (a, wa) = (*a as usize, p.feet.near[*wa0 as usize]);
            // (a setup doesn't stop the zone)
            let held = |place: usize| p.held.get(t).map_or(0.0, |x| x[place]);
            let out = p.out.get(t).and_then(|x| x.get(a)).copied().unwrap_or_else(|| held(a));
            for (j, (b, wb)) in theirs.iter().enumerate() {
                let feet = [*wa0, *wb].map(|w| p.feet.waits[w as usize]);
                let (b, wb, k) = (*b as usize, p.feet.near[*wb as usize], i * theirs.len() + j);
                let (back, here) = (held(b), &mut now.hp[k]);
                let ([g, l], played) = first([on[0][k], on[1][k]], [ours_of(here) - back, theirs_of(here) - out], mean, &self.paid, self.started([a, b], feet, power));
                now.begun[k] = played == First::Ours;
                if played != First::None {
                    *here = [g + back, l + out, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                    continue;
                }
                for (side, place) in [(a * n + b) * w + wb, (b * n + a) * w + wa].into_iter().enumerate() {
                    if self.steady.is_some() {
                        here[side] += pay[side] * self.hot.mean(side, place);
                        continue;
                    }
                    // (their gun and push are in `back` where what they take from each move is known)
                    for i in (0..3).filter(|i| ready[side][*i] && (side == 0 || *i == 2 || !self.strikes_ahead || self.struck.is_none())) {
                        let (x, still) = (self.hot.of(side, i, place), &mut here[2 + 3 * side + i]);
                        let late = (t + self.hot.loads[i] as usize).saturating_sub(deep);
                        let late = self.late(side, i, x, late, [(a, wa), (b, wb)]);
                        let other = 1 - side;
                        let caught = if i == 2 { *p.caught[t][side][k].get_or_init(|| self.caught(side, [[a, b][side], [a, b][other]], [feet[side], feet[other]], [p.with[side].0, p.with[other].0], t as u8)) } else { 0.0 };
                        let shot = x.shot().max(caught);
                        let habit = pay[side] * x.used * (shot + late) + (1.0 - x.used) * *still;
                        // (a best answer of theirs can be to use it)
                        *still = if side == 0 && shot == x.shot() { habit } else { (1.0 - guard) * habit + guard * still.max(pay[side] * (shot + late)) };
                    }
                }
            }
        }
    }

    /// What hits whoever stands there at tick `t`: shots, frost, the zone.
    fn beside(&self, p: &Pass, t: usize, now: &mut Tick) {
        let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
        let wide = theirs.len();
        let ring = |(a, w): &(u16, u8)| p.ring.as_ref().map_or(0.0, |r| r[t][*a as usize * p.feet.n() + *w as usize]);
        let zone = |a: &(u16, u8)| p.zone.get(t - 1).map_or_else(|| ring(a), |z| z[(p.feet.can[a.1 as usize] & 1 == 0) as usize][a.0 as usize]);
        let cost: Vec<f32> = ours.iter().map(|a| zone(a) + p.hit(0, t, *a).map(|h| h.hp).sum::<f32>()).collect();
        cost.iter().enumerate().filter(|c| *c.1 != 0.0).for_each(|(i, c)| now.hp[i * wide..][..wide].iter_mut().for_each(|x| x[1] += c));
        let gain: Vec<f32> = theirs.iter().map(|b| ring(b) + p.hit(1, t, *b).map(|h| h.hp).sum::<f32>()).collect();
        gain.iter().enumerate().filter(|c| *c.1 != 0.0).for_each(|(j, c)| (0..ours.len()).for_each(|i| now.hp[i * wide + j][0] += c));
    }

    /// One tick back, from what the places at tick `t` + 1 are worth to those at `t`, by which pads are there then; for the
    /// pads that are still `there` now.
    fn back(&self, p: &Pass, t: usize, then: &[Tick], there: usize, pay: [f32; 2]) -> Tick {
        let (all, then) = (then, &then[there]);
        let (c, kept) = (self.c, &self.kept);
        let (n, w, f, goes) = (c.m.tiles.len(), p.feet.n(), &p.feet, &p.goes[t]);
        let [ours, theirs, ours2, theirs2] = [&p.places[0][t], &p.places[1][t], &p.places[0][t + 1], &p.places[1][t + 1]];
        let (wide, wide2) = (theirs.list.len(), theirs2.list.len());
        let into: Vec<f32> = theirs2.list.iter().map(|b| p.shy(t + 1, *b)).collect();
        // by place of ours and theirs a tick later: its worth by how often they go there; how often, and what it is worth to us
        let lead = |k: usize, x: &Worth, then: &Tick| -> (Worth, [f32; 2]) {
            let q = if then.begun[k] { c.clear * into[k % wide2] } else { into[k % wide2] };
            (x.map(|x| q * x), [q, ours_of(x) - theirs_of(x)])
        };
        let leads: Vec<(Worth, [f32; 2])> = then.hp.iter().enumerate().map(|(k, x)| lead(k, x, then)).collect();
        // (a dash over a pad leads to the place with that pad gone, and to what the pad is worth: the same as `leads`, by pad, worked out where it is first asked for)
        let gone: [Vec<OnceCell<Vec<(Worth, [f32; 2])>>>; 2] = [0, 1].map(|side| p.pads[side].iter().map(|_| OnceCell::new()).collect());
        let over = |side: usize, a: usize, go: usize, to: usize| self.over(p, there, side, t, a, go, to).map(|pad| {
            let gone = &gone[side][p.pads[side].iter().position(|x| x.tile == pad.tile).unwrap()];
            &gone.get_or_init(|| { let gone = &all[there & !p.bit(pad)]; (0..then.hp.len()).map(|k| lead(k, &self.took(p, side, pad, t + 1, k, gone), gone)).collect() })[..]
        });
        // by each of their moves as they are in `goes`: what the places are worth with the pad gone that it takes on its way
        let mut theirs_over: Vec<Option<&[(Worth, [f32; 2])]>> = Vec::new();
        if there != 0 {
            for (j, (b, _)) in theirs.list.iter().enumerate() {
                theirs_over.extend((goes.from[j]..goes.from[j + 1]).map(|k| { let g = goes.go[k as usize] as usize; over(1, *b as usize, g, c.to[g][*b as usize] as usize) }));
            }
        }
        let takes: Vec<bool> = (0..wide).map(|j| there != 0 && theirs_over[goes.from[j] as usize..goes.from[j + 1] as usize].iter().any(Option::is_some)).collect();
        // by place of ours a tick later and place of theirs now: where their move leads that leaves us least
        let least: Vec<u32> = leads.chunks(wide2).flat_map(|row| goes.from.windows(2).map(|k| {
            let (mut worst, mut at) = (f32::MAX, 0);
            for k2 in &goes.to[k[0] as usize..k[1] as usize] {
                let worth = row[*k2 as usize].1[1];
                if worth < worst {
                    (worst, at) = (worth, *k2 as u32);
                }
            }
            at
        })).collect();
        let guard = self.guard_at(t);
        let keep = 1.0 - guard;
        let ready = [0, 1].map(|k| p.with[1].0[3 + k] as usize <= t);
        let (w0, deep) = (c.m.n_waits(), p.places[0].len() - 1);
        let late = [0, 1].map(|k| (t + self.hot.loads[k] as usize).saturating_sub(deep));
        let size = ours.list.len() * wide;
        let mut out = Tick { hp: vec![[0.0; 8]; size], begun: vec![false; size] };
        // the odds of all their moves with us on one tile, our dash ready or not
        let mut odds: Vec<f32> = vec![0.0; goes.go.len()];
        let mut of = (usize::MAX, false);
        // (all of our places on a tile one after another)
        let mut order: Vec<usize> = (0..ours.list.len()).collect();
        let dash = |i: usize| f.waits[ours.list[i].1 as usize].dash == 0;
        order.sort_by_key(|i| (ours.list[*i].0, dash(*i)));
        let mut one: Vec<Worth> = vec![[0.0; 8]; wide];
        let [bend, pull] = self.answer;
        let mut answers: Vec<f32> = vec![0.0; goes.go.len()];
        for i in order {
            let (a, wa) = (ours.list[i].0 as usize, ours.list[i].1 as usize);
            if of != (a, dash(i)) {
                of = (a, dash(i));
                for (j, (b, wb)) in theirs.list.iter().enumerate() {
                    let (b, can) = (*b as usize, f.can[*wb as usize]);
                    for k in goes.from[j] as usize..goes.from[j + 1] as usize {
                        let g = goes.go[k] as usize;
                        odds[k] = if can == 0 { 1.0 } else { self.odds[dash(i) as usize].of(a, can, g)[b] * p.armed[t][kind(g)][kept.class[(g * n + a) * n + b] as usize] * goes.pull[k] };
                        if pull != 0.0 {
                            odds[k] = odds[k].powf(bend);
                        }
                    }
                }
            }
            // the places of theirs where one can get in the other's way, and which of our moves that matters for
            let near: Vec<(usize, u32, &Cell)> = theirs.list.iter().enumerate().filter_map(|(j, (b, wb))| {
                let k = kept.near[a * n + *b as usize];
                let clash = if k == NONE { 0 } else { kept.clash[a][k as usize][f.can[*wb as usize]] };
                (clash != 0).then(|| (j, clash, &*c.near[a][k as usize].1))
            }).collect();
            // their gun and push, where they are ready
            let arms: Vec<[Option<Arm>; 2]> = self.struck.as_ref().filter(|_| self.strikes_ahead).map_or(Vec::new(), |struck| theirs.list.iter().map(|(b, wb)| {
                let (here, place) = (struck.of_places((a, f.can[wa] as usize), (*b as usize, f.can[*wb as usize] as usize)), (*b as usize * n + a) * w0 + f.near[wa]);
                [0, 1].map(|k| (ready[k] && self.steady.is_none()).then(|| {
                    let x = self.hot.of(1, k, place);
                    let used = here.filter(|_| k == 1 && self.taken > 1).map_or(x.used, |h| x.used.max(taken(h.1[k])));
                    Arm { used, later: pay[1] * (x.shot() - here.map_or(0.0, |h| h.1[k])).max(0.0), late: pay[1] * self.late(1, k, x, late[k], [(a, f.near[wa]), (*b as usize, f.near[*wb as usize])]), hits: here.map(|h| &h.0[k]) }
                }))
            }).collect());
            let hp = &mut out.hp[i * wide..][..wide];
            let mut best = vec![f32::MIN; wide];
            // (how often we make a move, as the other sees us)
            let usual = |go: usize, j: usize| {
                let (b, wb) = theirs.list[j];
                let q = if f.can[wa] == 0 { 1.0 } else { self.odds[(f.waits[wb as usize].dash == 0) as usize].of(b as usize, f.can[wa] as usize, go)[a] };
                if pull != 0.0 { q.powf(bend) } else { q }
            };
            // (what our move over a pad leads to)
            let ways: Vec<(usize, usize, usize, bool, &[(Worth, [f32; 2])])> = c.moves(f, 0, t, a, wa).map(|(go, wa2)| {
                let at2 = ours2.at[c.to[go][a] as usize * w + wa2] as usize;
                let mine = over(0, a, go, c.to[go][a] as usize);
                (go, wa2, at2, mine.is_some(), &mine.unwrap_or(&leads)[at2 * wide2..][..wide2])
            }).collect();
            let shares: Vec<f32> = if pull != 0.0 || t >= self.plan { ways.iter().flat_map(|x| (0..wide).map(|j| usual(x.0, j)).collect::<Vec<_>>()).collect() } else { Vec::new() };
            let odds = if pull != 0.0 {
                // each of their moves by what it brings them against our usual ones
                answers.iter_mut().for_each(|x| *x = 0.0);
                for ((_, _, at2, over_pad, leads2), shares) in ways.iter().zip(shares.chunks(wide)) {
                    let row2 = at2 * wide2;
                    for (j, share) in shares.iter().enumerate() {
                        for k in goes.from[j] as usize..goes.from[j + 1] as usize {
                            let to = goes.to[k] as usize;
                            let lead = theirs_over.get(k).copied().flatten().filter(|_| !over_pad).map_or(leads2[to].1[1], |gone| gone[row2 + to].1[1]);
                            answers[k] -= share * lead;
                        }
                    }
                }
                for j in 0..wide {
                    let all: f32 = (0..ways.len()).map(|i| shares[i * wide + j]).sum();
                    let k = goes.from[j] as usize..goes.from[j + 1] as usize;
                    let most = answers[k.clone()].iter().copied().fold(f32::MIN, f32::max);
                    answers[k.clone()].iter_mut().zip(&odds[k]).for_each(|(x, odds)| *x = odds * (pull * (*x - most) / all.max(1e-9)).exp());
                }
                &answers
            } else {
                &odds
            };
            let mut all = vec![0.0f32; wide];
            // what our first move is worth, which the others are held against
            let mut first = vec![0.0f32; wide];
            for (i, (go, wa2, at2, over_pad, leads2)) in ways.iter().enumerate() {
                let (go, wa2, at2, row2) = (*go, *wa2, *at2, at2 * wide2);
                for (j, one) in one.iter_mut().enumerate().filter(|_| !over_pad) {
                    let (mut sum, mut all): (Worth, _) = ([0.0; 8], 0.0f32);
                    let (from, to) = (goes.from[j] as usize, goes.from[j + 1] as usize);
                    for (k2, odds) in goes.to[from..to].iter().zip(&odds[from..to]) {
                        let (x, [q, _]) = &leads2[*k2 as usize];
                        (0..8).for_each(|m| sum[m] += odds * x[m]);
                        all += odds * q;
                    }
                    let (x, [q, _]) = &leads2[least[at2 * wide + j] as usize];
                    let (by, less) = (keep / all.max(1e-9), guard / q);
                    *one = std::array::from_fn(|m| by * sum[m] + less * x[m]);
                }
                // one by one: where the two can get in each other's way, and where they can dash over a pad
                let mut by_hand = |j: usize, lead: &dyn Fn(usize) -> (Worth, [f32; 2])| {
                    let (mut sum, mut all, mut worst): (Worth, _, _) = ([0.0; 8], 0.0f32, (f32::MAX, [0.0; 8]));
                    for k in goes.from[j] as usize..goes.from[j + 1] as usize {
                        let (x, [q, worth]) = lead(k);
                        (0..8).for_each(|m| sum[m] += odds[k] * x[m]);
                        all += odds[k] * q;
                        if worth < worst.0 {
                            worst = (worth, x.map(|x| x / q));
                        }
                    }
                    one[j] = std::array::from_fn(|m| keep / all.max(1e-9) * sum[m] + guard * worst.1[m]);
                };
                if *over_pad {
                    (0..wide).for_each(|j| by_hand(j, &|k| leads2[goes.to[k] as usize]));
                } else {
                    (0..wide).filter(|j| takes[*j]).for_each(|j| by_hand(j, &|k| theirs_over[k].map_or(leads2[goes.to[k] as usize], |gone| gone[row2 + goes.to[k] as usize])));
                }
                for (j, _, cell) in near.iter().filter(|x| x.1 >> go & 1 != 0) {
                    by_hand(*j, &|k| {
                        let (a2, b2) = cell[go][goes.go[k] as usize];
                        let to = ours2.at[a2 as usize * w + wa2] as usize * wide2 + theirs2.at[b2 as usize * w + goes.wait[k] as usize] as usize;
                        over(0, a, go, a2 as usize).or_else(|| over(1, theirs.list[*j].0 as usize, goes.go[k] as usize, b2 as usize)).map_or(leads[to], |gone| gone[to])
                    });
                }
                one.iter_mut().flatten().for_each(|x| *x *= FADE);
                for (one, arms) in one.iter_mut().zip(&arms) {
                    for (still, arm) in one[5..].iter_mut().zip(arms).filter_map(|(x, arm)| Some((x, arm.as_ref()?))) {
                        let [usual, worst] = arm.hits.map_or([0.0; 2], |h| h[go].map(|x| pay[1] * x as f32));
                        let habit = arm.used * (usual + arm.later + arm.late) + (1.0 - arm.used) * *still;
                        *still = keep * habit + guard * still.max(worst.max(arm.later) + arm.late);
                    }
                }
                if t >= self.plan {
                    for (j, x) in one.iter().enumerate() {
                        let worth = ours_of(x) - theirs_of(x);
                        if i == 0 {
                            first[j] = worth;
                        }
                        let q = shares[i * wide + j] * (pull * (worth - first[j])).clamp(-60.0, 60.0).exp();
                        all[j] += q;
                        (0..8).for_each(|m| hp[j][m] += q * x[m]);
                    }
                    continue;
                }
                for (j, x) in one.iter().enumerate() {
                    let worth = ours_of(x) - theirs_of(x);
                    if worth > best[j] {
                        (best[j], hp[j]) = (worth, *x);
                    }
                }
            }
            if t >= self.plan {
                hp.iter_mut().zip(&all).for_each(|(x, all)| x.iter_mut().for_each(|x| *x /= all.max(1e-9)));
            }
            (0..w).filter(|wb| theirs.at[a * w + wb] != NONE).for_each(|wb| hp[theirs.at[a * w + wb] as usize] = [0.0; 8]);
        }
        out
    }
}

impl Pass {
    /// The bit of a pad where the pads that are there are a set.
    fn bit(&self, pad: &Target) -> usize {
        1 << self.filled.iter().position(|t| *t == pad.tile).unwrap()
    }

    /// What hits fighter `who` (0: us) in a place at tick `t`. Nothing hits a fighter in the turn it dashes.
    fn hit(&self, who: usize, t: usize, (tile, wait): (u16, u8)) -> impl Iterator<Item = &Hit> {
        let dashed = self.feet.waits[wait as usize].dash == self.dashed;
        self.hits.iter().filter(move |h| !dashed && h.t == t && h.who == who && h.tiles[tile as usize])
    }

    /// How often a move of the other's that ends in a place at tick `t` is made, by what hits there then.
    fn shy(&self, t: usize, place: (u16, u8)) -> f32 {
        self.hit(1, t, place).map(|h| h.eps).product()
    }
}

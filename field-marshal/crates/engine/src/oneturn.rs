//! The one pass on the board: from what is there now, with the real waits of both, to the settled tables (`onepass`).
//! It is gone through once for each of our own weapons that is ready, with that weapon used, and once with none.

use super::hot::Ready;
use super::settled::Mix;
use super::{answered, first, more, First, OnePass, SEEN};
use crate::crossing::{kind, Cell, Crossing, Feet, Places, Target, FADE, NONE};
use crate::geom::{chebyshev, DIR_VEC, P};
use crate::habits::{ARMED, FAR, FEET, KINDS};
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{parallel, turn_of, wait_of, Board, Wait, GOS};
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
/// How far away a push can still matter in the turn it is made, in tiles: a dash and the push itself.
const PUSH_NEAR: i32 = 6;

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
    pads: [Vec<Target>; 2],
    /// by tick: how the settled tables are read with the power-ups as they are, with one just taken by us, by them
    power: Vec<[Mix; 3]>,
    hits: Vec<Hit>,
    /// what the zone takes from us (`Crossing::zone`)
    zone: Vec<[Vec<f32>; 2]>,
    /// what the dash waits right after one
    dashed: i32,
}

/// What a pair of places is worth, in hp: what we get and what they get by setups, pads, what is on the board and the settled tables, then what our
/// gun, push and frost still bring that have not been used by then, and theirs.
type Worth = [f32; 8];

fn ours_of(x: &Worth) -> f32 {
    x[0] + x[2] + x[3] + x[4]
}
fn theirs_of(x: &Worth) -> f32 {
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

impl OnePass<'_> {
    /// Every way to play this turn for fighter `x` of `s`. `replies`: the odds of the other's moves of this very turn.
    pub fn ways(&self, e: &Engine, s: &State, x: usize, replies: &[(usize, f32)], threads: usize) -> Vec<Way> {
        let kinds = weapons(e);
        let us = waits(s, x, &kinds).0;
        let mut runs: Vec<(Option<usize>, State, Option<P>)> = vec![(None, *s, None)];
        for (k, attack) in kinds.into_iter().enumerate().filter(|k| us[0] == 0 && us[3 + k.0] == 0) {
            let mut n = *s;
            n.fighters[x].cd_attack[attack] = e.rules.attacks[attack].cooldown;
            let aim = if k == 2 {
                let Some(aim) = self.throw(e, &mut n, x, attack, replies) else { continue };
                Some(aim)
            } else {
                None
            };
            runs.push((Some(attack), n, aim));
        }
        let one = |r: &(Option<usize>, State, Option<P>)| self.run(e, s, r, x, replies);
        if threads > 1 { std::thread::scope(|sc| runs.iter().map(|r| sc.spawn(move || one(r))).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect()) } else { runs.iter().flat_map(one).collect() }
    }

    /// Puts the frost on the board of `s` where it hits likeliest.
    fn throw(&self, e: &Engine, s: &mut State, x: usize, attack: usize, replies: &[(usize, f32)]) -> Option<P> {
        let AttackKind::Area { fuse, radius, slow, .. } = e.rules.attacks[attack].kind else { return None };
        let c = self.c;
        let from = s.fighters[x].pos;
        let t = c.target(e, s, 1 - x, fuse as usize + 1);
        let odds = c.odds_from(e, s, 1 - x, c.m.place(c.m.tile_at(from)), &t);
        let aims = c.aims(e, attack, from, &t);
        let at = aims.iter().map(|a| (a.0, c.risk(&t, &a.1, &odds, Some(replies), ICY))).max_by(|a, b| a.1.total_cmp(&b.1))?.0;
        let n = s.n_areas as usize;
        if n == s.areas.len() {
            return None;
        }
        s.areas[n] = Area { id: s.next_projectile_id, owner: x as u8, attack: attack as u8, pos: at, origin: from, launched_tick: s.tick, explodes_tick: s.tick + fuse, radius, damage: e.rules.attacks[attack].damage, slow };
        s.n_areas += 1;
        Some(at)
    }

    fn run(&self, e: &Engine, s: &State, (attack, then, aim): &(Option<usize>, State, Option<P>), x: usize, replies: &[(usize, f32)]) -> Vec<Way> {
        let c = self.c;
        let icy = aim.map(|_| c.facts.slows(s, 1 - x).first().copied().unwrap_or_default());
        let near = |i: usize| c.m.place(c.m.tile_at(s.fighters[i].pos));
        let (a, b) = (near(x), near(1 - x));
        let feet = c.feet_of(e, s, [x, 1 - x]);
        let wb = feet.near[feet.waits.iter().position(|w| *w == wait_of(s, 1 - x)).unwrap()];
        let [gun, push, _] = weapons(e).map(|k| *attack == Some(k));
        let more = more(e, waits(s, x, &weapons(e)).1 > 0);
        self.leads(e, then, x, icy).into_iter().map(|(go, after)| {
            let odds = |h: usize| if after.len() == 1 { 1.0 } else { replies.iter().find(|r| r.0 == h).map_or(0.0, |r| r.1) };
            let (g, l) = answered(self.guard, after.iter().map(|x| (odds(x.go) * x.often, x.ours, x.theirs)));
            let now = if gun {
                // (it is fired from where the move ends, at where the other is now and goes blindly)
                more * self.hot.of(0, 0, (c.to[go][a] as usize * c.m.tiles.len() + b) * c.m.n_waits() + wb).shot()
            } else if push {
                self.pushed(e, s, x, go, replies)
            } else {
                0.0
            };
            Way { go, attack: *attack, aim: *aim, ours: g + now, theirs: l }
        }).collect()
    }

    /// What our push brings in this very turn, with our move `go`, where the other moves by `replies`.
    fn pushed(&self, e: &Engine, s: &State, x: usize, go: usize, replies: &[(usize, f32)]) -> f32 {
        if chebyshev(s.fighters[x].pos, s.fighters[1 - x].pos) > PUSH_NEAR {
            return 0.0;
        }
        let push = AttackIn::Named { attack: weapons(e)[1] as u8, target: TargetIn::Missing };
        let lost = |attack: AttackIn, h: usize| {
            let (mut n, mut turns) = (*s, [turn_of(h); 2]);
            turns[x] = RawTurn { attack, ..turn_of(go) };
            e.step(&mut n, &turns);
            (s.fighters[1 - x].hp - n.fighters[1 - x].hp) as f32
        };
        let all: f32 = replies.iter().map(|r| r.1).sum();
        replies.iter().filter(|r| r.1 > 0.0).map(|(h, q)| q * (lost(push, *h) - lost(AttackIn::None, *h))).sum::<f32>() / all.max(1e-9)
    }

    /// By each move of fighter `x` and each of the other's: what the position after them is worth to both. `icy`: the tiles a step from which is
    /// slowed for the other in this very turn, where a frost of ours on the board of `s` is not thrown yet.
    pub fn leads(&self, e: &Engine, s: &State, x: usize, icy: Option<Board>) -> Vec<(usize, Vec<After>)> {
        let c = self.c;
        let p = self.lay_out(e, s, x, icy);
        let (first, gone) = self.back_to_now(e, &p);
        let ((a, wa), (b, wb)) = (p.places[0][0].list[0], p.places[1][0].list[0]);
        let (a, wa, b, wb, w, wide) = (a as usize, wa as usize, b as usize, wb as usize, p.feet.n(), p.places[1][1].list.len());
        let theirs: Vec<(usize, usize)> = c.moves(&p.feet, 1, 0, b, wb).collect();
        c.moves(&p.feet, 0, 0, a, wa).map(|(go, wa2)| (go, theirs.iter().map(|(h, wb2)| {
            let (a2, b2) = c.meet(a, b, go, *h);
            let k = p.places[0][1].at[a2 * w + wa2] as usize * wide + p.places[1][1].at[b2 * w + wb2] as usize;
            let took = if p.pads.iter().all(Vec::is_empty) { None } else { self.over(&p, 0, 0, a, go, a2).map(|d| (0, d)).or_else(|| self.over(&p, 1, 0, b, *h, b2).map(|d| (1, d))) };
            let worth = took.map_or(first.hp[k], |(side, pad)| self.took(&p, side, pad, 1, k, &gone));
            let first = if took.is_some() { &gone } else { &first };
            After { go: *h, often: p.shy(1, (b2 as u16, *wb2 as u8)) * if first.begun[k] { c.clear } else { 1.0 }, ours: FADE * ours_of(&worth), theirs: FADE * theirs_of(&worth) }
        }).collect())).collect()
    }

    /// Who can be where at each tick, with what, and what is on the board.
    fn lay_out(&self, e: &Engine, s: &State, x: usize, icy: Option<Board>) -> Pass {
        let c = self.c;
        let kinds = weapons(e);
        let with: [(Waits, i32); 2] = [x, 1 - x].map(|i| waits(s, i, &kinds));
        let mut feet = c.feet_of(e, s, [x, 1 - x]);
        if let (Some(icy), Some(first)) = (icy, feet.slows[1].first_mut()) {
            *first = icy;
        }
        let pads = [c.pads(e, s, x, &feet), c.pads(e, s, 1 - x, &feet)];
        // (as many ticks for every weapon used or not, for they are held against each other; longer where one of the two is slowed or stunned)
        let deep = [x, 1 - x].iter().map(|i| wait_of(s, *i)).fold(self.steady.unwrap_or(c.real), |d, w| d.max(w.held.max(w.step - 1).max(0) as usize));
        let at = |i: usize| (c.m.place(c.m.tile_at(s.fighters[i].pos)), feet.waits.iter().position(|w| *w == wait_of(s, i)).unwrap());
        let ((a, wa), (b, wb)) = (at(x), at(1 - x));
        let places = [c.ahead(&feet, 0, a, wa, deep), c.ahead(&feet, 1, b, wb, deep)];
        let zone = c.zone(e, s, x, deep);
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
        Pass { power, feet, places, with, settled, on, armed, goes, pads, hits: self.hits_on_board(e, s, x, deep), zone, dashed: e.rules.dash_cooldown - 1 }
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

    /// What the places after this turn are worth, and with the pads gone.
    fn back_to_now(&self, e: &Engine, p: &Pass) -> (Tick, Tick) {
        let deep = p.places[0].len() - 1;
        let pay = |t: usize| p.with.map(|w| more(e, w.1 > t as i32));
        let plain = |t: usize, then: Option<&Tick>, gone: Option<&Tick>| {
            let mut now = match then {
                None => self.end(p, t, pay(t)),
                Some(then) => {
                    let mut now = self.back(p, t, then, gone);
                    self.come_first(p, t, &p.on[t - 1], pay(t), self.settled.mean(left(&p.with, t)), &mut now);
                    now
                }
            };
            self.beside(p, t, &mut now);
            now
        };
        let mut base: Vec<Tick> = Vec::with_capacity(deep);
        for t in (1..=deep).rev() {
            base.push(plain(t, base.last(), None));
        }
        if p.pads.iter().all(Vec::is_empty) {
            return (base.pop().unwrap(), Tick::default());
        }
        // the same again with the pads there: whoever steps on one or dashes over one has it, and from then on they are gone
        let mut then: Option<Tick> = None;
        for t in (1..=deep).rev() {
            let gone = &base[deep - t];
            let mut now = if t == deep { gone.clone() } else { plain(t, then.as_ref(), Some(&base[deep - t - 1])) };
            let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
            let wide = theirs.len();
            for (side, pad) in p.pads.iter().enumerate().flat_map(|(k, l)| l.iter().map(move |d| (k, d))).filter(|d| d.1.clock <= t) {
                let mut take = |k: usize| now.hp[k] = self.took(p, side, pad, t, k, gone);
                if side == 0 {
                    ours.iter().enumerate().filter(|x| x.1 .0 == pad.tile).for_each(|(i, _)| (i * wide..(i + 1) * wide).for_each(&mut take));
                } else {
                    theirs.iter().enumerate().filter(|x| x.1 .0 == pad.tile).for_each(|(j, _)| (0..ours.len()).for_each(|i| take(i * wide + j)));
                }
            }
            then = Some(now);
        }
        (then.unwrap(), base.pop().unwrap())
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

    /// The pad a dash `go` from tile `a` that ends on `to` takes on its way at tick `t`. (The one it ends on is counted there.)
    fn over<'p>(&self, p: &'p Pass, side: usize, t: usize, a: usize, go: usize, to: usize) -> Option<&'p Target> {
        if kind(go) < 2 {
            return None;
        }
        let at = |t: usize| self.c.m.tile(self.c.m.tiles[t]);
        let (from, far, d) = (at(a), chebyshev(at(a), at(to)), DIR_VEC[go - 9]);
        let on = |pad: &&Target| (1..far).any(|k| at(pad.tile as usize) == [from[0] + d[0] * k, from[1] + d[1] * k]);
        p.pads[side].iter().filter(|x| x.there <= t).find(on)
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
        let (c, w) = (self.c, self.c.m.n_waits());
        let (home, mirror) = c.home[a];
        self.settled.at(((home * w + wa) * w + wb) * c.m.tiles.len() + c.mirrored[mirror][b] as usize, mix)
    }

    /// The settled table at the last tick gone through.
    fn end(&self, p: &Pass, t: usize, pay: [f32; 2]) -> Tick {
        let c = self.c;
        let (n, w) = (c.m.tiles.len(), c.m.n_waits());
        let mut out = Tick::default();
        for (a, wa) in &p.places[0][t].list {
            let (home, mirror) = c.home[*a as usize];
            let row = (home * w + p.feet.near[*wa as usize]) * w;
            for (b, wb) in &p.places[1][t].list {
                let k = (row + p.feet.near[*wb as usize]) * n + c.mirrored[mirror][*b as usize] as usize;
                let (g, l) = self.settled.at(k, &p.settled);
                let mut here = [g, l, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                if self.steady.is_none() {
                    let places = [(*a as usize * n + *b as usize) * w + p.feet.near[*wb as usize], (*b as usize * n + *a as usize) * w + p.feet.near[*wa as usize]];
                    for (side, i) in (0..2).flat_map(|s| (0..3).map(move |i| (s, i))) {
                        let late = (p.with[side].0[3 + i] as usize).saturating_sub(t);
                        here[2 + 3 * side + i] = pay[side] * self.late(i, self.hot.of(side, i, places[side]), late);
                    }
                }
                out.hp.push(here);
                out.begun.push(self.settled.begins(k, &p.settled));
            }
        }
        out
    }

    /// What weapon `i` (gun, push, frost) being ready only in `late` ticks from the last tick gone through makes of what the settled table says there: the
    /// table has its hits as they come on average, ready or not, and its setups as with every weapon ready.
    fn late(&self, i: usize, x: Ready, late: usize) -> f32 {
        let share = self.hot.share(i, x.used);
        let usual = (1.0 - share) * self.hot.loads[i] as f32 / 2.0;
        x.hp * share * (usual - late as f32) - SETUPS_WITH[i] * late as f32
    }

    /// Whose setup is first, and what the weapons bring at a tick.
    fn come_first(&self, p: &Pass, t: usize, on: &[Vec<f32>; 2], pay: [f32; 2], mean: [f32; 2], now: &mut Tick) {
        let c = self.c;
        let (n, w, deep) = (c.m.tiles.len(), c.m.n_waits(), p.places[0].len() - 1);
        let ready = p.with.map(|w| [0, 1, 2].map(|i| w.0[3 + i] as usize <= t));
        let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
        for (i, (a, wa)) in ours.iter().enumerate() {
            let (a, wa) = (*a as usize, p.feet.near[*wa as usize]);
            for (j, (b, wb)) in theirs.iter().enumerate() {
                let (b, wb, k) = (*b as usize, p.feet.near[*wb as usize], i * theirs.len() + j);
                let here = &mut now.hp[k];
                let ([g, l], played) = first([on[0][k], on[1][k]], [ours_of(here), theirs_of(here)], mean);
                now.begun[k] = played == First::Ours;
                if played != First::None {
                    *here = [g, l, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                    continue;
                }
                for (side, place) in [(a * n + b) * w + wb, (b * n + a) * w + wa].into_iter().enumerate() {
                    if self.steady.is_some() {
                        here[side] += pay[side] * self.hot.mean(side, place);
                        continue;
                    }
                    for i in (0..3).filter(|i| ready[side][*i]) {
                        let (x, still) = (self.hot.of(side, i, place), &mut here[2 + 3 * side + i]);
                        let late = (t + self.hot.loads[i] as usize).saturating_sub(deep);
                        *still = pay[side] * (x.hp + x.used * self.late(i, x, late)) + (1.0 - x.used) * *still;
                    }
                }
            }
        }
    }

    /// What hits whoever stands there at tick `t`: shots, frost, the zone.
    fn beside(&self, p: &Pass, t: usize, now: &mut Tick) {
        let (ours, theirs) = (&p.places[0][t].list, &p.places[1][t].list);
        let wide = theirs.len();
        let cost: Vec<f32> = ours.iter().map(|a| p.zone[t - 1][(p.feet.can[a.1 as usize] & 1 == 0) as usize][a.0 as usize] + p.hit(0, t, *a).map(|h| h.hp).sum::<f32>()).collect();
        cost.iter().enumerate().filter(|c| *c.1 != 0.0).for_each(|(i, c)| now.hp[i * wide..][..wide].iter_mut().for_each(|x| x[1] += c));
        let gain: Vec<f32> = theirs.iter().map(|b| p.hit(1, t, *b).map(|h| h.hp).sum::<f32>()).collect();
        gain.iter().enumerate().filter(|c| *c.1 != 0.0).for_each(|(j, c)| (0..ours.len()).for_each(|i| now.hp[i * wide + j][0] += c));
    }

    /// One tick back, from what the places at tick `t` + 1 are worth to those at `t`. `gone`: what they are worth with the pads gone, where some are there.
    fn back(&self, p: &Pass, t: usize, then: &Tick, gone: Option<&Tick>) -> Tick {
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
        // (a dash over a pad leads to the place with the pads gone, and to what the pad is worth)
        let took = |k: usize, (side, pad): (usize, &Target)| { let gone = gone.unwrap(); lead(k, &self.took(p, side, pad, t + 1, k, gone), gone) };
        let over = |side: usize, a: usize, go: usize, to: usize| gone.and_then(|_| self.over(p, side, t, a, go, to)).map(|d| (side, d));
        // by each of their moves as they are in `goes`: the pad it takes on its way
        let mut theirs_over: Vec<Option<(usize, &Target)>> = Vec::new();
        if gone.is_some() {
            for (j, (b, _)) in theirs.list.iter().enumerate() {
                theirs_over.extend((goes.from[j]..goes.from[j + 1]).map(|k| { let g = goes.go[k as usize] as usize; over(1, *b as usize, g, c.to[g][*b as usize] as usize) }));
            }
        }
        let takes: Vec<bool> = (0..wide).map(|j| gone.is_some() && theirs_over[goes.from[j] as usize..goes.from[j + 1] as usize].iter().any(Option::is_some)).collect();
        let keep = 1.0 - self.guard;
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
        for i in order {
            let (a, wa) = (ours.list[i].0 as usize, ours.list[i].1 as usize);
            if of != (a, dash(i)) {
                of = (a, dash(i));
                for (j, (b, wb)) in theirs.list.iter().enumerate() {
                    let (b, can) = (*b as usize, f.can[*wb as usize]);
                    for k in goes.from[j] as usize..goes.from[j + 1] as usize {
                        let g = goes.go[k] as usize;
                        odds[k] = if can == 0 { 1.0 } else { self.odds[dash(i) as usize].of(a, can, g)[b] * p.armed[t][kind(g)][kept.class[(g * n + a) * n + b] as usize] * goes.pull[k] };
                    }
                }
            }
            // the places of theirs where one can get in the other's way, and which of our moves that matters for
            let near: Vec<(usize, u32, &Cell)> = theirs.list.iter().enumerate().filter_map(|(j, (b, wb))| {
                let k = kept.near[a * n + *b as usize];
                let clash = if k == NONE { 0 } else { kept.clash[a][k as usize][f.can[*wb as usize]] };
                (clash != 0).then(|| (j, clash, &*c.near[a][k as usize].1))
            }).collect();
            let hp = &mut out.hp[i * wide..][..wide];
            let mut best = vec![f32::MIN; wide];
            for (go, wa2) in c.moves(f, 0, t, a, wa) {
                let row2 = ours2.at[c.to[go][a] as usize * w + wa2] as usize * wide2;
                let mine = over(0, a, go, c.to[go][a] as usize);
                let took_mine: Vec<(Worth, [f32; 2])> = mine.map_or(Vec::new(), |pad| (row2..row2 + wide2).map(|k| took(k, pad)).collect());
                let leads2 = if mine.is_some() { &took_mine[..] } else { &leads[row2..][..wide2] };
                for (j, one) in one.iter_mut().enumerate() {
                    let (mut sum, mut all, mut worst, mut at): (Worth, _, _, _) = ([0.0; 8], 0.0f32, f32::MAX, 0);
                    let (from, to) = (goes.from[j] as usize, goes.from[j + 1] as usize);
                    for (k2, odds) in goes.to[from..to].iter().zip(&odds[from..to]) {
                        let (x, [q, worth]) = &leads2[*k2 as usize];
                        (0..8).for_each(|m| sum[m] += odds * x[m]);
                        all += odds * q;
                        if *worth < worst {
                            (worst, at) = (*worth, *k2 as usize);
                        }
                    }
                    let (x, [q, _]) = &leads2[at];
                    let (by, less) = (keep / all.max(1e-9), self.guard / q);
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
                    one[j] = std::array::from_fn(|m| keep / all.max(1e-9) * sum[m] + self.guard * worst.1[m]);
                };
                if mine.is_none() {
                    (0..wide).filter(|j| takes[*j]).for_each(|j| by_hand(j, &|k| theirs_over[k].map_or(leads2[goes.to[k] as usize], |pad| took(row2 + goes.to[k] as usize, pad))));
                }
                for (j, _, cell) in near.iter().filter(|x| x.1 >> go & 1 != 0) {
                    by_hand(*j, &|k| {
                        let (a2, b2) = cell[go][goes.go[k] as usize];
                        let to = ours2.at[a2 as usize * w + wa2] as usize * wide2 + theirs2.at[b2 as usize * w + goes.wait[k] as usize] as usize;
                        over(0, a, go, a2 as usize).or_else(|| over(1, theirs.list[*j].0 as usize, goes.go[k] as usize, b2 as usize)).map_or(leads[to], |pad| took(to, pad))
                    });
                }
                for (j, x) in one.iter().enumerate() {
                    let worth = ours_of(x) - theirs_of(x);
                    if worth > best[j] {
                        (best[j], hp[j]) = (worth, *x);
                    }
                }
            }
            (0..w).filter(|wb| theirs.at[a * w + wb] != NONE).for_each(|wb| hp[theirs.at[a * w + wb] as usize] = [0.0; 8]);
            hp.iter_mut().flatten().for_each(|x| *x *= FADE);
        }
        out
    }
}

impl Pass {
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

//! Counts, for each move of a turn, the different setups either side can reach from there while the cooldowns run down, and
//! after that the places from which one turn hits. No guess about how anyone plays: every move of both is gone through.
//!
//! A crate of its own so that a change here does not build the engine again (`--profile quick`).

use std::collections::HashMap;
use victris_engine::crossing::{Crossing, NONE};
use victris_engine::movemap::{parallel, turn_of, wait_of, Wait, GOS};
use victris_engine::observe::can_see;
use victris_engine::setupbook::{waits, weapons, Waits};
use victris_engine::setuppack::{query, Pack};
use victris_engine::state::State;
use victris_engine::turn::{AttackIn, TargetIn};
use victris_engine::{habits, Engine, RawTurn};

/// The ticks until every cooldown is over, at most.
pub const TICKS: usize = 14;

/// Where the two can be at one tick: each one's places (tile and wait), and by pair a bit for each first move of ours that leads there.
pub struct Met {
    pub ours: Vec<(u16, u8)>,
    pub theirs: Vec<(u16, u8)>,
    pub goes: Vec<u32>,
}

/// Every pair of places (tile and wait) fighters `x` and the other can be in together at each tick from 1 to `ticks`, real waits: `x`'s places, the
/// other's, and by pair a bit for each first move of `x` that leads there. The waits come first; tiles as in `MoveMap::tiles`.
pub fn reach(c: &Crossing, e: &Engine, s: &State, x: usize, ticks: usize) -> (Vec<Wait>, Vec<Met>) {
    let f = &c.feet_of(e, s, [x, 1 - x]);
    let w = f.n();
    let at = |i: usize| (c.m.place(c.m.tile_at(s.fighters[i].pos)), f.waits.iter().position(|w| *w == wait_of(s, i)).unwrap());
    let places = [(0, at(x)), (1, at(1 - x))].map(|(k, (a, wa))| c.ahead(f, k, a, wa, ticks));
    let mut now = vec![u32::MAX];
    let mut out = Vec::new();
    for t in 0..ticks {
        let [us, them, us2, them2] = [&places[0][t], &places[1][t], &places[0][t + 1], &places[1][t + 1]];
        let (wide, wide2) = (them.list.len(), them2.list.len());
        // (in the first turn the bit of the move itself)
        let bit = |g: usize| if t == 0 { 1u32 << g } else { u32::MAX };
        let mut next = vec![0u32; us2.list.len() * wide2];
        // near enough to get in each other's way: move by move, and out of the rest
        for (i, (a, wa)) in us.list.iter().enumerate() {
            let (a, wa) = (*a as usize, *wa as usize);
            for can in 0..4 {
                let waits: Vec<usize> = (0..w).filter(|x| f.can[*x] == can).collect();
                for ((b, cell), wb) in c.bump(a, f.can[wa], can).flat_map(|x| waits.iter().map(move |wb| (x, *wb))) {
                    let j = them.at[b * w + wb];
                    let bits = if j == NONE { 0 } else { std::mem::take(&mut now[i * wide + j as usize]) };
                    if bits == 0 {
                        continue;
                    }
                    let theirs: Vec<(usize, usize)> = c.moves(f, 1, t, b, wb).collect();
                    for (ga, wa2) in c.moves(f, 0, t, a, wa) {
                        for (gb, wb2) in &theirs {
                            let (a2, b2) = cell[ga][*gb];
                            next[us2.at[a2 as usize * w + wa2] as usize * wide2 + them2.at[b2 as usize * w + wb2] as usize] |= bits & bit(ga);
                        }
                    }
                }
            }
        }
        // all others: our move, then theirs
        let mut from: Vec<Vec<(usize, u32)>> = vec![Vec::new(); us2.list.len()];
        for (i, (a, wa)) in us.list.iter().enumerate() {
            c.moves(f, 0, t, *a as usize, *wa as usize).for_each(|(g, wa2)| from[us2.at[c.to[g][*a as usize] as usize * w + wa2] as usize].push((i, bit(g))));
        }
        let to: Vec<Vec<usize>> = them.list.iter().map(|(b, wb)| c.moves(f, 1, t, *b as usize, *wb as usize).map(|(g, wb2)| them2.at[c.to[g][*b as usize] as usize * w + wb2] as usize).collect()).collect();
        let far: Vec<Vec<u32>> = parallel(us2.list.len(), |i2| {
            let (mut mid, mut out) = (vec![0u32; wide], vec![0u32; wide2]);
            from[i2].iter().for_each(|(i, bit)| mid.iter_mut().zip(&now[i * wide..][..wide]).for_each(|(m, x)| *m |= x & bit));
            mid.iter().zip(&to).filter(|m| *m.0 != 0).for_each(|(m, to)| to.iter().for_each(|j| out[*j] |= m));
            out
        });
        next.iter_mut().zip(far.iter().flatten()).for_each(|(n, x)| *n |= x);
        out.push(Met { ours: us2.list.clone(), theirs: them2.list.clone(), goes: next.clone() });
        now = next;
    }
    (f.waits.clone(), out)
}

/// By our tile and theirs (`MoveMap::tiles`), everything ready for both: the hp one turn, a move with the gun or the push, takes from the other where
/// it stands. The same for every turn of every game on the map.
pub fn exposed(c: &Crossing, e: &Engine) -> Vec<f32> {
    let [gun, push] = one_turn(c, &open(e, [true; 2]), e);
    gun.iter().zip(&push).map(|(a, b)| a.max(*b)).collect()
}

/// The same for the gun and for the push.
fn one_turn(c: &Crossing, open: &State, e: &Engine) -> [Vec<f32>; 2] {
    let (m, n, kinds) = (c.m, c.m.tiles.len(), weapons(e));
    let hit = |i: usize, j: usize, attack: usize| {
        let mut s = *open;
        (s.fighters[0].pos, s.fighters[1].pos) = (m.tile(m.tiles[i]), m.tile(m.tiles[j]));
        let left = |t: RawTurn| {
            let mut n = s;
            e.step(&mut n, &[t, RawTurn::IDLE]);
            n.fighters[1].hp
        };
        let target = if attack == kinds[0] { TargetIn::Tile(s.fighters[1].pos) } else { TargetIn::Missing };
        let turns = (0..GOS).map(|g| RawTurn { attack: AttackIn::Named { attack: attack as u8, target }, ..turn_of(g) });
        (left(RawTurn::IDLE) - turns.map(left).min().unwrap()) as f32
    };
    [kinds[0], kinds[1]].map(|k| parallel(n, |i| (0..n).map(|j| if i == j { 0.0 } else { hit(i, j, k) }).collect::<Vec<_>>()).concat())
}

/// How vulnerable a tile is: the tiles the other can be on from which it gets at a fighter there too fast to be answered.
pub struct Spot {
    pub tile: [i32; 2],
    /// the floor tiles in sight
    pub sees: usize,
    /// out of sight: it comes out and hits in one turn, or shoots and the shot hits before it is seen or whatever is done once it is
    pub hidden: Vec<[i32; 2]>,
    /// in sight or not: it gets there and pushes the fighter into a wall, in one turn
    pub slam: Vec<[i32; 2]>,
    /// out of sight, and the fighter goes the turn after it first sees the other: hit all the same, with no turn in between
    /// (`hidden`), or seen and every move it then has can be hit, which is `cornered`
    pub caught: Vec<[i32; 2]>,
    pub cornered: Vec<[i32; 2]>,
}

/// A start with nothing on the pads and everything ready, but the dash of the fighters that have none: those have just come out of one.
fn open(e: &Engine, dash: [bool; 2]) -> State {
    let mut s = e.new_match(0);
    s.tick = 100;
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
    for f in (0..2).filter(|i| !dash[*i]) {
        s.fighters[f].cd_dash = e.rules.dash_cooldown - 1 - e.rules.dash_recovery;
    }
    s
}

/// Has fighter 1 of `s` no move that is safe this turn, whatever fighter 0 does with its feet, the gun and the push?
fn no_way_out(e: &Engine, s: &State) -> bool {
    let kinds = weapons(e);
    let after = |t: RawTurn, g: usize| {
        let mut n = *s;
        e.step(&mut n, &[t, turn_of(g)]);
        n.fighters[1]
    };
    let theirs: Vec<usize> = (0..GOS).filter(|g| habits::may(e, s, 0, *g)).collect();
    (0..GOS).filter(|g| habits::may(e, s, 1, *g)).all(|g| {
        theirs.iter().any(|a| {
            let walk = after(turn_of(*a), g);
            let with = |k: usize, target| after(RawTurn { attack: AttackIn::Named { attack: kinds[k] as u8, target }, ..turn_of(*a) }, g).hp < walk.hp;
            with(1, TargetIn::Missing) || with(0, TargetIn::Tile(walk.pos))
        })
    })
}

/// Every tile of the map (`MoveMap::tiles`), everything ready but the dashes that are not: `dash` says it of the fighter there and of the other.
pub fn vulnerable(c: &Crossing, e: &Engine, dash: [bool; 2]) -> Vec<Spot> {
    let (m, n, push) = (c.m, c.m.tiles.len(), weapons(e)[1]);
    let open = open(e, [dash[1], dash[0]]);
    let [gun, pushed] = one_turn(c, &open, e);
    let bare = e.rules.attacks[push].damage as f32;
    let ready = m.waits.iter().position(|w| *w == wait_of(&open, 1)).unwrap();
    parallel(n, |i| {
        let at = m.tile(m.tiles[i]);
        let late = c.facts.hit_from((m.tiles[i], ready));
        let seen = |b: &usize| can_see(&e.rules, &e.map, at, m.tile(m.tiles[*b]));
        let others = || (0..n).filter(|b| *b != i);
        let tiles = |l: Vec<usize>| l.into_iter().map(|b| m.tile(m.tiles[b])).collect();
        let shot = |b: &usize| late[m.tiles[*b] as usize >> 6] >> (m.tiles[*b] & 63) & 1 != 0;
        let hidden: Vec<usize> = others().filter(|b| !seen(b) && (shot(b) || gun[b * n + i] > 0.0 || pushed[b * n + i] > 0.0)).collect();
        // it comes into sight with one move, and the fighter goes the turn after
        let mut known = HashMap::new();
        let mut meets = |b: usize| {
            let mut s = open;
            (s.fighters[0].pos, s.fighters[1].pos) = (m.tile(m.tiles[b]), at);
            (1..GOS).any(|g| {
                let mut s = s;
                e.step(&mut s, &[turn_of(g), RawTurn::IDLE]);
                let to = s.fighters[0].pos;
                can_see(&e.rules, &e.map, at, to) && *known.entry((to, g > 8)).or_insert_with(|| no_way_out(e, &s))
            })
        };
        let cornered: Vec<usize> = others().filter(|b| !seen(b) && !hidden.contains(b)).filter(|b| meets(*b)).collect();
        Spot {
            tile: at,
            sees: others().filter(seen).count(),
            caught: tiles(hidden.iter().chain(&cornered).copied().collect()),
            cornered: tiles(cornered),
            hidden: tiles(hidden),
            slam: tiles(others().filter(|b| pushed[b * n + i] > bare).collect()),
        }
    })
}

/// What one of our moves leaves open, ours first and then theirs.
pub struct Count {
    pub go: usize,
    /// by the tick a setup can first be on: how many, one for each pair of tiles, and their hp
    pub setups: [[(usize, f32); TICKS + 1]; 2],
    /// of the places both can be in at the last tick, how many one turn hits from, and that hp
    pub after: [(usize, f32); 2],
}

/// Counts for every move of fighter `x`; `table` is `exposed`.
pub fn count(c: &Crossing, e: &Engine, s: &State, x: usize, table: &[f32]) -> Vec<Count> {
    let (m, n, kinds) = (c.m, c.m.tiles.len(), weapons(e));
    let (ws, met) = reach(c, e, s, x, TICKS);
    let now = [x, 1 - x].map(|i| waits(s, i, &kinds));
    let then = |k: usize, w: u8, t: usize| -> (Waits, i32) {
        let (g, w, down) = (&now[k].0, &ws[w as usize], |v: u8| v.saturating_sub(t as u8));
        ([w.held as u8, w.step as u8, w.dash as u8, down(g[3]), down(g[4]), down(g[5])], (now[k].1 - t as i32).max(0))
    };
    let most = |a: usize, b: usize, q: u64| c.pack.may_be(m.tiles[a] as usize, m.tiles[b] as usize, q).map(|w| w.2).fold(0.0, f32::max);
    // by our tile, first move and their tile: the most hp of a setup there, ours and theirs, and the first tick of it
    let rows: Vec<Vec<[(f32, usize); 2]>> = parallel(n, |i| {
        let mut out = vec![[(0.0f32, 0); 2]; GOS * n];
        for (t, met) in (1..).zip(&met) {
            for (o, (_, wa)) in met.ours.iter().enumerate().filter(|o| o.1 .0 as usize == i) {
                let us = then(0, *wa, t);
                for ((j, wb), goes) in met.theirs.iter().zip(&met.goes[o * met.theirs.len()..]).filter(|x| *x.1 != 0) {
                    let (j, them) = (*j as usize, then(1, *wb, t));
                    for (k, hp) in [most(i, j, query(&us, &them)), most(j, i, query(&them, &us))].into_iter().enumerate().filter(|h| h.1 > 0.0) {
                        for g in (0..GOS).filter(|g| goes >> g & 1 != 0) {
                            let o = &mut out[g * n + j][k];
                            *o = (o.0.max(hp), if o.1 == 0 { t } else { o.1 });
                        }
                    }
                }
            }
        }
        out
    });
    let last = met.last().unwrap();
    let mut end = vec![0u32; n * n];
    last.goes.iter().enumerate().for_each(|(k, b)| end[last.ours[k / last.theirs.len()].0 as usize * n + last.theirs[k % last.theirs.len()].0 as usize] |= b);
    let one = |g: usize| {
        let mut setups = [[(0, 0.0); TICKS + 1]; 2];
        for o in rows.iter().flat_map(|r| &r[g * n..][..n]) {
            for (k, (hp, t)) in o.iter().enumerate().filter(|x| x.1 .1 > 0) {
                setups[k][*t].0 += 1;
                setups[k][*t].1 += hp;
            }
        }
        let after = [false, true].map(|turned| {
            let hits = end.iter().enumerate().filter(|x| *x.1 >> g & 1 != 0).map(|(k, _)| table[if turned { k % n * n + k / n } else { k }]);
            hits.filter(|hp| *hp > 0.0).fold((0, 0.0), |a, hp| (a.0 + 1, a.1 + hp))
        });
        Count { go: g, setups, after }
    };
    (0..GOS).filter(|g| habits::may(e, s, x, *g)).map(one).collect()
}

/// A weapon used with one of our moves.
pub struct Aim {
    pub weapon: usize,
    /// the tile aimed at; the push has none
    pub at: Option<[i32; 2]>,
    /// the hp it takes from each of the things the other can do: its moves this turn, or for the frost burst the places it can be in when that goes off
    pub hits: Vec<i32>,
}

/// What the push and the frost burst of fighter `x` hit when used with move `go`, whichever of them is ready. (Not the gun, which has a flight of its own.)
pub fn aims(c: &Crossing, e: &Engine, s: &State, x: usize, go: usize) -> Vec<Aim> {
    let (m, [_, push, frost]) = (c.m, weapons(e));
    let theirs: Vec<usize> = (0..GOS).filter(|g| habits::may(e, s, 1 - x, *g)).collect();
    let after = |attack: AttackIn, h: usize| {
        let (mut n, mut t) = (*s, [RawTurn::IDLE; 2]);
        (t[x], t[1 - x]) = (RawTurn { attack, ..turn_of(go) }, turn_of(h));
        e.step(&mut n, &t);
        n
    };
    let mut out = Vec::new();
    if s.fighters[x].cd_attack[push] == 0 {
        let attack = AttackIn::Named { attack: push as u8, target: TargetIn::Missing };
        let hits = theirs.iter().map(|h| after(AttackIn::None, *h).fighters[1 - x].hp - after(attack, *h).fighters[1 - x].hp).collect();
        out.push(Aim { weapon: push, at: None, hits });
    }
    if s.fighters[x].cd_attack[frost] == 0 {
        let all = parallel(m.tiles.len(), |k| {
            let at = m.tile(m.tiles[k]);
            let mut places = std::collections::BTreeSet::new();
            let mut blast = None;
            for h in &theirs {
                let n = after(AttackIn::Named { attack: frost as u8, target: TargetIn::Tile(at) }, *h);
                let a = n.areas().iter().find(|a| a.owner as usize == x && a.pos == at && a.launched_tick == s.tick)?;
                let f = c.feet_of(e, &n, [1 - x, x]);
                let wait = f.waits.iter().position(|w| *w == wait_of(&n, 1 - x))?;
                let turns = (a.explodes_tick - n.tick + 1) as usize;
                places.extend(c.ahead(&f, 0, m.place(m.tile_at(n.fighters[1 - x].pos)), wait, turns).last().unwrap().list.iter().map(|p| p.0));
                blast = Some((a.pos, a.radius, a.damage));
            }
            let (pos, radius, damage) = blast?;
            let hit = |p: usize| e.map.in_blast(pos, radius, m.tile(m.tiles[p]));
            Some(Aim { weapon: frost, at: Some(at), hits: places.iter().map(|p| if hit(*p as usize) { damage } else { 0 }).collect() })
        });
        out.extend(all.into_iter().flatten());
    }
    out
}

/// A crossing for counting alone: no habits in it.
pub fn crossing<'a>(e: &Engine, facts: &'a victris_engine::movemap::facts::Facts, pack: &'a Pack) -> Crossing<'a> {
    Crossing::new(e, facts, pack, vec![0.0; habits::WEIGHTS])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use victris_engine::movemap::facts::Facts;

    /// Beside a column, one that dashes up pushes a fighter into it; far from any wall it cannot.
    #[test]
    fn a_wall_behind_makes_a_tile_vulnerable() {
        let e = Engine::shipped("columns-21");
        let (pack, _) = Pack::new(&e, "");
        let facts = Facts::of_feet(&e);
        let c = crossing(&e, &facts, &pack);
        let all = vulnerable(&c, &e, [true; 2]);
        let spot = |t: [i32; 2]| all.iter().find(|s| s.tile == t).unwrap();
        // (songbird's push of tick 109: from a step north of [8, 9])
        assert!(spot([9, 7]).slam.contains(&[8, 9]));
        // (with everything ready there is a safe move once the other is seen; without a step or a dash there is none)
        assert!(all.iter().all(|s| s.cornered.is_empty()));
        let mut s = open(&e, [true; 2]);
        (s.fighters[0].pos, s.fighters[1].pos) = ([8, 9], [9, 7]);
        assert!(!no_way_out(&e, &s));
        (s.fighters[1].cd_move, s.fighters[1].cd_dash) = (5, 5);
        assert!(no_way_out(&e, &s));
        // (a dash less for the other is no worse anywhere, one less for the fighter no better)
        let hurt = |dash| vulnerable(&c, &e, dash).iter().map(|s| s.caught.len()).collect::<Vec<_>>();
        let (both, ours, theirs) = (hurt([true, true]), hurt([true, false]), hurt([false, true]));
        assert!((0..all.len()).all(|k| ours[k] <= both[k] && both[k] <= theirs[k]));
        for s in &all {
            assert!(s.hidden.iter().all(|b| !can_see(&e.rules, &e.map, s.tile, *b)));
            assert!(s.slam.iter().all(|b| (0..2).all(|k| (b[k] - s.tile[k]).abs() <= e.rules.dash_distance + 1)));
        }
    }

    /// The frost burst goes off when the count says: who stands in it then loses what the count says.
    #[test]
    fn the_burst_hits_who_is_in_it_when_it_goes_off() {
        let e = Engine::shipped("columns-21");
        let (pack, _) = Pack::new(&e, "");
        let facts = Facts::of_feet(&e);
        let c = crossing(&e, &facts, &pack);
        let mut s = open(&e, [true; 2]);
        (s.fighters[0].pos, s.fighters[1].pos) = ([9, 7], [8, 9]);
        let all = aims(&c, &e, &s, 0, 0);
        let on = all.iter().find(|a| a.at == Some([8, 9])).unwrap();
        let hits = on.hits.iter().filter(|h| **h > 0).count();
        assert!(hits > 0 && hits <= 9 && on.hits.len() > 100);
        let hp = s.fighters[1].hp;
        let frost = AttackIn::Named { attack: weapons(&e)[2] as u8, target: TargetIn::Tile([8, 9]) };
        e.step(&mut s, &[RawTurn { attack: frost, ..RawTurn::IDLE }, RawTurn::IDLE]);
        let turns = s.areas()[0].explodes_tick - s.tick + 1;
        (1..turns).for_each(|_| { e.step(&mut s, &[RawTurn::IDLE; 2]); });
        assert_eq!(s.fighters[1].hp, hp);
        e.step(&mut s, &[RawTurn::IDLE; 2]);
        assert_eq!(s.fighters[1].hp, hp - on.hits.iter().max().unwrap());
    }

    type Seen = BTreeSet<(usize, usize, [[i32; 2]; 2], [[i32; 3]; 2])>;

    fn feet(w: Wait) -> [i32; 3] {
        [w.held, w.step, w.dash]
    }

    fn play(e: &Engine, s: &State, first: Option<usize>, t: usize, ticks: usize, seen: &mut Seen) {
        if let Some(g) = first {
            seen.insert((g, t, [0, 1].map(|i| s.fighters[i].pos), [0, 1].map(|i| feet(wait_of(s, i)))));
        }
        if t == ticks {
            return;
        }
        for a in (0..GOS).filter(|g| habits::may(e, s, 0, *g)) {
            for b in (0..GOS).filter(|g| habits::may(e, s, 1, *g)) {
                let mut n = *s;
                e.step(&mut n, &[turn_of(a), turn_of(b)]);
                play(e, &n, first.or(Some(a)), t + 1, ticks, seen);
            }
        }
    }

    /// Two that stand close enough to block each other: the engine gets to the same places by the same first moves, no more and no fewer.
    #[test]
    fn reaches_what_the_engine_reaches() {
        let e = Engine::shipped("columns-21");
        let (pack, refused) = Pack::new(&e, "");
        assert!(refused.is_empty());
        let facts = Facts::of_feet(&e);
        let c = crossing(&e, &facts, &pack);
        let mut s = e.new_match(0);
        (s.fighters[0].pos, s.fighters[1].pos) = ([9, 7], [8, 9]);
        let mut real = Seen::new();
        play(&e, &s, None, 0, 3, &mut real);
        let (ws, met) = reach(&c, &e, &s, 0, 3);
        let mut ours = Seen::new();
        for (t, met) in (1..).zip(&met) {
            for (k, goes) in met.goes.iter().enumerate() {
                let (a, b) = (met.ours[k / met.theirs.len()], met.theirs[k % met.theirs.len()]);
                let at = |p: (u16, u8)| c.m.tile(c.m.tiles[p.0 as usize]);
                (0..GOS).filter(|g| goes >> g & 1 != 0).for_each(|g| { ours.insert((g, t, [at(a), at(b)], [a, b].map(|p| feet(ws[p.1 as usize])))); });
            }
        }
        assert_eq!(ours.len(), real.len());
        assert!(ours == real);
    }
}

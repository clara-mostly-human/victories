//! What a search has on offer: each fighter's turns at a position with the shares the network gives them, and what is added at the root.

use crate::dice::Rng;
use crate::dodge::{feet, ways_past};
use crate::events::Event;
use crate::geom::{add, DIR_VEC};
use crate::movemap::GOS;
use crate::observe::can_see;
use crate::pvnet::{class_of, encode, turns_full, Inputs, Pass, PvNet, DODGE, INTO, REACH, WHOLE, IN};
use crate::rules::AttackKind;
use crate::state::{FState, Fighter, State};
use crate::stayout::go_of;
use crate::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use crate::Engine;

/// How strongly the network's shares pull lines before results come in.
pub const PULL: f32 = 1.5;
/// How much less than its position a turn is worth before a line took it.
pub const UNSEEN: f32 = 0.2;
/// The part of every position's shares that all its turns get alike, so that none is shut out.
pub const EVEN: f32 = 0.05;
/// Shots ahead of a moving target are looked for when so many lines went through the root, and again each time that number doubles.
pub const LEAD_AT: u32 = 256;
/// How many of a fighter's shots, or steps out of sight, get such copies.
const LEAD_SHOTS: usize = 3;

/// What differs between searches: between maps, whose networks were taught with different lists, and between a search that plays and one that teaches.
#[derive(Clone, Copy, Debug)]
pub struct Offers {
    /// at a fighter out of sight: the shot past a corner and off a wall, and the frost beside it (`pvnet::turns_full`)
    pub corner: bool,
    /// Who sees a shot that would hit it where it stands has its shares on the turns that still get it out of the way, if there are any (`dodge::ways_past`).
    /// `EVEN` of them stays spread over all its turns, so that a hit may still be taken where it pays.
    pub dodge: bool,
    /// with `dodge`: nor does it go into the line of one that would miss it, where it could not get out again in time
    pub dodge_into: bool,
    /// the part of the root's shares that all its turns get alike
    pub even_root: f32,
    /// what each move (`stayout::go_of`) costs a fighter at the root beyond what the search sees, in the network's value. What the root tells of its turns stays as found
    pub price: [[f32; GOS]; 2],
}
impl Default for Offers {
    fn default() -> Offers { Offers { corner: true, dodge: true, dodge_into: false, even_root: EVEN, price: [[0.0; GOS]; 2] } }
}
impl Offers {
    /// As `pvnet::turns_full` and the chips take it.
    pub fn bits(&self) -> u8 {
        let bit = |on: bool, b: u8| if on { b } else { 0 };
        REACH + WHOLE + bit(self.corner, 3) + bit(self.dodge, DODGE) + bit(self.dodge && self.dodge_into, INTO)
    }
    /// What turn `t` of fighter `x` costs at the root.
    pub fn price(&self, x: usize, t: &RawTurn) -> f32 { self.price[x][go_of(t)] }
    /// Whether some turn of fighter `x` has a price there.
    pub fn priced(&self, x: usize) -> bool { self.price[x].iter().any(|p| *p != 0.0) }
}

/// A turn a fighter may take at a position, packed (`RawTurn::pack`), with its share, the lines that took it and their results.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    code: u32,
    pub prior: f32,
    pub n: u32,
    /// added up, from this fighter's side (-1 lost to 1 won)
    pub w: f32,
}
impl Act {
    /// None for a turn that does not pack; no turn on a list is one.
    fn new(turn: &RawTurn, prior: f32) -> Option<Act> {
        debug_assert!(turn.pack().is_some(), "a turn that does not pack: {turn:?}");
        turn.pack().map(|code| Act { code, prior, n: 0, w: 0.0 })
    }
    pub fn of(code: u32, prior: f32, n: u32, w: f32) -> Act { Act { code, prior, n, w } }
    #[inline]
    pub fn turn(&self) -> RawTurn { RawTurn::unpack(self.code) }
    pub fn code(&self) -> u32 { self.code }
}

/// Position `s` as the network reads it for fighter `f`: its score, and the fighter's turns with their shares, `EVEN` of them spread evenly. `bits`: `Offers::bits`.
/// (The chips do the same for a search, many at a time; here it is one on this processor.)
pub fn read_by(e: &Engine, net: &PvNet, s: &State, f: usize, bits: u8) -> (f32, Vec<Act>) {
    let (mut x, mut pass, mut turns) = (Inputs::default(), Pass::default(), Vec::new());
    encode(e, s, f, &mut x);
    if net.n_in == IN { x.sort(); }
    net.forward(&x, &mut pass);
    turns_full(e, s, f, &[], bits, &mut turns);
    // Turns of one kind (`class_of`) that differ only in their aim share what the network says of the kind.
    let mut same = [0u16; 256];
    turns.iter().for_each(|t| same[class_of(t) & 255] += 1);
    let mut list: Vec<Act> = turns.iter().filter_map(|t| {
        let c = class_of(t);
        Act::new(t, pass.logits[c] - (same[c & 255].max(1) as f32).ln())
    }).collect();
    let top = list.iter().map(|a| a.prior).fold(f32::MIN, f32::max);
    list.iter_mut().for_each(|a| a.prior = (a.prior - top).exp());
    let mut total: f32 = list.iter().map(|a| a.prior).sum();
    if let Some(out) = (bits & DODGE != 0).then(|| ways_past(e, s, f, bits & INTO != 0)).flatten() {
        let saved: f32 = list.iter().filter(|a| out[feet(&a.turn())]).map(|a| a.prior).sum();
        if saved > 1e-6 * total {
            list.iter_mut().filter(|a| !out[feet(&a.turn())]).for_each(|a| a.prior = 0.0);
            total = saved;
        }
    }
    let flat = 1.0 / list.len() as f32;
    list.iter_mut().for_each(|a| a.prior = (1.0 - EVEN) * a.prior / total.max(1e-9) + EVEN * flat);
    (pass.g, list)
}

/// A root's lists made as wide as a root's are: from `EVEN` of the shares spread evenly to `wide`.
pub fn widen(acts: &mut [Vec<Act>; 2], wide: f32) {
    if (wide - EVEN).abs() > 1e-6 {
        for list in acts.iter_mut() {
            let flat = 1.0 / list.len() as f32;
            for a in list.iter_mut() {
                let raw = ((a.prior - EVEN * flat) / (1.0 - EVEN)).max(0.0);
                a.prior = (1.0 - wide) * raw + wide * flat;
            }
        }
    }
}

/// Shots ahead of a moving target, for a root whose lists have lines: the most searched shots of each fighter at the other get copies at the tiles the other can be
/// on after its own turn, with the shares of its lines that go there. Out of sight the most searched steps get such shots, past corners and off a wall, also where
/// no line reaches the tile the other stands on now. `net`: with the network's word for where the other goes on, those have their shares by their odds to hit.
pub fn lead_turns(e: &Engine, net: Option<&PvNet>, offers: &Offers, root: &State, acts: &mut [Vec<Act>; 2], onward: &mut Onward) {
    let Some(shot) = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })) else { return };
    let speed = match e.rules.attacks[shot].kind {
        AttackKind::Projectile { speed, bounces, .. } if bounces > 0 => speed,
        _ => 0,
    };
    // where fighter `x` stands after the movement of `turn`, the other standing still
    let after = |x: usize, turn: &RawTurn| -> [i32; 2] {
        let mut pair = [RawTurn::IDLE; 2];
        pair[x] = RawTurn { attack: AttackIn::None, ..*turn };
        let mut s = *root;
        e.step(&mut s, &pair);
        s.fighters[x].pos
    };
    let moves = |t: &RawTurn| t.mv != RawTurn::IDLE.mv || t.dash != RawTurn::IDLE.dash;
    for x in 0..2 {
        let o = 1 - x;
        let at = root.fighters[o].pos;
        let f = &root.fighters[x];
        let dark = f.state == FState::Idle && f.cd_attack[shot] == 0 && !can_see(&e.rules, &e.map, f.pos, at);
        // the shots at the other fighter's tile, most searched first (out of sight: every step, with a shot or without)
        let mut shots: Vec<usize> = (0..acts[x].len())
            .filter(|&i| {
                let a = &acts[x][i];
                a.n > 0 && (dark || matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == shot && t == at))
            })
            .collect();
        let mut added = false;
        shots.sort_by_key(|&i| std::cmp::Reverse(acts[x][i].n));
        if dark {
            // (many have the same number of lines: the larger share first, then the code, so that it does not hang on the order they stand in)
            shots.sort_by(|&i, &j| acts[x][j].n.cmp(&acts[x][i].n).then(acts[x][j].prior.total_cmp(&acts[x][i].prior)).then(acts[x][i].code().cmp(&acts[x][j].code())));
            // a step once, by its most searched turn
            let mut steps: Vec<RawTurn> = Vec::new();
            shots.retain(|&i| {
                let t = RawTurn { attack: AttackIn::None, ..acts[x][i].turn() };
                let new = !steps.contains(&t);
                if new {
                    steps.push(t);
                }
                new
            });
        }
        shots.truncate(LEAD_SHOTS);
        let steps: Vec<RawTurn> = if dark && net.is_some() { shots.iter().map(|&i| RawTurn { attack: AttackIn::None, ..acts[x][i].turn() }).collect() } else { Vec::new() };
        // the tiles the other fighter can be on after its move, each with the share of its lines that went there
        let mut aims: Vec<([i32; 2], f32)> = vec![(at, 0.0)];
        let theirs = &acts[o];
        let lines: u32 = theirs.iter().map(|a| a.n).sum();
        let mut done: Vec<(RawTurn, [i32; 2])> = Vec::new();
        for a in theirs.iter() {
            let to = if moves(&a.turn()) {
                let mv = RawTurn { attack: AttackIn::None, ..a.turn() };
                match done.iter().find(|d| d.0 == mv) {
                    Some(d) => d.1,
                    None => {
                        let to = after(o, &mv);
                        done.push((mv, to));
                        to
                    }
                }
            } else {
                at
            };
            let share = a.n as f32 / lines.max(1) as f32;
            match aims.iter_mut().find(|t| t.0 == to) {
                Some(t) => t.1 += share,
                None => aims.push((to, share)),
            }
        }
        let f = &root.fighters[o];
        if aims.len() == 1 && f.alive && f.state == FState::Idle {
            // it cannot move this tick but can before a shot from farther off arrives
            for dir in 0..8u8 {
                if !e.map.step_blocked(at, dir) {
                    aims.push((add(at, DIR_VEC[dir as usize]), 0.0));
                }
            }
            aims[0].1 = 0.0;
            let even = 1.0 / aims.len() as f32;
            for t in aims.iter_mut() {
                t.1 = even;
            }
        } else {
            let (wide, flat) = (offers.even_root, 1.0 / aims.len() as f32);
            for t in aims.iter_mut() {
                t.1 = (1.0 - wide) * t.1 + wide * flat;
            }
        }
        if aims.len() == 1 && !dark {
            shots.clear();
        }
        if dark {
            // (nor on the order of the other's turns, where it goes to two tiles equally often)
            aims.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        for i in shots {
            let a = acts[x][i];
            let from = if moves(&a.turn()) { after(x, &a.turn()) } else { root.fighters[x].pos };
            for &(to, share) in &aims[!dark as usize..] {
                if to == from {
                    continue;
                }
                let to = if dark {
                    let Some(aim) = e.map.shot_aim(from, to).or_else(|| e.map.shot_aim_off_wall(from, to, speed)) else { continue };
                    aim
                } else {
                    to
                };
                let turn = RawTurn { attack: AttackIn::Named { attack: shot as u8, target: TargetIn::Tile(to) }, ..a.turn() };
                if acts[x].iter().any(|b| b.turn() == turn) {
                    continue;
                }
                let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                acts[x].push(act);
                added = true;
            }
        }
        if let (false, Some(net)) = (steps.is_empty(), net) {
            by_odds(e, net, offers.even_root, root, x, shot, &steps, &mut acts[x], onward);
            added = true;
        }
        if added {
            let total: f32 = acts[x].iter().map(|a| a.prior.max(0.0)).sum();
            for a in acts[x].iter_mut() {
                a.prior /= total.max(1e-9);
            }
        }
    }
}

/// What was worked out for a root's shots out of sight (`by_odds`), so that it is done once. Empty for a new root.
#[derive(Default)]
pub struct Onward {
    /// 32 ways each fighter may go on, once they were asked for
    ways: [Vec<Vec<RawTurn>>; 2],
    /// the odds to hit of each fighter's shots
    odds: [Vec<(RawTurn, f32)>; 2],
}

/// Can fighter `o` keep the shot `id` from hitting it (the other standing): by standing, or by one step or one dash as soon as it can make it? `known`: the
/// answers so far for this shot, by tick and fighter (many ways lead to the same place).
fn gets_out(e: &Engine, s: &State, o: usize, id: u32, deep: usize, known: &mut Vec<(i32, Fighter, bool)>) -> bool {
    let me = s.fighters[o];
    if let Some(a) = known.iter().find(|a| a.0 == s.tick as i32 && a.1 == me) {
        return a.2;
    }
    let mut events = Vec::new();
    // does the shot miss from `v` on, the first turn being `t`, for `k` more ticks?
    let mut misses = |mut v: State, t: RawTurn, k: usize| {
        for n in 0..=k {
            let mut pair = [RawTurn::IDLE; 2];
            pair[o] = if n == 0 { t } else { RawTurn::IDLE };
            events.clear();
            e.step_events(&mut v, &pair, &mut events);
            if events.iter().enumerate().any(|(n, y)| matches!(y, Event::Hit { .. }) && matches!(events.get(n + 1), Some(Event::ProjectileEnd { projectile, .. }) if *projectile == id)) {
                return false;
            }
            if v.result.is_some() || !v.projectiles().iter().any(|p| p.id == id) {
                break;
            }
        }
        true
    };
    let mut out = misses(*s, RawTurn::IDLE, deep);
    if !out {
        // it is hit where it stands: a step, then a dash, each at the first tick it is ready (if the shot is not there by then)
        'ways: for dash in [false, true] {
            let mut v = *s;
            for k in 0..=deep {
                let f = &v.fighters[o];
                if f.state == FState::Idle && (if dash { f.cd_dash } else { f.cd_move }) == 0 {
                    for d in 0..8u8 {
                        let t = if dash { RawTurn { dash: DirIn::Dir(d), ..RawTurn::IDLE } } else { RawTurn::step(d) };
                        if misses(v, t, deep - k) {
                            out = true;
                            break 'ways;
                        }
                    }
                    break;
                }
                e.step(&mut v, &[RawTurn::IDLE; 2]);
                if v.result.is_some() || v.fighters[o].hp < me.hp || !v.projectiles().iter().any(|p| p.id == id) {
                    break;
                }
            }
        }
    }
    known.push((s.tick as i32, me, out));
    out
}

/// For each of the steps, what all its shots together have as their share is split among them by the odds that each hits (`wide` of it evenly). The odds: 32 ways
/// the other may go on from the root by the network's shares, and the shot flown against each of them until it ends (at most 8 ticks). The other knows nothing of
/// the shot until it comes into its sight, and gets out of the way then if a step or dash can.
#[allow(clippy::too_many_arguments)]
fn by_odds(e: &Engine, net: &PvNet, wide: f32, root: &State, x: usize, shot: usize, steps: &[RawTurn], acts: &mut [Act], onward: &mut Onward) {
    const WAYS: usize = 32;
    const DEEP: usize = 8;
    let o = 1 - x;
    if onward.ways[o].is_empty() {
        // where the other can be, tick by tick, each place read by the network once
        let mut rng = Rng::new(root.tick as u64 * 977 + x as u64 + 1);
        let mut at: Vec<State> = vec![*root; WAYS];
        let mut ways: Vec<Vec<RawTurn>> = vec![Vec::new(); WAYS];
        for k in 0..DEEP {
            let mut read: Vec<(Fighter, Vec<(RawTurn, f32)>, f32)> = Vec::new();
            for (n, s) in at.iter_mut().enumerate() {
                if s.result.is_some() {
                    continue;
                }
                let i = read.iter().position(|r| r.0 == s.fighters[o]).unwrap_or_else(|| {
                    let mut l: Vec<(RawTurn, f32)> = Vec::new();
                    for (t, p) in read_by(e, net, s, o, 0).1.iter().map(|a| (a.turn(), a.prior)) {
                        let t = RawTurn { attack: AttackIn::None, ..t };
                        match l.iter_mut().find(|a| a.0 == t) {
                            Some(a) => a.1 += p.max(0.0),
                            None => l.push((t, p.max(0.0))),
                        }
                    }
                    let all = l.iter().map(|a| a.1).sum::<f32>().max(1e-9);
                    l.iter_mut().for_each(|a| a.1 /= all);
                    read.push((s.fighters[o], l, rng.unit() as f32));
                    read.len() - 1
                });
                // the ways that stand at the same place are spread over its turns evenly
                let here = &mut read[i];
                here.2 = (here.2 + 0.618_034).fract();
                let mut c = here.2;
                let t = here.1.iter().find(|a| { c -= a.1; c <= 0.0 }).or(here.1.last()).map_or(RawTurn::IDLE, |a| a.0);
                ways[n].push(t);
                let mut pair = [t; 2];
                pair[x] = if k == 0 { steps[0] } else { RawTurn::IDLE };
                e.step(s, &pair);
            }
        }
        onward.ways[o] = ways;
    }
    let ways = &onward.ways[o];
    let found = &mut onward.odds[x];
    let mut events = Vec::new();
    for step in steps {
        let list: Vec<usize> = (0..acts.len())
            .filter(|&i| {
                let t = acts[i].turn();
                t.mv == step.mv && t.dash == step.dash && matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == shot)
            })
            .collect();
        if list.len() < 2 {
            continue;
        }
        let odds: Vec<f32> = list.iter().map(|&i| {
            let turn = acts[i].turn();
            if let Some(a) = found.iter().find(|a| a.0 == turn) {
                return a.1;
            }
            let mut known = Vec::new();
            let hits = ways.iter().filter(|w| {
                let (mut s, mut mine) = (*root, None);
                for k in 0..DEEP {
                    if s.result.is_some() {
                        break;
                    }
                    if let (true, Some(id)) = (k > 0, mine) {
                        if s.projectiles().iter().any(|p| p.id == id && can_see(&e.rules, &e.map, s.fighters[o].pos, p.pos)) {
                            return !gets_out(e, &s, o, id, DEEP - k, &mut known);
                        }
                    }
                    let mut pair = [w.get(k).copied().unwrap_or(RawTurn::IDLE); 2];
                    pair[x] = if k == 0 { turn } else { RawTurn::IDLE };
                    events.clear();
                    e.step_events(&mut s, &pair, &mut events);
                    for (n, v) in events.iter().enumerate() {
                        match v {
                            Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                            Event::Hit { .. } => {
                                if let Some(Event::ProjectileEnd { projectile, .. }) = events.get(n + 1) {
                                    if Some(*projectile) == mine {
                                        return true;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if mine.is_none() || !s.projectiles().iter().any(|p| Some(p.id) == mine) {
                        break;
                    }
                }
                false
            }).count() as f32 / WAYS as f32;
            found.push((turn, hits));
            hits
        }).collect();
        let sum: f32 = odds.iter().sum();
        if sum <= 0.0 {
            continue;
        }
        let all: f32 = list.iter().map(|&i| acts[i].prior).sum();
        let flat = 1.0 / list.len() as f32;
        for (&i, o) in list.iter().zip(&odds) {
            acts[i].prior = all * ((1.0 - wide) * o / sum + wide * flat);
        }
    }
}

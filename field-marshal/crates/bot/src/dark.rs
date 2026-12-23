//! Turns out of the other's sight: the risk of each of our moves (`victris_engine::unseen`) in the search's choice.
//!
//! Playbook, all off by default, on the maps in `ODDS`:
//! - `unseen_open`: a folder with the setups lists of the map (`setuppack`: MAP-12hp.pack, MAP-5hp.pack), a switch of its own. The search chooses as without
//!   it; only where another move leaves the other `OPEN` hp less of the setups on that list, over where it can be then, and is the better one
//!   with all else we know of it, that one is played (`closed`). On 120 songbird games our hidden moves left it 35 hp of such setups a game, it takes
//!   nearly all it sees (22 hp lost for one of 19), and 1.02 hp was really open for each hp said, over all 204,000 moves there were
//!   (`bin/hidopen`). Changing a move where it is 1 hp less makes that 19 hp, with 5 other moves a game.
//! - `unseen_price`: every hp a move loses on average to the other's shots from out of sight, over the next ticks, costs it this
//!   much of the network's value. A hp is worth about 0.01; at 800 lines the search hardly notices that much.
//! - `unseen_near`: the moves with at least this share of the lines of the most searched one can be played in its place: the one that
//!   saves the most hp, if by the search's own results it doesn't lose more than that (`unseen_worth` of the value for a hp, 0.01).
//!   Of a hp the search says a move out of sight is better than another 0.21 comes in the next 20 ticks (0.14 to 0.28, 6,600 moves picked by
//!   chance and played on, `bin/hidroll`). 0.05 for `unseen_worth` counts it so.
//! - `unseen_seek`: with either, what a move gives up of going after the other or exploring, and of meeting it again with the dash ready
//!   (`victris_engine::seek`), counts beside its risk, hp for hp times this.
//! - `unseen_still`: with either, a file (`bin/hidworth --pack`) with what every position is worth from there on. Each move is then counted in full,
//!   in hp and without weights (`Unseen::counted`), in place of `unseen_seek`. Lost 3-11 and 0-8 to the bot without it: the tables tell good
//!   places from bad ones, but between the moves of one turn out of sight they tell nothing of what comes (`bin/hidworth --moves`).
//! - `unseen_fire`: with either, the gun is fired blind at the best aim after the move from this chance of a sure hit on, when it is
//!   ready and the turn has no other attack; and with `unseen_near` what that brings beyond the chance counts for the move. On 60
//!   games against songbird our bots fired 10.9 blind shots a game with 0.9 sure hits; from 0.06 on it is 11.4 with 1.6.

use crate::policy::Playbook;
use crate::tracker::Tracker;
use std::sync::OnceLock;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, GOS};
use victris_engine::stayout::go_of;
use victris_engine::geom::{DIR_VEC, P};
use victris_engine::rules::AttackKind;
use victris_engine::state::State;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::stillworth::Worth;
use victris_engine::observe::can_see;
use victris_engine::openings::stands;
use victris_engine::setupbook::weapons;
use victris_engine::setuppack::Pack;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

/// How fighters move out of sight, by map: the weights of `habits::Part::Dark`, from songbird's games (`bin/habits --hidden`).
const ODDS: [(&str, &[u8]); 2] = [
    ("columns-21", include_bytes!("../../engine/data/unseen-columns-21.f32")),
    ("pillars-21", include_bytes!("../../engine/data/unseen-pillars-21.f32")),
];

fn slot(map: &str) -> Option<(&'static OnceLock<Tables<'static>>, &'static [u8])> {
    static ALL: [OnceLock<Tables<'static>>; ODDS.len()] = [const { OnceLock::new() }; ODDS.len()];
    ODDS.iter().zip(&ALL).find(|x| x.0 .0 == map).map(|x| (x.1, x.0 .1))
}

/// The tables for the map of `e`, worked out now if they are not there yet (some seconds). None: not a map it knows.
pub fn work_out(e: &Engine) -> Option<&'static Tables<'static>> {
    let (slot, odds) = slot(&e.map.name)?;
    Some(slot.get_or_init(|| {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let weights = odds.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        Tables::new(e, Box::leak(Box::new(Facts::of_feet(e))), weights)
    }))
}

/// What every position is worth from there on, by the file the playbook names. (Columns only.)
static STILL: OnceLock<Worth> = OnceLock::new();

/// The setups lists, by map as in `ODDS`.
static SETUPS: [OnceLock<Vec<Pack>>; ODDS.len()] = [const { OnceLock::new() }; ODDS.len()];

fn setups(map: &str) -> Option<&'static OnceLock<Vec<Pack>>> {
    ODDS.iter().zip(&SETUPS).find(|x| x.0 .0 == map).map(|x| x.1)
}

/// Reads the files the playbook names that aren't read yet.
pub fn settle(pb: &Playbook, e: &Engine) {
    if let Some(slot) = setups(&e.map.name).filter(|_| !pb.unseen_open.is_empty()) {
        let name = format!("{}/{}", pb.unseen_open, e.map.name.split('-').next().unwrap_or(""));
        slot.get_or_init(|| ["-12hp.pack", "-5hp.pack"].map(|end| {
            let file = format!("{name}{end}");
            std::fs::read(&file).map_err(|x| x.to_string()).and_then(|b| Pack::from_bytes(e, &b)).unwrap_or_else(|x| panic!("{file}: {x}"))
        }).into());
    }
    let Some(t) = slot(&e.map.name).filter(|_| on(pb) && !pb.unseen_still.is_empty() && e.map.name == ODDS[0].0).and_then(|s| s.0.get()) else { return };
    STILL.get_or_init(|| std::fs::read(&pb.unseen_still).map_err(|x| x.to_string()).and_then(|b| Worth::unpacked(t.m, &b)).unwrap_or_else(|x| panic!("{}: {x}", pb.unseen_still)));
}

/// Whether the playbook asks for any of this.
pub fn on(pb: &Playbook) -> bool {
    pb.unseen_price > 0.0 || pb.unseen_near > 0.0 || !pb.unseen_open.is_empty()
}

/// What a match begins with: the picture of both fighters, if the playbook asks for it and the tables are there.
pub fn begin(pb: &Playbook, e: &Engine) -> Option<Unseen<'static>> {
    let (slot, _) = slot(&e.map.name).filter(|_| on(pb))?;
    slot.get().map(Unseen::new)
}

/// Our best blind shot after each move, if the gun is ready: the aim, how likely it is a sure hit, and its damage.
pub fn shots(t: &Tracker, pb: &Playbook, s: &State) -> Option<Shots> {
    let d = t.dark.as_ref().filter(|_| on(pb) && pb.unseen_fire > 0.0)?;
    let (e, me) = (&t.engine, &s.fighters[t.me]);
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).filter(|g| me.cd_attack[*g] == 0)?;
    let more = e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| me.power_until > s.tick).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32);
    Some(Shots { gun: gun as u8, damage: e.rules.attacks[gun].damage as f32 * more, aims: d.best_shots()? })
}

pub struct Shots {
    gun: u8,
    damage: f32,
    aims: [Option<(P, f32)>; GOS],
}

impl Shots {
    /// The turn with the best shot in it, if it is likely enough. `from`: where we stand before it.
    pub fn fired(&self, turn: RawTurn, from: P, least: f32) -> Option<RawTurn> {
        let free = match turn.attack {
            AttackIn::Named { attack, .. } => attack == self.gun,
            _ => true,
        };
        let go = go_of(&turn);
        let (aim, _) = self.aims[go].filter(|a| free && a.1 >= least)?;
        let at = if go == 0 { from } else { let d = DIR_VEC[(go - 1) % 8]; [from[0] + d[0], from[1] + d[1]] };
        Some(RawTurn { attack: AttackIn::Named { attack: self.gun, target: TargetIn::Tile([at[0] + aim[0], at[1] + aim[1]]) }, ..turn })
    }
}

/// What each of our moves loses to their shots from out of sight on average, in hp, and with `unseen_seek` what it gives up of
/// the plan, less what our own best shot after it brings; and less the one that loses least.
pub fn risks(t: &Tracker, pb: &Playbook, shots: Option<&Shots>) -> Option<[f32; GOS]> {
    let d = t.dark.as_ref().filter(|_| pb.unseen_price > 0.0 || pb.unseen_near > 0.0)?;
    if let Some(worth) = STILL.get().filter(|_| !pb.unseen_still.is_empty() && t.engine.map.name == ODDS[0].0).and_then(|w| d.counted(w)) {
        let best = worth.iter().flatten().copied().fold(f32::MIN, f32::max);
        return Some(worth.map(|x| x.map_or(1000.0, |x| best - x)));
    }
    let mut hp = d.risk_hp()?;
    if pb.unseen_seek > 0.0 {
        // (slowed or stunned: the danger alone)
        let gives = d.nudge().map_or([None; GOS], |n| n.1);
        hp.iter_mut().zip(gives).for_each(|(x, g)| if let (Some(x), Some(g)) = (x.as_mut(), g) { *x += g * pb.unseen_seek as f32 });
    }
    if let Some(b) = shots {
        hp.iter_mut().zip(&b.aims).for_each(|(x, a)| if let (Some(x), Some(a)) = (x.as_mut(), a) { *x -= b.damage * (a.1 - pb.unseen_fire as f32).max(0.0) });
    }
    let least = hp.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(hp.map(|x| x.map_or(1000.0, |x| x - least)))
}

/// The hp each of our moves surely loses to what they have in the air already: `risks` only knows what is not fired yet.
pub fn in_the_air(t: &Tracker, s: &State) -> [i32; GOS] {
    let air = t.dark.as_ref().map_or(Vec::new(), |d| d.t.facts.air(&t.engine, s, t.me));
    std::array::from_fn(|g| air.iter().filter(|a| a.out[g] == Some(false)).map(|a| a.hp).sum())
}

/// The turn to play of these (each with its share of the lines and its result): among the moves with `near` of the lines of the most
/// searched one that by the search's own results lose less than they save, the one that saves the most, if that is enough to count;
/// with what is searched most of its attacks. What `air` surely hits it with counts beside the risk. None: the search's own.
pub fn safer(turns: &[(RawTurn, f32, f32)], risks: &[f32; GOS], air: &[i32; GOS], near: f32, worth: f32) -> Option<usize> {
    let mut lines = [0.0f32; GOS];
    let mut most: [Option<usize>; GOS] = [None; GOS];
    for (i, a) in turns.iter().enumerate() {
        let go = go_of(&a.0);
        lines[go] += a.1;
        if most[go].map_or(true, |k| a.1 > turns[k].1) {
            most[go] = Some(i);
        }
    }
    let first = (0..GOS).max_by(|a, b| lines[*a].total_cmp(&lines[*b]))?;
    let had = turns[most[first]?].2;
    let saves = |g: usize| risks[first] + air[first] as f32 - risks[g] - air[g] as f32;
    let good = |g: &usize| lines[*g] >= near * lines[first] && saves(*g) >= COUNTS && most[*g].is_some_and(|i| turns[i].2 + worth * saves(*g) >= had);
    (0..GOS).filter(good).max_by(|a, b| saves(*a).total_cmp(&saves(*b))).and_then(|g| most[g])
}

/// What the other takes of a setup it has on us right after a turn out of its sight, by whether it sees us then: songbird, 473 games, hp we lost in 5 ticks
/// more than without one, for each hp of the setup (`bin/hidopen`). Not in its sight and slowed by its frost (`bin/hidfrost`, 260 such steps): less.
const TAKES: f32 = 1.1;
const TAKES_HIDDEN: f32 = 0.5;
const TAKES_SLOWED: f32 = 0.2;
/// So many hp less open are a reason for another move.
const OPEN: f32 = 1.0;
/// The share of the lines from which on a turn's result is one.
const KNOWN: f32 = 0.01;
/// What a hp of the search is worth out of sight, and its value of a hp.
const SEARCH: f32 = 0.21 * 100.0;

/// The attack of a turn, by its place in the rules' table.
fn attack_of(turn: &RawTurn) -> Option<u8> {
    match turn.attack {
        AttackIn::Named { attack, .. } => Some(attack),
        _ => None,
    }
}

/// What each of these turns leaves open to the other on average, in hp (None: we can't move so). None: no lists.
pub fn opened(t: &Tracker, pb: &Playbook, s: &State, turns: &[RawTurn]) -> Option<Vec<Option<f32>>> {
    let d = t.dark.as_ref().filter(|_| !pb.unseen_open.is_empty())?;
    let packs = setups(&t.engine.map.name)?.get()?;
    let [_, push, frost] = weapons(&t.engine);
    let after = stands(&t.engine, d.t.m, s, t.me, turns);
    let open = d.openings(packs, &after, [push, frost].map(|w| s.fighters[1 - t.me].cd_attack[w]));
    Some(open.iter().zip(after).map(|(o, x)| Some(TAKES * o.as_ref()?.seen + hidden_takes(x?.1 .0[1] as i32) * o.as_ref()?.hidden)).collect())
}

/// By what our step waits for after the turn: more than a tick is a slowed one.
fn hidden_takes(step: i32) -> f32 {
    if step > 1 { TAKES_SLOWED } else { TAKES_HIDDEN }
}

/// For each of these moves what it only puts off: on a frost of theirs that is still to go off we will have to leave it, for what that opens then as it does
/// now, or take the hit. (Without this it stood hidden on a frost until it went off 31 times in 200 games, the bot without the switch 8 times.)
fn put_off(t: &Tracker, pb: &Playbook, s: &State, goes: &[usize]) -> Vec<f32> {
    let (e, me) = (&t.engine, &s.fighters[t.me]);
    let lie: Vec<_> = s.areas().iter().filter(|b| b.owner as usize != t.me && b.explodes_tick > s.tick).collect();
    let Some(d) = t.dark.as_ref().filter(|_| !lie.is_empty()) else { return vec![0.0; goes.len()] };
    let hit = |g: usize| {
        let at = d.t.m.tile(d.t.m.alone(d.t.m.tile_at(me.pos), g));
        lie.iter().filter(|b| e.map.in_blast(b.pos, b.radius, at)).map(|b| b.damage as f32).fold(0.0, f32::max)
    };
    let out: Vec<usize> = (0..GOS).filter(|g| hit(*g) == 0.0).collect();
    let open = opened(t, pb, s, &out.iter().map(|g| turn_of(*g)).collect::<Vec<_>>()).unwrap_or_default();
    let Some(least) = open.iter().flatten().copied().reduce(f32::min) else { return vec![0.0; goes.len()] };
    goes.iter().map(|g| least.min(hit(*g))).collect()
}

/// The same for a board as it is: what the best setup that is on for the other brings it on average. (For checks: `bin/hidbot --opens`.)
pub fn open_on(e: &Engine, s: &State, me: usize) -> Option<f32> {
    let gain = setups(&e.map.name)?.get()?.iter().filter_map(|p| p.on(s, 1 - me).map(|on| p.win(on))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
    Some(gain * if sees { TAKES } else { hidden_takes(s.fighters[me].cd_move) })
}

/// The turn to play in place of `had`, out of the other's sight, if one leaves it `OPEN` hp less and is the better one with what the search says of
/// both, their shots in the air and those it may fire from where we can't see it, the pads and the closing zone. A push of ours stays: what it is to
/// bring only the search knows, and it goes where it leaves us open. (The first form took these for bad steps and held us back from the closing zone:
/// 78-103-19 against the bot without it, with 4 pushes from out of sight landed against 27, and 3.4 hp more a game lost to the zone.)
pub fn closed(t: &Tracker, pb: &Playbook, s: &State, turns: &[(RawTurn, f32, f32)], had: &RawTurn) -> Option<usize> {
    let push = |a: u8| matches!(t.engine.rules.attacks[a as usize].kind, AttackKind::Burst { .. });
    if attack_of(had).is_some_and(push) {
        return None;
    }
    // (of the turns with the same move and weapon the most searched, and the one we had)
    let mut most: Vec<usize> = vec![turns.iter().position(|x| x.0 == *had)?];
    let like = |a: &RawTurn, b: &RawTurn| go_of(a) == go_of(b) && attack_of(a) == attack_of(b);
    // (a turn without a line has a result of 0, which is not a level game but nothing known: taken as one, those looked best whenever we were behind)
    for (i, a) in turns.iter().enumerate().filter(|x| x.1 .1 > 0.0) {
        match most.iter().position(|k| like(&turns[*k].0, &a.0)) {
            None => most.push(i),
            Some(k) if k > 0 && a.1 > turns[most[k]].1 => most[k] = i,
            _ => {}
        }
    }
    let open = opened(t, pb, s, &most.iter().map(|i| turns[*i].0).collect::<Vec<_>>())?;
    let dark = t.dark.as_ref()?;
    let (risk, map, air) = (dark.risk_hp()?, dark.pads_and_zone()?, in_the_air(t, s));
    let all: f32 = turns.iter().map(|x| x.1).sum();
    let late = put_off(t, pb, s, &most.iter().map(|i| go_of(&turns[*i].0)).collect::<Vec<_>>());
    let worth: Vec<Option<(f32, f32)>> = most.iter().zip(open.iter().zip(late)).map(|(i, (open, late))| {
        let g = go_of(&turns[*i].0);
        let ([pads, zone], open) = (map[g]?, (*open)? + late);
        // (hardly looked at: its result counts as no better than that of the one we had)
        let found = if turns[*i].1 < KNOWN * all { turns[*i].2.min(turns[most[0]].2) } else { turns[*i].2 };
        Some((open, SEARCH * found + pads - open - risk[g]? - air[g] as f32 - zone))
    }).collect();
    less_open(&worth).map(|k| most[k])
}

/// Of turns with what each leaves open and what it is worth with that: the best one that leaves `OPEN` less than the first, if it is better.
fn less_open(turns: &[Option<(f32, f32)>]) -> Option<usize> {
    let (left, worth) = (*turns.first()?)?;
    let good = turns.iter().enumerate().filter_map(|(k, x)| x.map(|x| (k, x))).filter(|(_, x)| x.0 + OPEN <= left && x.1 > worth);
    good.max_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map(|x| x.0)
}

/// Less hp than this is no reason to play another move.
const COUNTS: f32 = 0.05;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_risk_of_the_moves_about_as_good() {
        let (mut risks, mut air) = ([0.0; GOS], [0; GOS]);
        (risks[1], risks[2], risks[3]) = (1.0, 0.4, 0.0);
        let turn = |d: u8| RawTurn::step(d);
        let turns = [(turn(0), 0.5, 0.0), (turn(1), 0.3, 0.0), (turn(2), 0.05, 0.0), (turn(3), 0.15, 0.0)];
        // (two steps have no risk: one with a third of the lines of the first, one with a tenth)
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), Some(3));
        assert_eq!(safer(&turns, &risks, &air, 0.5, 0.01), Some(1));
        assert_eq!(safer(&turns, &risks, &air, 0.9, 0.01), None);
        // (what it saves is less than the search says it loses)
        let mut worse = turns;
        worse[3].2 = -0.011;
        assert_eq!(safer(&worse, &risks, &air, 0.25, 0.01), Some(1));
        // (a shot in the air hits it there)
        air[4] = 12;
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), Some(1));
        risks[1] = 0.04;
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), None);
        // (it hits the first of the search too: out of there)
        air[1] = 12;
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), Some(1));
    }

    #[test]
    fn a_turn_that_leaves_less_open() {
        // (the third is safer still, but far worse by all the rest)
        assert_eq!(less_open(&[Some((6.0, -6.0)), Some((1.0, -1.5)), Some((0.0, -9.0))]), Some(1));
        // less than a hp
        assert_eq!(less_open(&[Some((1.9, -1.9)), Some((1.0, 0.0))]), None);
        // nothing better, or no move
        assert_eq!(less_open(&[Some((6.0, -6.0)), Some((1.0, -13.0)), None]), None);
        assert_eq!(less_open(&[None, Some((1.0, 0.0))]), None);
    }

    #[test]
    fn a_blind_shot_from_where_the_move_ends() {
        let mut aims = [None; GOS];
        (aims[0], aims[3]) = (Some(([2, -1], 0.05)), Some(([-3, 4], 0.2)));
        let s = Shots { gun: 1, damage: 12.0, aims };
        assert_eq!(s.fired(RawTurn::IDLE, [5, 5], 0.06), None);
        let (go, d) = (turn_of(3), DIR_VEC[2]);
        let shot = |at: P| AttackIn::Named { attack: 1, target: TargetIn::Tile(at) };
        assert_eq!(s.fired(go, [5, 5], 0.06), Some(RawTurn { attack: shot([5 + d[0] - 3, 5 + d[1] + 4]), ..go }));
        // a frost of the search's own stays, a shot of its own is aimed better
        assert_eq!(s.fired(RawTurn { attack: AttackIn::Named { attack: 0, target: TargetIn::Tile([1, 1]) }, ..go }, [5, 5], 0.06), None);
        assert!(s.fired(RawTurn { attack: shot([1, 1]), ..go }, [5, 5], 0.06).is_some());
    }
}

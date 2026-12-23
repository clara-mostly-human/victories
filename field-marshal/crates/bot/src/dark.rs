//! Turns out of the other's sight: the risk of each of our moves (`victris_engine::unseen`) in the search's choice.
//!
//! Playbook, all off by default, on the maps in `ODDS`:
//! - `unseen_open`: a folder with the setups lists of the map (`setuppack`: MAP-12hp.pack, MAP-5hp.pack; with FOLDER@MARK MAP-5hp-MARK.pack, and MAP-12hp-MARK.pack where there is one), a switch of its own. The search chooses as without
//!   it; only where another move's cheapest way on costs `OPEN` hp less, in setups on that list it leaves the other over where that can be then,
//!   shots from out of sight, frost and the zone, and it is the better one with all else we know of it, that one is played (`closed`). On 120 songbird games our hidden moves left it 35 hp of such setups a game, it takes
//!   nearly all it sees (22 hp lost for one of 19), and 1.02 hp was really open for each hp said, over all 204,000 moves there were
//!   (`bin/hidopen`). Changing a move where it is 1 hp less makes that 19 hp, with 5 other moves a game.
//! - `unseen_goals`: with `unseen_open`, what a way brings comes off its price: the pads, finding the other or looking out by the plan, and meeting it with the
//!   better dash (`victris_engine::seek` has them move by move, `victris_engine::route` over whole ways).
//! - `unseen_price`: every hp a move loses on average to the other's shots from out of sight, over the next ticks, costs it this
//!   much of the network's value. A hp is worth about 0.01; at 800 lines the search hardly notices that much.
//! - `unseen_near`: the moves with at least this share of the lines of the most searched one can be played in its place: the one that
//!   saves the most hp, if by the search's own results it doesn't lose more than that (`unseen_worth` of the value for a hp, 0.01).
//!   Of a hp the search says a move out of sight is better than another 0.21 comes in the next 20 ticks (0.14 to 0.28, 6,600 moves picked by
//!   chance and played on, `bin/hidroll`). 0.05 for `unseen_worth` counts it so.
//! - `unseen_seek`: with either, what a move gives up of going after the other or exploring, and of meeting it again with the dash ready
//!   (`victris_engine::seek`), counts beside its risk, hp for hp times this.
//!   These three together won 192-142-26 on columns against the bot without them (800 lines, Dec 23).

use crate::policy::Playbook;
use crate::tracker::Tracker;
use std::sync::mpsc::{channel, Receiver};
use std::sync::OnceLock;
use std::time::Instant;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, MoveMap, GOS};
use victris_engine::stayout::go_of;
use victris_engine::geom::{DIR_VEC, P};
use victris_engine::rules::AttackKind;
use victris_engine::state::State;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::observe::can_see;
use victris_engine::openings::stands;
use victris_engine::route::{Parts, Takes, Way};
use victris_engine::pvsearch::Rank;
use victris_engine::setupbook::{weapons, Waits};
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

/// The setups lists, by map as in `ODDS`.
static SETUPS: [OnceLock<Vec<Pack>>; ODDS.len()] = [const { OnceLock::new() }; ODDS.len()];

fn setups(map: &str) -> Option<&'static OnceLock<Vec<Pack>>> {
    ODDS.iter().zip(&SETUPS).find(|x| x.0 .0 == map).map(|x| x.1)
}

/// Reads the files the playbook names that aren't read yet. A setups list that can't be read: what is wrong with it, and the bot plays without (`ways` finds none).
pub fn settle(pb: &Playbook, e: &Engine) -> Result<(), String> {
    if let Some(slot) = setups(&e.map.name).filter(|_| !pb.unseen_open.is_empty()) {
        let (folder, mark) = pb.unseen_open.split_once('@').map_or((pb.unseen_open.as_str(), String::new()), |(f, m)| (f, format!("-{m}")));
        let name = format!("{folder}/{}", e.map.name.split('-').next().unwrap_or(""));
        if slot.get().is_none() {
            let read = |file: String| {
                std::fs::read(&file).map_err(|x| x.to_string()).and_then(|b| Pack::from_bytes(e, &b)).map_err(|x| format!("{file}: {x}"))
            };
            // (not every newer list of 5 hp and more has one of 12 hp and more beside it)
            let most = Some(format!("{name}-12hp{mark}.pack")).filter(|f| std::path::Path::new(f).exists()).unwrap_or(format!("{name}-12hp.pack"));
            let packs = [most, format!("{name}-5hp{mark}.pack")].into_iter().map(read).collect::<Result<Vec<Pack>, String>>()?;
            // (another thread may have been quicker with the same files)
            let _ = slot.set(packs);
        }
    }
    Ok(())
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

/// What each of our moves loses to their shots from out of sight on average, in hp, and with `unseen_seek` what it gives up of
/// the plan; and less the one that loses least.
pub fn risks(t: &Tracker, pb: &Playbook) -> Option<[f32; GOS]> {
    let d = t.dark.as_ref().filter(|_| pb.unseen_price > 0.0 || pb.unseen_near > 0.0)?;
    let mut hp = d.risk_hp()?;
    if pb.unseen_seek > 0.0 {
        // (slowed or stunned: the danger alone)
        let gives = d.nudge().map_or([None; GOS], |n| n.1);
        hp.iter_mut().zip(gives).for_each(|(x, g)| if let (Some(x), Some(g)) = (x.as_mut(), g) { *x += g * pb.unseen_seek as f32 });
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

/// What the other takes of a setup it has on us right after a turn out of its sight.
const TAKES: Takes = Takes::SONGBIRD;
/// So many hp less are a reason for another move.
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
    Some(open.iter().zip(after).map(|(o, x)| {
        let (o, step) = (o.as_ref()?, x?.1 .0[1] as i32);
        Some(TAKES.of(true, step) * o.seen + TAKES.of(false, step) * o.hidden)
    }).collect())
}

/// What [`ways`]'s prices are made of, for the programs that look at the rule.
pub fn parts(t: &Tracker, pb: &Playbook, s: &State, turns: &[RawTurn]) -> Option<Vec<Option<(Way, Parts)>>> {
    let d = t.dark.as_ref().filter(|_| !pb.unseen_open.is_empty())?;
    let packs = setups(&t.engine.map.name)?.get()?;
    let [_, push, frost] = weapons(&t.engine);
    let after = stands(&t.engine, d.t.m, s, t.me, turns);
    d.priced(packs, s, t.me, &after, [push, frost].map(|w| s.fighters[1 - t.me].cd_attack[w]), TAKES, pb.unseen_goals)
}

/// How we stand after a turn: where, and what everything waits for (`openings::stands`).
type Stand = Option<(P, (Waits, i32))>;

/// The cheapest way on over the next turns after each of these turns, with what the way costs (`Unseen::ways`). None: no lists.
pub fn ways(t: &Tracker, pb: &Playbook, s: &State, turns: &[RawTurn], goals: bool) -> Option<Vec<Option<Way>>> {
    let d = t.dark.as_ref().filter(|_| !pb.unseen_open.is_empty())?;
    d.ways(setups(&t.engine.map.name)?.get()?, s, t.me, &stands(&t.engine, d.t.m, s, t.me, turns), their_waits(d, s, t.me), TAKES, goals)
}

/// What their push and frost wait for, as far as we know.
fn their_waits(d: &Unseen, s: &State, me: usize) -> [i32; 2] {
    let [_, push, frost] = weapons(d.t.e);
    [push, frost].map(|w| s.fighters[1 - me].cd_attack[w])
}

/// The ways on for `closed`, worked out beside the search: after it they took 5 to 20 ms more than the move had, now and then 70.
pub struct Ahead {
    after: Vec<Stand>,
    /// each way as soon as it is there, by its place in `after`
    ways: Receiver<(usize, Way)>,
}

/// Begins to work out the ways on after every turn there is: each move bare and with each weapon that is ready. (Where a weapon is aimed makes no difference to how we
/// stand.) None: the rule is off, or no lists.
pub fn ahead(t: &Tracker, pb: &Playbook, s: &State) -> Option<Ahead> {
    let d = t.dark.as_ref().filter(|_| !pb.unseen_open.is_empty())?;
    let packs = setups(&t.engine.map.name)?.get()?;
    let after = all_stands(&t.engine, d.t.m, s, t.me);
    let (send, ways) = channel();
    let (d, s, me, goals, from, rank) = (d.clone(), *s, t.me, pb.unseen_goals, after.clone(), Rank::mine());
    std::thread::Builder::new().name("ways on".into()).spawn(move || {
        rank.take();
        // (when the turn is sent nobody asks any more)
        d.ways_told(packs, &s, me, &from, their_waits(&d, &s, me), TAKES, goals, |i, way| send.send((i, way)).is_ok());
    }).ok()?;
    Some(Ahead { after, ways })
}

/// How we can stand after our turn, each way to stand once: first the bare moves, then those with a shot, a frost and a push.
fn all_stands(e: &Engine, m: &MoveMap, s: &State, me: usize) -> Vec<Stand> {
    let bare: Vec<RawTurn> = (0..GOS).map(turn_of).collect();
    let mut all = stands(e, m, s, me, &bare);
    let [gun, push, frost] = weapons(e);
    // (frost needs a tile that it can be thrown to)
    let armed: Vec<RawTurn> = [gun, frost, push].iter().filter(|a| s.fighters[me].cd_attack[**a] == 0).flat_map(|a| {
        all.iter().zip(&bare).filter_map(|(x, turn)| Some((x.as_ref()?.0, turn))).flat_map(|(at, turn)| {
            DIR_VEC.map(|d| RawTurn { attack: AttackIn::Named { attack: *a as u8, target: TargetIn::Tile([at[0] + d[0], at[1] + d[1]]) }, ..*turn })
        })
    }).collect();
    all.extend(stands(e, m, s, me, &armed));
    let mut out: Vec<Stand> = Vec::new();
    all.into_iter().filter(Option::is_some).for_each(|x| if !out.contains(&x) { out.push(x) });
    out
}

impl Ahead {
    /// The ways on from where we stand after each turn asked for, those that are there by `until` (None: however long it takes). A stand it had not thought of has none.
    fn of(self, stands: &[Stand], until: Option<Instant>) -> Vec<Option<Way>> {
        let asked: Vec<Option<usize>> = stands.iter().map(|x| self.after.iter().position(|a| x.is_some() && a == x)).collect();
        let mut ways = vec![None; self.after.len()];
        while asked.iter().flatten().any(|i| ways[*i].is_none()) {
            let next = match until {
                Some(u) => self.ways.recv_timeout(u.saturating_duration_since(Instant::now())).ok(),
                None => self.ways.recv().ok(),
            };
            let Some((i, way)) = next else { break };
            ways[i] = Some(way);
        }
        asked.into_iter().map(|i| ways[i?]).collect()
    }
}

/// What the best setup that is on for the other on a board brings it on average, in hp. (For checks: `bin/hidbot --opens`.)
pub fn open_on(e: &Engine, s: &State, me: usize) -> Option<f32> {
    let packs = setups(&e.map.name)?.get()?;
    let gain = packs.iter().filter_map(|p| p.on(s, 1 - me).map(|on| p.win(on))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
    Some(gain * TAKES.of(sees, s.fighters[me].cd_move))
}

/// The turn to play in place of `had`, out of the other's sight, if its cheapest way on over the next turns costs `OPEN` hp less (`Unseen::ways`: open setups,
/// their shots in the air and those it may fire from where we can't see it, the closing zone, less what the pads on the way bring) and it is the better one with
/// what the search says of both. A push of ours stays: what it is to
/// bring only the search knows, and it goes where it leaves us open. (The first form took these for bad steps and held us back from the closing zone:
/// 78-103-19 against the bot without it, with 4 pushes from out of sight landed against 27, and 3.4 hp more a game lost to the zone.)
/// `ahead`: the ways on where they are worked out already, waited for until the time beside it; else they are worked out here.
pub fn closed(t: &Tracker, pb: &Playbook, s: &State, turns: &[(RawTurn, f32, f32)], had: &RawTurn, ahead: Option<(Ahead, Option<Instant>)>) -> Option<usize> {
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
    let asked: Vec<RawTurn> = most.iter().map(|i| turns[*i].0).collect();
    let ways = match ahead {
        Some((a, until)) => a.of(&stands(&t.engine, t.dark.as_ref()?.t.m, s, t.me, &asked), until),
        None => ways(t, pb, s, &asked, pb.unseen_goals)?,
    };
    let all: f32 = turns.iter().map(|x| x.1).sum();
    let worth: Vec<Option<(f32, f32)>> = most.iter().zip(ways).map(|(i, way)| {
        let way = way?;
        // (hardly looked at: its result counts as no better than that of the one we had)
        let found = if turns[*i].1 < KNOWN * all { turns[*i].2.min(turns[most[0]].2) } else { turns[*i].2 };
        // (a pad is no reason to leave the search's move, only one to stay with it: going for the pads by itself the rule played 20 moves a game otherwise, not 9)
        Some((way.all + if pb.unseen_goals { 0.0 } else { way.brings }, SEARCH * found - way.all))
    }).collect();
    // (a turn nearer to a goal is worth less than a hp: following the plan through moves this much better won 1.8 hp in 20 ticks a hidden stretch)
    less_open(&worth, if pb.unseen_goals { COUNTS } else { OPEN }).map(|k| most[k])
}

/// Of turns with what each leaves open and what it is worth with that: the best one that leaves `by` less than the first, if it is better.
fn less_open(turns: &[Option<(f32, f32)>], by: f32) -> Option<usize> {
    let (left, worth) = (*turns.first()?)?;
    let good = turns.iter().enumerate().filter_map(|(k, x)| x.map(|x| (k, x))).filter(|(_, x)| x.0 + by <= left && x.1 > worth);
    good.max_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map(|x| x.0)
}

/// Less hp than this is no reason to play another move.
const COUNTS: f32 = 0.05;

#[cfg(test)]
mod tests {
    use super::*;

    /// However a turn is aimed, we stand after it as one of `all_stands` says: the ways on are worked out for all there is.
    #[test]
    fn every_way_to_stand() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |_| true);
        let mut s = e.new_match(3);
        let mut seen = 0;
        for k in 0..60u32 {
            let all = all_stands(&e, &m, &s, 0);
            let mut turns = Vec::new();
            for g in 0..GOS {
                turns.push(turn_of(g));
                for attack in 0..e.rules.attacks.len() as u8 {
                    for tile in m.tiles.iter().step_by(3) {
                        turns.push(RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(m.tile(*tile)) }, ..turn_of(g) });
                    }
                }
            }
            for x in stands(&e, &m, &s, 0, &turns).into_iter().filter(Option::is_some) {
                assert!(all.contains(&x), "tick {k}: {x:?} is not among {all:?}");
                seen += 1;
            }
            // (each fighter goes on with a move and now and then a weapon)
            let next = |i: u32| turns[((k * 7919 + i * 104729) as usize * 31) % turns.len()];
            e.step(&mut s, &[next(1), next(2)]);
        }
        assert!(seen > 10_000);
    }

    /// The turn is sent on time however long the ways on take: a way that isn't there when the move's time is over is left out.
    /// (They were worked out after the search once: on pillars one hidden move in fifteen took over 480 ms where it had 450.)
    #[test]
    fn a_slow_way_on_does_not_hold_up_the_turn() {
        use std::time::Duration;
        let stand = |x: i32| -> Stand { Some(([x, 1], ([0; 6], 0))) };
        let way = |all: f32| Way { all, ..Way::default() };
        let (send, ways) = channel();
        let slow = std::thread::spawn(move || {
            send.send((0, way(1.0))).unwrap();
            std::thread::sleep(Duration::from_secs(2));
            // (nobody listens any more: `ways_told` stops on that)
            assert!(send.send((1, way(2.0))).is_err());
        });
        let ahead = Ahead { after: vec![stand(0), stand(1)], ways };
        let begun = Instant::now();
        let got = ahead.of(&[stand(1), stand(0), None, stand(9)], Some(begun + Duration::from_millis(50)));
        assert!(begun.elapsed() < Duration::from_secs(1), "it waited {:?} for a turn that had 50 ms", begun.elapsed());
        assert_eq!(got, [None, Some(way(1.0)), None, None]);
        slow.join().unwrap();
    }

    /// Without a clock, in games by the number of lines, it waits for all of them.
    #[test]
    fn without_a_clock_no_way_on_is_left_out() {
        let (send, ways) = channel();
        let way = Way { all: 3.0, ..Way::default() };
        let slow = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            send.send((0, way)).unwrap();
        });
        let stand: Stand = Some(([4, 4], ([0; 6], 0)));
        assert_eq!(Ahead { after: vec![stand], ways }.of(&[stand], None), [Some(way)]);
        slow.join().unwrap();
    }

    /// A bot whose setups lists aren't there says which file it is and goes on without them.
    #[test]
    fn lists_that_are_missing() {
        let pb = Playbook { unseen_open: "/nowhere@x".into(), ..Playbook::default() };
        for (map, file) in [("columns-21", "/nowhere/columns-12hp.pack: "), ("pillars-21", "/nowhere/pillars-12hp.pack: ")] {
            assert!(settle(&pb, &Engine::shipped(map)).unwrap_err().starts_with(file));
        }
        // (a list of 12 hp and more with the mark goes before the one without)
        let folder = std::env::temp_dir().join(format!("setups-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("columns-12hp-x.pack"), b"no pack").unwrap();
        let pb = Playbook { unseen_open: format!("{}@x", folder.display()), ..pb };
        let what = settle(&pb, &Engine::shipped("columns-21")).unwrap_err();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(what.contains("columns-12hp-x.pack: "), "{what}");
        assert_eq!(settle(&pb, &Engine::shipped("arena-21")), Ok(()));
        assert_eq!(settle(&Playbook::default(), &Engine::shipped("columns-21")), Ok(()));
    }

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
        assert_eq!(less_open(&[Some((6.0, -6.0)), Some((1.0, -1.5)), Some((0.0, -9.0))], OPEN), Some(1));
        // less than a hp
        assert_eq!(less_open(&[Some((1.9, -1.9)), Some((1.0, 0.0))], OPEN), None);
        // nothing better, or no move
        assert_eq!(less_open(&[Some((6.0, -6.0)), Some((1.0, -13.0)), None], OPEN), None);
        assert_eq!(less_open(&[None, Some((1.0, 0.0))], OPEN), None);
    }
}

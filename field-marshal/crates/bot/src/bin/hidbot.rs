//! hidbot: what songbird's shots from out of sight cost the whole bot, with a playbook's switches and without.
//!
//!   hidbot LIST DIR --book A.json --book B.json [--iters 800] [--turns 5] [--every 10] [--games N] [--threads 3] > OUT
//!
//! --map: the map of the games (columns-21). LIST has a line for each game: id, our seat. From hidden turns of real games (every tenth of those in which our fighter does
//! not see songbird) the bot plays our side with each book, search and all, from the same board and what our side was told up to
//! it. Songbird's turns are the recorded ones: it does not see us, so nothing we do changes them. That holds until either pair,
//! the real one or the one played on, sees each other: from then on only shots fired before it count, for five more ticks.
//! A line for each: game, tick, turns since last seen, book, hp lost to such shots, how many hit, how many were fired, turns
//! played, the first move, the pads we took, the ticks since each of the first shots hit, the hp the pads gave us.
//!
//! With --price nothing is played on: for such turns of the real games (--who NAME: all games of LIST, from both sides whose opponent's name begins
//! so) what the search, the danger and the plan of the first book say of the move that was made beside the others, and what came of it. A line for
//! each: game and side, tick, turns since last seen, the move, the search's first; the search's hp (by 100 of its value) of the move made, of all by
//! their lines, of the first and of the best with 2% of the lines, the share of the lines of the move made; the hp of the danger of the move made,
//! of all on average and of the safest; the same of what each gives up of the plan; our hp less theirs won in 5, 10, 20 and 40 ticks; whether the
//! plan is to track; how the two stand (`Unseen::stand`); what each gives up of the next time in sight; and
//! how many moves a shot or blast of theirs in the air hits, and how many of theirs there are (seen by us or not);
//! the moves hit as far as our side knows, and the hp the move made loses to them as far as it knows and in truth.
//!
//! With --opens nothing is played on either: for such turns the move of the first book without its `unseen_open` and with it, both beside songbird's own turn.
//! A line for each: game, tick, turns since last seen; for the one and then the other: the move, what it leaves open as said and as it was, the hp of danger
//! and what it takes on the tick; and the search's hp of the other less that of the one. Then for every move the search of the first looked at: the move, its
//! share of the lines, the search's hp, what it leaves open as said and as it was, the hp of danger and what surely hits it in the air.
//!
//! --blind: for the turns out of sight the hp that shots from out of sight take by the picture where we really stood in each of the next five turns, and what shots fired
//! out of our sight really took by going too late out of their way in it: game and side, turn, turns since last seen, how far apart they really are, for how long it stays so, and five times both.
//! A line R for each side: the hp of such shots that it could still have got out of the way of. With --aims also a line M for each shot fired out of our sight: game and side, turn, turns since last seen, the hp it took, after how many turns, how far apart, the
//! number of its aim among all from there, and for each of these how much it meets where they think we are, where they would if they knew, how likely `unseen` has it
//! and a star if it hits us where we really stood.
//! With --claims nothing is searched: for the turns really made out of sight (--who NAME: as in --price) what `unseen_open` says their way on costs, what it brings at the pads and
//! what the turn itself costs, the same three for the turn it likes best, then hp lost to hits and to the zone in the next 3, 5 and 8 turns of the real game.
//!
//! With --seen the same for turns in sight and `seen_open`: game, tick; the move of the search and 1 if it goes with an attack, how open it is over all the other's
//! moves and the least of the others on foot, how open it was with the other's own turn; the same three of the move `seen_closed` puts in its place (-1: none), the
//! search's hp of that one less that of its own; milliseconds for it; hp our side lost in the real game's next 8 turns.

use marshal::policy::{decide, pv_forget, watch, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::{visible_events, Event};
use victris_engine::geom::{chebyshev, P};
use victris_engine::movemap::GOS;
use victris_engine::observe::View;
use victris_engine::replay::{parse_replay, Replay};
use victris_engine::rules::AttackKind;
use victris_engine::searcher::go_name;
use victris_engine::seek::Plan;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::RawTurn;

/// Ticks for a shot that is under way to land.
const TAIL: usize = 5;
/// Real turns before the first one played that the search decides too, so that it goes in with a tree as it would.
const BEFORE: usize = 3;

fn book(path: &str, iters: u64) -> (String, Playbook) {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap();
    v["tree_iters"] = Value::from(iters);
    let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
    let b = Playbook::from_json(&name, &v);
    (name, b)
}

/// The game before a turn, for one fighter.
#[derive(Clone)]
struct Now {
    s: State,
    t: Tracker,
    prev: Option<RawTurn>,
    events: Vec<Event>,
}

impl Now {
    fn told(&mut self, i: usize) -> View {
        let e = &self.t.engine;
        let view = View::from_state(e, &self.s, i);
        let told: Vec<Value> = visible_events(e, &self.s, i, &self.events).iter().map(|x| x.to_json(e)).collect();
        self.t.observe(&view, &told, self.prev);
        view
    }

    fn step(&mut self, r: &Replay, i: usize, both: &[RawTurn; 2]) {
        r.engine.step_events(&mut self.s, both, &mut self.events);
        self.prev = Some(both[i]);
    }
}

fn hidden(r: &Replay, s: &State, i: usize) -> bool {
    View::from_state(&r.engine, s, i).enemy.is_none()
}

/// Plays on from turn `at`; `from` is the board a few turns before it, `open` for how many turns the real two don't see each other.
fn play(r: &Replay, i: usize, mut n: Now, at: usize, open: usize, turns: usize, pb: &Playbook) -> String {
    pv_forget();
    let gun = r.engine.rules.attacks.iter().position(|a| a.name == "ranged").unwrap() as u8;
    let (mut shots, mut over, mut first, mut landed) = (Vec::new(), None, String::new(), Vec::new());
    let (mut hp, mut hits, mut played, mut pads, mut healed) = (0, 0, 0, [0, 0], 0);
    for k in n.s.tick as usize.. {
        if n.s.result.is_some() || over.is_some_and(|o| k >= o + TAIL) {
            break;
        }
        if k >= at && over.is_none() && (k >= at + turns.min(open) || !hidden(r, &n.s, i)) {
            over = Some(k);
        }
        let view = n.told(i);
        watch(&n.t, &view, pb);
        let ours = decide(&n.t, &view, pb).turn;
        let mut both = r.ticks.get(k).filter(|_| over.is_none()).map_or([RawTurn::IDLE; 2], |t| t.turns);
        if k >= at {
            both[i] = ours;
            played += over.is_none() as i32;
        }
        if k == at {
            first = go_name(go_of(&ours)).replace(' ', "_");
        }
        let before = n.s.fighters[i].hp;
        n.step(r, i, &both);
        let ended = |id: u32| n.events.iter().any(|x| matches!(x, Event::ProjectileEnd { projectile, reason: "hit", .. } if *projectile == id));
        if shots.iter().any(|(id, _)| ended(*id)) {
            let d: i32 = n.events.iter().filter_map(|x| match x { Event::Hit { target, attack, damage, .. } if *target as usize == i + 1 && *attack == gun => Some(*damage), _ => None }).sum();
            hp += d;
            hits += (d > 0) as i32;
            landed.extend(shots.iter().filter(|x| d > 0 && ended(x.0)).map(|x| x.1 - at));
        }
        for x in n.events.iter().filter(|_| k >= at && over.is_none()) {
            match x {
                Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize == 2 - i => shots.push((*projectile, k)),
                Event::Pickup { fighter, kind, .. } if *fighter as usize == i + 1 => {
                    pads[(kind.name() == "power") as usize] += 1;
                    healed += (n.s.fighters[i].hp - before).max(0) as i32;
                }
                _ => {}
            }
        }
    }
    format!("{hp}\t{hits}\t{}\t{played}\t{first}\t{}\t{}\t{landed:?}\t{healed}", shots.len(), pads[0], pads[1])
}

/// The line of `--price` for the turn made from board `k`.
fn price(r: &Replay, boards: &[State], i: usize, k: usize, n: &mut Now, pb: &Playbook) -> Option<String> {
    pv_forget();
    LAST_ROOT.with(|l| l.borrow_mut().take());
    let view = n.told(i);
    watch(&n.t, &view, pb);
    decide(&n.t, &view, pb);
    let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
    let dark = n.t.dark.as_ref()?;
    let (risk, plan) = (dark.risk_hp()?, dark.plans()?);
    // (as what each gives up of the best)
    let gives = [0, 1].map(|part: usize| plan.1.map(|x| x.map(|x| -x[part])));
    let (mut lines, mut sum) = ([0.0f64; GOS], [0.0f64; GOS]);
    for (turn, visits, result) in &root.acts[i] {
        let g = go_of(turn);
        lines[g] += *visits as f64;
        sum[g] += *visits as f64 * result * 100.0;
    }
    let made = go_of(&r.ticks[k].turns[i]);
    let (all, hp) = (lines.iter().sum::<f64>(), |g: usize| sum[g] / lines[g]);
    if lines[made] == 0.0 || risk[made].is_none() {
        return None;
    }
    let first = (0..GOS).max_by(|a, b| lines[*a].total_cmp(&lines[*b]))?;
    let best = (0..GOS).filter(|g| lines[*g] >= 0.02 * all).map(hp).fold(f64::MIN, f64::max);
    let three = |x: &[Option<f32>; GOS]| {
        let there: Vec<f32> = x.iter().flatten().copied().collect();
        format!("{:.3}\t{:.3}\t{:.3}", x[made].unwrap_or(0.0), there.iter().sum::<f32>() / there.len().max(1) as f32, there.iter().copied().fold(f32::MAX, f32::min))
    };
    let ahead = |k: usize| boards[k.min(boards.len() - 1)].fighters[i].hp - boards[k.min(boards.len() - 1)].fighters[1 - i].hp;
    let came = [5, 10, 20, 40].map(|n| (ahead(k + n) - ahead(k)).to_string()).join("\t");
    let air = marshal::dark::in_the_air(&n.t, &boards[k]);
    let known = marshal::dark::in_the_air(&n.t, &root.root);
    let b = &boards[k];
    let theirs = b.projectiles().iter().filter(|p| p.owner as usize != i).count() + b.areas[..b.n_areas as usize].iter().filter(|a| a.owner as usize != i).count();
    let stand = dark.stand().map(|x| x.to_string()).join("\t");
    Some(format!("{made}\t{first}\t{:.3}\t{:.3}\t{:.3}\t{best:.3}\t{:.4}\t{}\t{}\t{came}\t{}\t{stand}\t{}\t{}\t{}\t{}\t{}\t{}\n", hp(made), sum.iter().sum::<f64>() / all, hp(first), lines[made] / all, three(&risk), three(&gives[0]), (plan.0 == Plan::Track) as u8, three(&gives[1]), air.iter().filter(|x| **x > 0).count(), theirs, known.iter().filter(|x| **x > 0).count(), known[made], air[made]))
}

/// The line of `--opens` for the turn made from board `k`.
fn opens(r: &Replay, i: usize, k: usize, n: &mut Now, pb: &Playbook) -> Option<String> {
    let view = n.told(i);
    let bare = Playbook { unseen_open: String::new(), ..pb.clone() };
    let mut out = Vec::new();
    let mut results = Vec::new();
    let mut all = String::new();
    for pb in [&bare, pb] {
        pv_forget();
        LAST_ROOT.with(|l| l.borrow_mut().take());
        watch(&n.t, &view, pb);
        let turn = decide(&n.t, &view, pb).turn;
        let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
        let g = go_of(&turn);
        let dark = n.t.dark.as_ref()?;
        let on = Playbook { unseen_open: "on".into(), ..bare.clone() };
        let said = marshal::dark::opened(&n.t, &on, &root.root, &[turn])?[0]?;
        let after = |turn: RawTurn| {
            let (mut s, mut both) = (n.s, r.ticks[k].turns);
            both[i] = turn;
            r.engine.step(&mut s, &both);
            s
        };
        let s = after(turn);
        let real = marshal::dark::open_on(&r.engine, &s, i)?;
        if all.is_empty() {
            let (risk, air) = (dark.risk_hp()?, marshal::dark::in_the_air(&n.t, &root.root));
            let lines: f64 = root.acts[i].iter().map(|a| a.1 as f64).sum();
            for g in 0..GOS {
                let of = root.acts[i].iter().filter(|a| go_of(&a.0) == g);
                let (Some(most), Some(risk)) = (of.clone().max_by_key(|a| a.1), risk[g]) else { continue };
                let Some(said) = marshal::dark::opened(&n.t, &on, &root.root, &[most.0])?[0] else { continue };
                let real = marshal::dark::open_on(&r.engine, &after(most.0), i)?;
                all += &format!("\t{g},{:.4},{:.3},{said:.3},{real:.3},{risk:.3},{}", of.map(|a| a.1 as f64).sum::<f64>() / lines, most.2 * 100.0, air[g]);
            }
        }
        results.push(root.acts[i].iter().filter(|a| go_of(&a.0) == g).max_by_key(|a| a.1).map_or(f64::NAN, |a| a.2 * 100.0));
        out.push(format!("{g}\t{said:.3}\t{real:.3}\t{:.3}\t{}", dark.risk_hp()?[g]?, n.s.fighters[i].hp - s.fighters[i].hp));
    }
    Some(format!("{}\t{:.3}{all}\n", out.join("\t"), results[1] - results[0]))
}

/// The line of `--seen` for the turn made from board `k`.
fn seen(r: &Replay, boards: &[State], i: usize, k: usize, n: &mut Now, pb: &Playbook) -> Option<String> {
    let view = n.told(i);
    let bare = Playbook { seen_open: String::new(), ..pb.clone() };
    pv_forget();
    LAST_ROOT.with(|l| l.borrow_mut().take());
    watch(&n.t, &view, &bare);
    let had = decide(&n.t, &view, &bare).turn;
    let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
    let turns: Vec<(RawTurn, u32, f32)> = root.acts[i].iter().map(|a| (a.0, a.1, a.2 as f32)).collect();
    let begun = std::time::Instant::now();
    let other = marshal::dark::seen_closed(&n.t, pb, &root.root, &turns, &had).map(|x| turns[x]);
    let took = begun.elapsed().as_secs_f64() * 1000.0;
    let open = marshal::dark::seen_opens(&n.t, &root.root)?;
    let real = |turn: RawTurn| {
        let (mut s, mut both) = (n.s, r.ticks[k].turns);
        both[i] = turn;
        r.engine.step(&mut s, &both);
        marshal::dark::gain_on(&r.engine, &s, i)
    };
    let g = go_of(&had);
    let result = turns.iter().find(|x| x.0 == had).map_or(f32::NAN, |x| x.2);
    let lost = n.s.fighters[i].hp - boards[(k + 8).min(boards.len() - 1)].fighters[i].hp;
    let new = match other {
        Some((turn, _, q)) => format!("{}\t{:.3}\t{:.3}\t{:.3}", go_of(&turn), open[go_of(&turn)]?, real(turn)?, (q - result) * 100.0),
        None => "-1\t0\t0\t0".into(),
    };
    let least = open.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(format!("{g}\t{}\t{:.3}\t{least:.3}\t{:.3}\t{new}\t{took:.2}\t{lost}\n", (had.attack != RawTurn::IDLE.attack) as u8, open.get(g).copied().flatten().unwrap_or(-1.0), real(had)?))
}

/// The line of `--claims` for the turn really made from board `k`: what `unseen_open` says its way on costs, what the cheapest turn's does, what both ways bring at the
/// pads, and what hits and the zone really cost us 3, 5 and 8 turns on, with the hits by themselves that came after a setup was open.
fn claims(r: &Replay, boards: &[State], i: usize, k: usize, n: &mut Now, pb: &Playbook) -> Option<String> {
    n.told(i);
    let mut turns = vec![r.ticks[k].turns[i]];
    turns.extend((0..GOS).map(victris_engine::movemap::turn_of));
    let ways = marshal::dark::ways(&n.t, pb, &n.s, &turns, false)?;
    let made = ways[0].as_ref()?;
    let least = ways.iter().flatten().min_by(|a, b| (a.all - a.brings).total_cmp(&(b.all - b.brings)))?;
    let (mut s, mut events, mut lost, mut came) = (boards[k], Vec::new(), [0, 0], Vec::new());
    for on in 0..8 {
        if let Some(t) = r.ticks.get(k + on).filter(|_| s.result.is_none()) {
            r.engine.step_events(&mut s, &t.turns, &mut events);
            for x in &events {
                match x {
                    Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target as usize == i + 1 => lost[0] += *damage,
                    Event::ZoneDamage { fighter, damage } if *fighter as usize == i + 1 => lost[1] += *damage,
                    _ => {}
                }
            }
        }
        if [2, 4, 7].contains(&on) {
            came.push(format!("{}\t{}", lost[0], lost[1]));
        }
    }
    let gone = |x: &victris_engine::route::Way| format!("{:.2}\t{:.2}\t{:.2}", x.all, x.brings, x.first);
    Some(format!("{}\t{}\t{}\n", gone(made), gone(least), came.join("\t")))
}

/// A shot fired out of our sight: in which turn, from where and which way, the hp it took and after how many turns.
struct Blind {
    id: u32,
    turn: usize,
    from: P,
    dir: P,
    took: i32,
    flew: usize,
}

/// The lines of `--blind` for the turns out of sight of a game, `every` so many: what the picture says shots from out of sight take where we really stood in each of the
/// next five turns, and what shots fired out of our sight really took.
fn blind(r: &Replay, boards: &[State], i: usize, open: &[usize], every: usize, id: &str, pb: &Playbook, aims: bool) -> String {
    let (mut s, mut events, mut shots) = (boards[0], Vec::new(), Vec::<Blind>::new());
    for (k, t) in r.ticks.iter().enumerate().take(boards.len() - 1) {
        r.engine.step_events(&mut s, &t.turns, &mut events);
        let hit = events.iter().find_map(|x| match x { Event::Hit { target, attack, damage, .. } if *target as usize == i + 1 && matches!(r.engine.rules.attacks[*attack as usize].kind, AttackKind::Projectile { .. }) => Some(*damage), _ => None });
        for x in &events {
            match x {
                Event::ProjectileSpawn { projectile, owner, pos, target, .. } if *owner as usize == 2 - i && open[k] > 0 => {
                    shots.push(Blind { id: *projectile, turn: k, from: *pos, dir: [target[0] - pos[0], target[1] - pos[1]], took: 0, flew: 0 });
                }
                Event::ProjectileEnd { projectile, reason: "hit", .. } if s.fighters[i].hp < boards[k].fighters[i].hp => {
                    shots.iter_mut().filter(|x| x.id == *projectile).for_each(|x| (x.took, x.flew) = (hit.unwrap_or(0), k - x.turn));
                }
                _ => {}
            }
        }
    }
    let mut t = Tracker::for_engine(r.engine.clone(), i, r.seed);
    (t.shot_origin, t.heard_shot, t.unseen_deeds, t.healing) = (pb.track_shot_origin, pb.track_heard_shot, pb.track_unseen, pb.track_healing);
    t.dark = marshal::dark::begin(pb, &r.engine);
    let (guns, Some(d)) = (weapons(&r.engine), t.dark.as_ref()) else { return String::new() };
    let stood = |k: usize| -> Vec<(P, [u8; 3])> { boards[k + 1..].iter().take(5).map(|b| (b.fighters[i].pos, waits(b, i, &guns).0[..3].try_into().unwrap())).collect() };
    // (a hit counts in the turn from which on it could not be helped: that is what the picture gives the price of)
    let (mut took, mut rest) = (vec![0; boards.len() + 5], 0);
    for x in shots.iter().filter(|x| x.took > 0) {
        *d.t.too_late(x.from, x.dir, &stood(x.turn)).map_or(&mut rest, |j| &mut took[x.turn + j]) += x.took;
    }
    let mut out = format!("R\t{id}-{i}\t{rest}\n");
    let (mut now, mut since) = (Now { s: boards[0], t, prev: None, events: Vec::new() }, 0);
    for k in 0..boards.len() - 1 {
        since = if open[k] > 0 { since + 1 } else { 0 };
        now.told(i);
        if since > 0 && (since - 1) % every == 0 {
            let stood = stood(k);
            if let Some(says) = now.t.dark.as_ref().and_then(|d| d.blind_on(&stood)) {
                let both: Vec<String> = says.iter().enumerate().map(|(j, hp)| format!("{hp:.3}\t{}", took[k + j])).collect();
                let apart = chebyshev(boards[k].fighters[0].pos, boards[k].fighters[1].pos);
                out += &format!("{id}-{i}\t{k}\t{since}\t{apart}\t{}\t{}\n", open[k], both.join("\t"));
                let d = now.t.dark.as_ref().unwrap();
                for x in shots.iter().filter(|x| aims && x.turn == k) {
                    if let Some((found, all)) = d.their_aims(x.from, x.dir, &stood) {
                        let all: Vec<String> = all.iter().map(|(m, on)| format!("{:.5}/{:.4}/{:.4}{}", m[0], m[1], m[2], if *on { "*" } else { "" })).collect();
                        out += &format!("M\t{id}-{i}\t{k}\t{since}\t{}\t{}\t{apart}\t{found}\t{}\n", x.took, x.flew, all.join(" "));
                    }
                }
            }
        }
        now.step(r, i, &r.ticks[k].turns);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str, or: usize| args.iter().position(|a| a == name).map_or(or, |i| args[i + 1].parse().unwrap());
    let (turns, every, games) = (opt("--turns", 5), opt("--every", 10), opt("--games", 10000));
    let books: Vec<(String, Playbook)> = args.windows(2).filter(|a| a[0] == "--book").map(|a| book(&a[1], opt("--iters", 800) as u64)).collect();
    let map = args.windows(2).find(|a| a[0] == "--map").map_or("columns-21".to_string(), |a| a[1].clone());
    books.iter().for_each(|b| marshal::policy::ready(&b.1, &[map.clone()]));
    let who = args.iter().position(|a| a == "--who").map(|i| args[i + 1].clone());
    let opening = args.iter().any(|a| a == "--opens");
    let prices = args.iter().any(|a| a == "--price");
    let sight = args.iter().any(|a| a == "--seen");
    let said = args.iter().any(|a| a == "--claims");
    let [shot, aims] = ["--blind", "--aims"].map(|x| args.iter().any(|a| a == x));
    let list: Vec<(String, usize)> = std::fs::read_to_string(&args[0]).unwrap().lines().take(games).map(|l| l.split('\t').collect::<Vec<_>>()).flat_map(|f| {
        let sides = if who.is_some() { vec![0, 1] } else { vec![f[1].parse().unwrap()] };
        sides.into_iter().map(move |i| (f[0].to_string(), i))
    }).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..opt("--threads", 3) {
            sc.spawn(|| loop {
                let Some((id, i)) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let i = *i;
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                if who.as_ref().is_some_and(|w| !r.bots[1 - i].starts_with(w)) {
                    continue;
                }
                // the real game's boards, and by turn for how many turns from it on the two don't see each other
                let mut boards = vec![r.engine.new_match(r.seed)];
                for t in &r.ticks {
                    let mut s = *boards.last().unwrap();
                    if s.result.is_some() {
                        break;
                    }
                    r.engine.step(&mut s, &t.turns);
                    boards.push(s);
                }
                let mut open = vec![0usize; boards.len() + 1];
                for k in (0..boards.len()).rev() {
                    open[k] = if hidden(&r, &boards[k], i) { open[k + 1] + 1 } else { 0 };
                }
                if shot {
                    print!("{}", blind(&r, &boards, i, &open, every, id, &books[0].1, aims));
                    continue;
                }
                let mut out = String::new();
                for (name, pb) in &books {
                    let mut t = Tracker::for_engine(r.engine.clone(), i, r.seed);
                    (t.shot_origin, t.heard_shot, t.unseen_deeds, t.healing) = (pb.track_shot_origin, pb.track_heard_shot, pb.track_unseen, pb.track_healing);
                    t.dark = marshal::dark::begin(pb, &r.engine);
                    let mut now = Now { s: boards[0], t, prev: None, events: Vec::new() };
                    let mut past = Vec::new();
                    let mut since = 0;
                    for k in 0..r.ticks.len().min(boards.len() - 1) {
                        past.push(now.clone());
                        if past.len() > BEFORE + 1 {
                            past.remove(0);
                        }
                        since = if open[k] > 0 { since + 1 } else { 0 };
                        if sight {
                            if let Some(x) = Some(()).filter(|_| since == 0 && k % every == 0).and_then(|_| seen(&r, &boards, i, k, &mut now.clone(), pb)) {
                                out += &format!("{id}-{i}\t{k}\t{x}");
                            }
                        } else if said {
                            if let Some(x) = Some(()).filter(|_| since > 0 && (since - 1) % every == 0).and_then(|_| claims(&r, &boards, i, k, &mut now.clone(), pb)) {
                                out += &format!("{id}-{i}\t{k}\t{since}\t{x}");
                            }
                        } else if opening {
                            if let Some(x) = Some(()).filter(|_| since > 0 && (since - 1) % every == 0).and_then(|_| opens(&r, i, k, &mut now.clone(), pb)) {
                                out += &format!("{id}-{i}\t{k}\t{since}\t{x}");
                            }
                        } else if prices {
                            if let Some(x) = Some(()).filter(|_| since > 0 && (since - 1) % every == 0).and_then(|_| price(&r, &boards, i, k, &mut now.clone(), pb)) {
                                out += &format!("{id}-{i}\t{k}\t{since}\t{x}");
                            }
                        } else if since > 0 && (since - 1) % every == 0 {
                            out += &format!("{id}\t{k}\t{since}\t{name}\t{}\n", play(&r, i, past[0].clone(), k, open[k], turns, pb));
                        }
                        now.told(i);
                        now.step(&r, i, &r.ticks[k].turns);
                    }
                }
                print!("{out}");
            });
        }
    });
}

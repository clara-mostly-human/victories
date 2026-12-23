//! hidbot: what songbird's shots from out of sight cost the whole bot, with a playbook's switches and without.
//!
//!   hidbot LIST DIR --book A.json --book B.json [--iters 800] [--turns 5] [--every 10] [--games N] [--threads 3] > OUT
//!
//! LIST has a line for each game: id, our seat. From hidden turns of real games (every tenth of those in which our fighter does
//! not see songbird) the bot plays our side with each book, search and all, from the same board and what our side was told up to
//! it. Songbird's turns are the recorded ones: it does not see us, so nothing we do changes them. That holds until either pair,
//! the real one or the one played on, sees each other: from then on only shots fired before it count, for five more ticks.
//! A line for each: game, tick, turns since last seen, book, hp lost to such shots, how many hit, how many were fired, turns
//! played, the first move, the pads we took, the ticks since each of the first shots hit, the hp the pads gave us.

use marshal::policy::{decide, pv_forget, watch, Playbook};
use marshal::tracker::Tracker;
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::View;
use victris_engine::replay::{parse_replay, Replay};
use victris_engine::searcher::go_name;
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str, or: usize| args.iter().position(|a| a == name).map_or(or, |i| args[i + 1].parse().unwrap());
    let (turns, every, games) = (opt("--turns", 5), opt("--every", 10), opt("--games", 10000));
    let books: Vec<(String, Playbook)> = args.windows(2).filter(|a| a[0] == "--book").map(|a| book(&a[1], opt("--iters", 800) as u64)).collect();
    books.iter().for_each(|b| marshal::policy::ready(&b.1, &["columns-21".to_string()]));
    let list: Vec<(String, usize)> = std::fs::read_to_string(&args[0]).unwrap().lines().take(games).map(|l| l.split('\t').collect::<Vec<_>>()).map(|f| (f[0].to_string(), f[1].parse().unwrap())).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..opt("--threads", 3) {
            sc.spawn(|| loop {
                let Some((id, i)) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let i = *i;
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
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
                        if since > 0 && (since - 1) % every == 0 {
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

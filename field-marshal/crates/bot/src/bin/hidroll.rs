//! hidroll: what each move out of sight is really worth. From hidden turns of real games one side makes a move of our choice, then the same bot plays both
//! sides on. Moves are tried whatever the search thinks of them, so what comes of them says what the search, the danger and the plan are worth, which the
//! moves a bot made of its own accord don't: it made them for reasons.
//!
//!   hidroll LIST DIR --book A.json [--who NAME] [--iters 300] [--first-iters 800] [--every 40] [--turns 20] [--moves 3] [--from K] [--threads 3] > OUT
//!
//! --map: the map of the games (columns-21). LIST has a line for each game: id, our seat (--who NAME: both sides whose opponent's name begins so). For every K-th turn in which that side does
//! not see the other: the search's first move, the one `victris_engine::unseen` and `seek` like best, and as many others by chance, all from the same
//! position. A line for each: game and side, tick, turns since last seen, why it was tried (first, plan, any), the move; the search's hp of it (by 100 of its
//! value) and its share of the lines; the hp of danger, of what is in the air, of its goal, of the next time in sight; whether the plan is to track; and our hp less
//! theirs won 5, 10, 15 and 20 ticks on (every five of --turns).
//!
//! --follow C.json (as often as wanted): only the search's first move, and for each such book the game in which our side plays by it from that turn on, search and
//! all, until the two see each other, and only then as the other side does: a plan is a walk of several turns, and one step of it alone, then left, shows nothing.
//! The line says the book's name for why it was tried, and its first move. --show: after it a line for each tick of that game: both places, hp, waits of gun, frost,
//! push, dash and step, what both do, whether they see each other, and what hits.
//!
//! --other D.json: what the other side plays by from the turn on (else as ours does): `take_open` and `unseen_fire` make one that takes what is left open.
//!
//! --sight: turns in sight and the switch `seen_open` of the first book instead. Of every such turn whose step `marshal::dark::seen_closed` changes, both steps played
//! on --times times (each time with 40 lines more, so that the games part): `first` the search's own, `seen` the one in its place. The line has the tick by 10 with
//! the time's number, 0 for the turns since last seen, and for the numbers of a hidden turn how open the step is over all the other's moves, then zeros.

//!
//! --changed: only the turns that the `unseen_open` of `--follow C.json` changes (from tick --after on), the same two games of each: `first` by --book all along, and by
//! C from that turn on until the two see each other. A line: game and side, tick, turns since last seen, the book, the move, our hp less theirs won every five of --turns;
//! then for us and for them hp lost to hits while they did not see each other, to hits in sight, to the zone, hp healed and power pads taken; then how far apart they
//! really are, the search's hp of the move and its share of the lines, the price of the way on after it and what that is made of (`route::Parts`): setups open where they see us, where they
//! don't, shots from out of sight, the air, the zone, dashes, and what it brings on the way and at its end; and the weapon the move fires. Only the first such turn of a stretch out of sight.
//!
//! --chance N: the same lines for every K-th turn out of sight, whatever the rule says of it: the search's own move and N others by chance that fire as it does, all played
//! on by --book. --only OUT: just the turns in the lines of an earlier run. What a hp of each part of the price, and of the search's opinion, is worth so many ticks on.

use marshal::policy::{decide, pv_forget, watch, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::geom::chebyshev;
use victris_engine::events::{visible_events, Event};
use victris_engine::movemap::{turn_of, GOS};
use victris_engine::observe::View;
use victris_engine::replay::{parse_replay, Replay};
use victris_engine::seek::Plan;
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::{AttackIn, RawTurn};

fn book(path: &str, iters: usize) -> Playbook {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap();
    v["tree_iters"] = Value::from(iters);
    Playbook::from_json("roll", &v)
}

/// A game up to a turn, for both sides.
#[derive(Clone)]
struct Now {
    s: State,
    t: [Tracker; 2],
    prev: [Option<RawTurn>; 2],
    events: Vec<Event>,
}

impl Now {
    /// What a side is told now.
    fn told(&mut self, i: usize) -> View {
        let e = &self.t[i].engine;
        let view = View::from_state(e, &self.s, i);
        let told: Vec<Value> = visible_events(e, &self.s, i, &self.events).iter().map(|x| x.to_json(e)).collect();
        self.t[i].observe(&view, &told, self.prev[i]);
        view
    }

    fn step(&mut self, r: &Replay, both: &[RawTurn; 2]) {
        r.engine.step_events(&mut self.s, both, &mut self.events);
        self.prev = both.map(Some);
    }

    fn ahead(&self, i: usize) -> i32 {
        self.s.fighters[i].hp - self.s.fighters[1 - i].hp
    }
}

/// A side's move by the bot, thinking from nothing.
fn plays(n: &Now, i: usize, view: &View, pb: &Playbook) -> RawTurn {
    pv_forget();
    watch(&n.t[i], view, pb);
    decide(&n.t[i], view, pb).turn
}

/// The lines of one position.
fn position(r: &Replay, now: &Now, i: usize, name: &str, since: usize, books: &[Playbook; 2], other: &Playbook, follow: &[(String, Playbook)], turns: usize, moves: usize, show: bool) -> Option<String> {
    let mut n = now.clone();
    let views = [0, 1].map(|j| n.told(j));
    LAST_ROOT.with(|l| l.borrow_mut().take());
    plays(&n, i, &views[i], &books[0]);
    let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
    let dark = n.t[i].dark.as_ref()?;
    let (risk, (plan, worth)) = (dark.risk_hp()?, dark.plans()?);
    let air = marshal::dark::in_the_air(&n.t[i], &root.root);
    let (mut lines, mut sum, mut most) = ([0.0f64; GOS], [0.0f64; GOS], [(0u32, RawTurn::IDLE); GOS]);
    for (turn, visits, result) in &root.acts[i] {
        let g = go_of(turn);
        lines[g] += *visits as f64;
        sum[g] += *visits as f64 * result * 100.0;
        if *visits > most[g].0 {
            most[g] = (*visits, *turn);
        }
    }
    let all: f64 = lines.iter().sum();
    let first = (0..GOS).max_by(|a, b| lines[*a].total_cmp(&lines[*b]))?;
    let may: Vec<usize> = (0..GOS).filter(|g| risk[*g].is_some() && worth[*g].is_some() && lines[*g] > 0.0).collect();
    let count = |g: &usize| worth[*g].unwrap().iter().sum::<f32>() - risk[*g].unwrap() - air[*g] as f32;
    let best = may.iter().copied().max_by(|a, b| count(a).total_cmp(&count(b)))?;
    if may.len() < 3 || !may.contains(&first) {
        return None;
    }
    let mut tried: Vec<(usize, &str, Option<&Playbook>, Option<RawTurn>)> = vec![(first, "first", None, None)];
    if best != first && follow.is_empty() {
        tried.push((best, "plan", None, None));
    }
    for (name, pb) in follow {
        let turn = plays(&n, i, &views[i], pb);
        let g = go_of(&turn);
        tried.push(if may.contains(&g) { (g, name, Some(pb), Some(turn)) } else { (first, name, Some(pb), None) });
    }
    // (by chance, the same for the same position)
    let mut dice = (now.s.tick as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ r.seed as u64;
    let mut left: Vec<usize> = may.iter().copied().filter(|g| *g != first && *g != best).collect();
    while follow.is_empty() && tried.len() < moves + 2 && !left.is_empty() {
        dice = (dice ^ dice >> 29).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        tried.push((left.swap_remove((dice >> 33) as usize % left.len()), "any", None, None));
    }
    // (the other side's turn is the same whatever ours is)
    let theirs = plays(&n, 1 - i, &views[1 - i], other);
    let mut out = String::new();
    for (g, why, mut by, whole) in tried {
        let mut m = n.clone();
        if by.is_none() {
            m.t[i].dark = None;
        }
        let ours = whole.unwrap_or(if most[g].0 > 0 { most[g].1 } else { turn_of(g) });
        let mut both = [theirs; 2];
        both[i] = ours;
        let (from, mut came, mut shown) = (m.ahead(i), Vec::new(), String::new());
        for k in 1..=turns {
            if show {
                let side = |j: usize| {
                    let f = &m.s.fighters[j];
                    let turn = format!("{} {}", victris_engine::searcher::go_name(go_of(&both[j])), match both[j].attack { AttackIn::Named { attack, target } => format!("{attack}@{target:?}"), _ => "-".to_string() });
                    format!("{:?} hp {} waits {:?} dash {} step {} {turn}", f.pos, f.hp, &f.cd_attack[..3], f.cd_dash, f.cd_move)
                };
                let seen = View::from_state(&r.engine, &m.s, i).enemy.is_some();
                shown += &format!("    {:3} {} we {} | it {}", m.s.tick, if seen { "SEEN" } else { "    " }, side(i), side(1 - i));
            }
            m.step(r, &both);
            if show {
                let hits: Vec<String> = m.events.iter().filter_map(|x| match x { Event::Hit { target, damage, attack, .. } => Some(format!("{} hit by {attack} for {damage}", if *target as usize == i + 1 { "we" } else { "it" })), Event::WallSlam { target, damage, .. } => Some(format!("{} slammed for {damage}", if *target as usize == i + 1 { "we" } else { "it" })), _ => None }).collect();
                shown += &format!(" {}\n", hits.join(", "));
            }
            if m.s.result.is_none() && k < turns {
                let views = [0, 1].map(|j| m.told(j));
                if by.is_some() && views[i].enemy.is_some() {
                    (by, m.t[i].dark) = (None, None);
                }
                both = [0, 1].map(|j| plays(&m, j, &views[j], if j == i { by.unwrap_or(&books[1]) } else { other }));
            }
            if k % 5 == 0 {
                came.push((m.ahead(i) - from).to_string());
            }
            if m.s.result.is_some() {
                break;
            }
        }
        while came.len() < turns / 5 {
            came.push((m.ahead(i) - from).to_string());
        }
        let [goal, met] = worth[g].unwrap();
        out += &format!("{name}-{i}\t{}\t{since}\t{why}\t{g}\t{:.3}\t{:.4}\t{:.3}\t{}\t{goal:.3}\t{met:.3}\t{}\t{}\n", now.s.tick, sum[g] / lines[g], lines[g] / all, risk[g].unwrap(), air[g], (plan == Plan::Track) as u8, came.join("\t"));
        out += &shown;
    }
    Some(out)
}

/// The lines of `--changed` for one position, or with `any` those of `--chance`: as many other moves by chance in place of the rule's.
#[allow(clippy::too_many_arguments)]
fn changed(r: &Replay, now: &Now, i: usize, name: &str, since: usize, books: &[Playbook; 2], other: &Playbook, (rule, then): (&str, &[Playbook; 2]), turns: usize, any: usize) -> Option<String> {
    let mut n = now.clone();
    let views = [0, 1].map(|j| n.told(j));
    LAST_ROOT.with(|l| l.borrow_mut().take());
    let had = plays(&n, i, &views[i], &books[0]);
    let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
    let tried: Vec<(RawTurn, f32, f32)> = root.acts[i].iter().map(|a| (a.0, a.1 as f32, a.2 as f32)).collect();
    let tries: Vec<(&str, RawTurn, Option<&Playbook>)> = if any == 0 {
        vec![("first", had, None), (rule, tried[marshal::dark::closed(&n.t[i], &then[0], &root.root, &tried, &had, None)?].0, Some(&then[1]))]
    } else {
        // (of each other move the most searched turn that fires as the search's own does)
        let mut most: Vec<(RawTurn, f32)> = Vec::new();
        for x in tried.iter().filter(|x| x.1 > 0.0 && x.0.attack == had.attack && go_of(&x.0) != go_of(&had)) {
            match most.iter().position(|m| go_of(&m.0) == go_of(&x.0)) {
                None => most.push((x.0, x.1)),
                Some(k) if x.1 > most[k].1 => most[k] = (x.0, x.1),
                _ => {}
            }
        }
        let mut dice = (now.s.tick as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (r.seed as u64) << 1 ^ i as u64;
        let mut out = vec![("first", had, None)];
        while out.len() <= any && !most.is_empty() {
            dice = (dice ^ dice >> 29).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            out.push(("any", most.swap_remove((dice >> 33) as usize % most.len()).0, None));
        }
        out
    };
    let (apart, all) = (chebyshev(n.s.fighters[0].pos, n.s.fighters[1].pos), tried.iter().map(|x| x.1).sum::<f32>());
    let ways = marshal::dark::parts(&n.t[i], &then[0], &root.root, &tries.iter().map(|x| x.1).collect::<Vec<_>>())?;
    let what = |k: usize, turn: &RawTurn| -> Option<String> {
        let (x, (way, parts)) = (tried.iter().find(|x| x.0 == *turn)?, ways[k]?);
        let fires = match turn.attack { AttackIn::Named { attack, .. } => attack.to_string(), _ => "-".to_string() };
        Some(format!("{apart}\t{:.2}\t{:.3}\t{:.2}\t{}\t{fires}", x.2 * 100.0, x.1 / all, way.all, parts.map(|p| format!("{p:.2}")).join("\t")))
    };
    let whats = tries.iter().enumerate().map(|(k, x)| what(k, &x.1)).collect::<Option<Vec<String>>>()?;
    let theirs = plays(&n, 1 - i, &views[1 - i], other);
    let mut out = String::new();
    for ((why, ours, mut by), what) in tries.into_iter().zip(&whats) {
        let (mut m, mut both, from, mut came) = (n.clone(), [theirs; 2], n.ahead(i), Vec::new());
        both[i] = ours;
        // (for each side: hp lost out of sight, in sight and to the zone, healed, power pads)
        let mut sums = [[0i32; 5]; 2];
        for k in 1..=turns {
            let seen = View::from_state(&r.engine, &m.s, i).enemy.is_some();
            m.step(r, &both);
            for x in &m.events {
                match x {
                    Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } => sums[*target as usize - 1][seen as usize] += *damage,
                    Event::ZoneDamage { fighter, damage } => sums[*fighter as usize - 1][2] += *damage,
                    Event::Pickup { fighter, kind, .. } if kind.name() == "power" => sums[*fighter as usize - 1][4] += 1,
                    _ => {}
                }
            }
            for j in 0..2 {
                sums[j][3] = m.s.fighters[j].hp - n.s.fighters[j].hp + sums[j][..3].iter().sum::<i32>();
            }
            if k % 5 == 0 {
                came.push((m.ahead(i) - from).to_string());
            }
            if m.s.result.is_some() {
                break;
            }
            let views = [0, 1].map(|j| m.told(j));
            by = by.filter(|_| views[i].enemy.is_none());
            both = [0, 1].map(|j| plays(&m, j, &views[j], if j == i { by.unwrap_or(&books[1]) } else { other }));
        }
        while came.len() < turns / 5 {
            came.push((m.ahead(i) - from).to_string());
        }
        let sums: Vec<String> = [i, 1 - i].iter().flat_map(|j| sums[*j]).map(|x| x.to_string()).collect();
        out += &format!("{name}-{i}\t{}\t{since}\t{why}\t{}\t{}\t{}\t{what}\n", now.s.tick, go_of(&ours), came.join("\t"), sums.join("\t"));
    }
    Some(out)
}

/// The lines of `--sight` for one position. `books`: for the choice, and by time for the rest of the game.
fn in_sight(r: &Replay, now: &Now, i: usize, name: &str, book: &Playbook, on: &[[Playbook; 2]], turns: usize) -> Option<String> {
    let mut n = now.clone();
    let views = [0, 1].map(|j| n.told(j));
    LAST_ROOT.with(|l| l.borrow_mut().take());
    let had = plays(&n, i, &views[i], &Playbook { seen_open: String::new(), ..book.clone() });
    let root = LAST_ROOT.with(|l| l.borrow_mut().take())?;
    let tried: Vec<(RawTurn, u32, f32)> = root.acts[i].iter().map(|a| (a.0, a.1, a.2 as f32)).collect();
    let other = tried[marshal::dark::seen_closed(&n.t[i], book, &root.root, &tried, &had)?].0;
    let open = marshal::dark::seen_opens(&n.t[i], &root.root)?;
    n.t[i].dark = None;
    let mut out = String::new();
    for (time, [pb, it]) in on.iter().enumerate() {
        let theirs = plays(&n, 1 - i, &views[1 - i], it);
        for (why, ours) in [("first", had), ("seen", other)] {
            let (mut m, mut both, from, mut came) = (n.clone(), [theirs; 2], n.ahead(i), Vec::new());
            both[i] = ours;
            for k in 1..=turns {
                m.step(r, &both);
                if k % 5 == 0 {
                    came.push((m.ahead(i) - from).to_string());
                }
                if m.s.result.is_some() {
                    break;
                }
                let views = [0, 1].map(|j| m.told(j));
                both = [0, 1].map(|j| plays(&m, j, &views[j], if j == i { pb } else { it }));
            }
            while came.len() < turns / 5 {
                came.push((m.ahead(i) - from).to_string());
            }
            out += &format!("{name}-{i}\t{}\t0\t{why}\t{}\t{:.3}\t0\t0\t0\t0\t0\t0\t{}\n", now.s.tick * 10 + time as i32, go_of(&ours), open[go_of(&ours)]?, came.join("\t"));
        }
    }
    Some(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let opt = |name: &str, or: usize| text(name).map_or(or, |v| v.parse().unwrap());
    let (every, from, turns, moves, who) = (opt("--every", 40), opt("--from", 0), opt("--turns", 20), opt("--moves", 3), text("--who"));
    let show = args.iter().any(|a| a == "--show");
    let path = text("--book").expect("--book");
    let books = [book(&path, opt("--first-iters", 800)), book(&path, opt("--iters", 300))];
    let follow: Vec<(String, Playbook)> = args.windows(2).filter(|a| a[0] == "--follow").map(|a| {
        let name = std::path::Path::new(&a[1]).file_stem().unwrap().to_string_lossy().to_string();
        (name, book(&a[1], opt("--iters", 300)))
    }).collect();
    let sight = args.iter().any(|a| a == "--sight");
    // (lines of an earlier run: only the turns in them)
    let only: Option<HashSet<(String, i32)>> = text("--only").map(|p| {
        let lines = std::fs::read_to_string(p).unwrap();
        lines.lines().filter_map(|l| l.split('\t').next().zip(l.split('\t').nth(1)?.parse().ok())).map(|(g, k)| (g.to_string(), k)).collect()
    });
    let (after, any) = (opt("--after", 0) as i32, opt("--chance", 0));
    let rule = args.iter().any(|a| a == "--changed" || a == "--chance").then(|| {
        let path = text("--follow").expect("--changed and --chance need --follow");
        ([book(&path, opt("--first-iters", 800)), book(&path, opt("--iters", 300))], follow[0].0.clone())
    });
    // (what the other side plays by, if not as the first side does once the turn is made)
    let other = |more: usize| match text("--other") {
        Some(p) => book(&p, opt("--iters", 300) + more),
        None => Playbook { seen_open: String::new(), ..book(&path, opt("--iters", 300) + more) },
    };
    let on: Vec<[Playbook; 2]> = (0..opt("--times", 3)).map(|k| 40 * k).map(|k| [Playbook { seen_open: String::new(), ..book(&path, opt("--iters", 300) + k) }, other(k)]).collect();
    let other = other(0);
    let map = [text("--map").unwrap_or("columns-21".into())];
    [&books[0], &other].into_iter().chain(follow.iter().map(|f| &f.1)).for_each(|b| marshal::policy::ready(b, &map));
    let list: Vec<(String, usize)> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').collect::<Vec<_>>()).flat_map(|f| {
        let sides = if who.is_some() { vec![0, 1] } else { vec![f[1].parse().unwrap()] };
        sides.into_iter().map(move |i| (f[0].to_string(), i))
    }).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..opt("--threads", 3) {
            sc.spawn(|| loop {
                let Some((id, i)) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                if who.as_ref().is_some_and(|w| !r.bots[1 - i].starts_with(w)) {
                    continue;
                }
                let t = [0, 1].map(|j| {
                    let (mut t, pb) = (Tracker::for_engine(r.engine.clone(), j, r.seed), &books[0]);
                    (t.shot_origin, t.heard_shot, t.unseen_deeds, t.healing) = (pb.track_shot_origin, pb.track_heard_shot, pb.track_unseen, pb.track_healing);
                    t.dark = marshal::dark::begin(if j != *i { &other } else { rule.as_ref().map_or(pb, |r| &r.0[0]) }, &r.engine);
                    t
                });
                let mut now = Now { s: r.engine.new_match(r.seed), t, prev: [None; 2], events: Vec::new() };
                let (mut since, mut nth, mut had) = (0, 0, false);
                for turn in &r.ticks {
                    if now.s.result.is_some() {
                        break;
                    }
                    since = if View::from_state(&r.engine, &now.s, *i).enemy.is_none() { since + 1 } else { 0 };
                    had &= since > 0;
                    if sight && since == 0 {
                        if let Some(x) = in_sight(&r, &now, *i, id, &books[0], &on, turns) {
                            print!("{x}");
                        }
                    } else if since > 0 && !sight {
                        if let Some((then, rule)) = rule.as_ref().filter(|_| !had && now.s.tick >= after && nth % every == from % every && only.as_ref().is_none_or(|o| o.contains(&(format!("{id}-{i}"), now.s.tick)))) {
                            if let Some(x) = changed(&r, &now, *i, id, since, &books, &other, (rule, then), turns, any) {
                                had = any == 0;
                                print!("{x}");
                            }
                        } else if rule.is_none() && nth % every == from % every {
                            if let Some(x) = position(&r, &now, *i, id, since, &books, &other, &follow, turns, moves, show) {
                                print!("{x}");
                            }
                        }
                        nth += 1;
                    }
                    (0..2).for_each(|j| drop(now.told(j)));
                    now.step(&r, &turn.turns);
                }
            });
        }
    });
}

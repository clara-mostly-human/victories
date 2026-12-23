//! habits DIR OUT [--of NAME] [--every K] [--games N] [--net FILE]..: fits the odds of `victris_engine::habits` on the
//! recorded games in DIR and tells on games left out how well they foresee the moves made.
//!
//! --of: only the moves of bots whose name starts so (default: everybody's); with --against those of whoever plays against them.
//! --list FILE: only these games of DIR (the replay's name first on each line). Every K-th tick of a game with a choice.
//! --hidden: only the moves made while neither saw the other; the weights are the ones of `Part::Dark`.
//! --map: the map of the games (columns-21).
//! --net: a network's own odds beside them. --from OUT: starts from the weights of another run, held to them by --hold.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::habits::{fit, marks, odds, Part, Seen, WEIGHTS};
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::pvnet::{class_of, turns_full, PvNet, ATTACKS};
use victris_engine::replay::parse_replay;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let (every, most, of) = (number("--every", 7), number("--games", 1500), all("--of").first().cloned().unwrap_or_default());
    let hidden = args.iter().any(|a| a == "--hidden");
    let e = Engine::shipped(all("--map").first().map_or("columns-21", |m| m));
    let facts = Facts::of(&e);
    let nets: Vec<PvNet> = all("--net").iter().map(|p| PvNet::load(Path::new(p)).expect("a network")).collect();
    let mut files: Vec<_> = match all("--list").first() {
        Some(list) => std::fs::read_to_string(list).unwrap().lines().map(|l| Path::new(&args[0]).join(format!("{}.jsonl", l.split('\t').next().unwrap()))).collect(),
        None => std::fs::read_dir(&args[0]).unwrap().map(|f| f.unwrap().path()).collect(),
    };
    let against = args.iter().any(|a| a == "--against");
    files.sort();
    // (the newest games)
    files.reverse();
    let (next, used, out) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(path) = files.get(k).filter(|_| used.load(Relaxed) < most) else { return };
                let Ok(text) = std::fs::read_to_string(path) else { continue };
                let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap_or("")).unwrap_or_default();
                let who = [0, 1].map(|i| head["bots"][if against { 1 - i } else { i }]["name"].as_str().unwrap_or("").starts_with(&of));
                if who == [false; 2] {
                    continue;
                }
                let Some(r) = parse_replay(&text).ok().filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                used.fetch_add(1, Relaxed);
                let mut mine = Vec::new();
                let mut s = r.engine.new_match(r.seed);
                for (t, turn) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    for i in (0..2).filter(|i| who[*i] && (t + 3 * i + k) % every == 0 && !(hidden && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos))) {
                        let moves = marks(facts, &e, &s, i, s.fighters[1 - i].pos, Part::All);
                        // the same with the other where its own move of this turn takes it
                        let mut n = s;
                        e.step(&mut n, &turn.turns);
                        let later = if n.fighters[1 - i].pos == s.fighters[i].pos { moves.clone() } else { marks(facts, &e, &s, i, n.fighters[1 - i].pos, Part::All) };
                        let go = go_of(&turn.turns[i]);
                        let Some(made) = moves.iter().position(|m| m.0 == go).filter(|_| moves.len() > 1) else { continue };
                        // what each network would do
                        let theirs: Vec<Vec<f32>> = nets
                            .iter()
                            .map(|net| {
                                let l = net.eval(&e, &s).logits[i];
                                let mut list = Vec::new();
                                turns_full(&e, &s, i, &[None; 3], 2, &mut list);
                                let mut classes: Vec<usize> = list.iter().map(class_of).collect();
                                classes.sort();
                                classes.dedup();
                                let sum = |g: usize| classes.iter().filter(|c| **c / ATTACKS == g).map(|c| l[*c].exp()).sum::<f32>();
                                let p: Vec<f32> = moves.iter().map(|m| sum(m.0).max(1e-6)).collect();
                                let all: f32 = p.iter().sum();
                                p.iter().map(|p| p / all).collect()
                            })
                            .collect();
                        mine.push((k, Seen { moves, made }, theirs, Seen { moves: later, made }));
                    }
                    e.step(&mut s, &turn.turns);
                }
                out.lock().unwrap().extend(mine);
            });
        }
    });
    let seen = out.into_inner().unwrap();
    let (train, test): (Vec<_>, Vec<_>) = seen.iter().partition(|s| s.0 % 5 != 0);
    println!("{} games, {} moves to learn from, {} left out", used.load(Relaxed).min(most), train.len(), test.len());
    let rows: Vec<&Seen> = train.iter().map(|s| &s.1).collect();
    // how likely the moves made were, on average (as the number of moves all as likely), and how often the likeliest was made
    let tell_of = |name: &str, later: bool, by: &dyn Fn(&Seen, &Vec<Vec<f32>>) -> Vec<f32>| {
        let (mut log, mut top) = (0.0, 0);
        for (_, s, n, l) in &test {
            let s = if later { l } else { s };
            let p = by(s, n);
            log -= p[s.made].max(1e-6).ln() as f64;
            top += p.iter().all(|x| *x <= p[s.made]) as usize;
        }
        println!("{name:<34} as good as choosing between {:.2} moves; the likeliest was made in {:.1}%", (log / test.len() as f64).exp(), 100.0 * top as f64 / test.len() as f64);
    };
    let tell = |name: &str, by: &dyn Fn(&Seen, &Vec<Vec<f32>>) -> Vec<f32>| tell_of(name, false, by);
    tell("all moves alike", &|s, _| vec![1.0 / s.moves.len() as f32; s.moves.len()]);
    let kind = |g: usize| (g > 0) as usize + (g > 8) as usize;
    let mut count = [[1.0f32; 3]; 2];
    let dash = |s: &Seen| s.moves.iter().any(|m| m.0 > 8) as usize;
    rows.iter().for_each(|s| count[dash(s)][kind(s.moves[s.made].0)] += 1.0);
    tell("by stand, step or dash", &|s, _| {
        let n = |k: usize| s.moves.iter().filter(|m| kind(m.0) == k).count().max(1) as f32;
        let p: Vec<f32> = s.moves.iter().map(|m| count[dash(s)][kind(m.0)] / n(kind(m.0))).collect();
        let all: f32 = p.iter().sum();
        p.iter().map(|p| p / all).collect()
    });
    let after: Vec<&Seen> = train.iter().map(|s| &s.3).collect();
    let before: Option<serde_json::Value> = all("--from").first().map(|p| serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap());
    let (hold, rounds) = (all("--hold").first().map_or(1e-5, |v| v.parse().unwrap()), number("--rounds", 6));
    let mut kept = serde_json::Map::new();
    std::thread::scope(|sc| {
        let parts = if hidden { vec![("map", Part::Map), ("dark", Part::Dark)] } else { vec![("map", Part::Map), ("weapons", Part::Weapons), ("all", Part::All)] };
        let hands: Vec<_> = parts
            .into_iter()
            .flat_map(|(name, part)| [(format!("{name}, now"), part, &rows, false), (format!("{name}, after"), part, &after, true)])
            .map(|(name, part, rows, later)| {
                let start: Vec<f32> = before.as_ref().map_or(vec![0.0; WEIGHTS], |b| serde_json::from_value(b["weights"][&name].clone()).unwrap());
                sc.spawn(move || {
                    let w = fit(rows, part, &start, hold, rounds);
                    (name, w, start, later)
                })
            })
            .collect();
        for h in hands {
            let (name, w, start, later) = h.join().unwrap();
            if start.iter().any(|w| *w != 0.0) {
                tell_of(&format!("{name}, from the start"), later, &|s, _| odds(&start, &s.moves));
            }
            tell_of(&name, later, &|s, _| odds(&w, &s.moves));
            kept.insert(name, serde_json::json!(w));
        }
    });
    for n in 0..nets.len() {
        tell(&format!("network {}", n + 1), &|_, p| p[n].clone());
    }
    std::fs::write(&args[1], serde_json::json!({ "of": of, "games": used.load(Relaxed).min(most), "weights": kept }).to_string()).unwrap();
}

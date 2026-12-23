//! prices LIST [--ticks N] [--secs S] [--at-once N] [--every K]: what every turn in sight of recorded games gives up against best play over the next N
//! ticks, by the exact solver. LIST: a replay a line, or single turns as `threelayers` takes them (name TAB replay TAB tick TAB seat). A line a turn: game, tick, seat, name, move, attack (- for none), what the
//! position is worth to it, what the move gives up with that attack, whether that is exact, what the move gives up
//! with its best one, and the hp it dealt and took in the next 6, 12 and 24 ticks of the game itself.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::attack_of;
use victris_engine::Engine;
use victris_exact::{go_of, Ask, Exact};

const AFTER: [usize; 3] = [6, 12, 24];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: f64| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (ticks, secs, every) = (number("--ticks", 5.0) as u32, number("--secs", 5.0), number("--every", 1.0) as i32);
    let e = Engine::shipped("columns-21");
    let mut asks = Vec::new();
    let mut paths: Vec<(String, Option<Vec<(i32, usize)>>)> = Vec::new();
    for line in std::fs::read_to_string(&args[0]).unwrap().lines() {
        let one: Vec<&str> = line.split('\t').collect();
        if one.len() < 4 {
            paths.push((line.to_string(), None));
            continue;
        }
        let turn = (one[2].parse().unwrap(), one[3].parse().unwrap());
        match paths.iter_mut().find(|p| p.0 == one[1]) {
            Some((_, turns)) => turns.get_or_insert_default().push(turn),
            None => paths.push((one[1].to_string(), Some(vec![turn]))),
        }
    }
    for (path, only) in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        let names = [0, 1].map(|i| head["bots"][i]["name"].as_str().unwrap_or("?").to_string());
        // (games by older rules are left out)
        let Ok(r) = parse_replay(&text) else { continue };
        let mut s = r.engine.new_match(r.seed);
        // hp lost by each up to each tick (heals not counted), and the turns of this game
        let (mut lost, from) = (vec![[0; 2]], asks.len());
        for t in r.ticks.iter().take_while(|_| true) {
            if s.result.is_some() {
                break;
            }
            if s.tick % every == 0 && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                (0..2).filter(|x| only.as_ref().is_none_or(|o| o.contains(&(s.tick, *x)))).for_each(|x| asks.push((path.rsplit('/').next().unwrap().to_string(), s, x, names[x].clone(), t.turns[x], [0; 6])));
            }
            let was = s.fighters.map(|f| f.hp);
            e.step(&mut s, &t.turns);
            lost.push([0, 1].map(|i| lost.last().unwrap()[i] + (was[i] - s.fighters[i].hp).max(0)));
        }
        let first = r.engine.new_match(r.seed).tick;
        for a in &mut asks[from..] {
            let k = (a.1.tick - first) as usize;
            a.5 = std::array::from_fn(|i| { let x = [1 - a.2, a.2][i % 2]; lost[(k + AFTER[i / 2]).min(lost.len() - 1)][x] - lost[k][x] });
        }
    }
    eprintln!("{} turns", asks.len());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..number("--at-once", 4.0) as usize {
            sc.spawn(|| {
                let exact = Exact::new(&e);
                while let Some((game, s, x, name, turn, then)) = asks.get(next.fetch_add(1, Relaxed)) {
                    let (go, attack) = (go_of(turn), attack_of(turn));
                    let Some(a) = exact.ask(s, *x, &Ask { ticks, goes: &[go], attacks: true, secs, ..Default::default() }) else { continue };
                    let (Some(all), r) = (a.goes[go], a.attacks[go][attack.map_or(0, |a| a + 1)]) else { continue };
                    println!("{game}\t{}\t{x}\t{name}\t{}\t{}\t{:.2}\t{}\t{}\t{:.2}\t{}", s.tick, go_name(go), attack.map_or("-", |a| &e.rules.attacks[a].name), a.worth, r.map_or("?".into(), |r| format!("{:.2}", r.gives)), r.is_some_and(|r| r.exact), all.gives, then.map(|x| x.to_string()).join("\t"));
                }
            });
        }
    });
}

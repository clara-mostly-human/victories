//! pads MAP GAMES [--them NAME]: what the pick-ups are worth in recorded games against NAME (songbird): who takes them and when, and
//! what each side then takes off the other (0.98 a tick) beside what is usual at that tick; how often the bot that took it won.

use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::replay::parse_replay;
use victris_engine::state::MatchResult;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].clone());
    let them = word("--them").unwrap_or("songbird".into());
    let e = Engine::shipped(&args[0]);
    let mut files: Vec<_> = std::fs::read_dir(&args[1]).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    // by tick: hp to come for both from there, and in how many games
    let mut usual = vec![[0f64; 3]; 700];
    // kind, by whom (0 ours), tick, hp to come for both, 60 ticks alone, won, how far each was when it came or 5 ticks before, hp of the taker
    let mut takes: Vec<(usize, usize, usize, [f64; 2], [f64; 2], bool, f64)> = Vec::new();
    // (at the first tick the pads are there: how far each is from the nearest power pad, who takes the first one: 0, 1, 2 nobody)
    let mut races: Vec<([i32; 2], usize, bool, [f64; 2])> = Vec::new();
    let (mut games, mut won) = (0, 0);
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        let who = [0, 1].map(|i| r.bots[i].starts_with(&them) as usize);
        if who[0] == who[1] {
            continue;
        }
        games += 1;
        let seat = |q: usize| who.iter().position(|x| *x == q).unwrap();
        let (mut s, mut events) = (r.engine.new_match(r.seed), Vec::new());
        let (mut hits, mut mine, mut far) = (Vec::new(), Vec::new(), None);
        for (t, turn) in r.ticks.iter().enumerate() {
            let was = [0, 1].map(|i| s.fighters[i].hp as f64);
            let before: Vec<bool> = s.pads.iter().map(|p| p.available).collect();
            if far.is_none() && before.iter().any(|x| *x) {
                let to = |q: usize| r.engine.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| chebyshev(p.pos, s.fighters[seat(q)].pos)).min().unwrap();
                far = Some([to(0), to(1)]);
            }
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            let mut took = [0.0; 2];
            for x in &events {
                match x {
                    Event::Pickup { fighter, kind, .. } => mine.push(((*kind == PadKind::Power) as usize, who[*fighter as usize - 1], t, was[*fighter as usize - 1])),
                    Event::Hit { attacker, damage, .. } | Event::WallSlam { attacker, damage, .. } => took[who[*attacker as usize - 1]] += *damage as f64,
                    _ => {}
                }
            }
            hits.push(took);
        }
        let i_won = match s.result { Some(MatchResult { winner, .. }) => winner.map_or(false, |w| who[w as usize - 1] == 0), None => false };
        won += i_won as usize;
        let mut sum = vec![[0.0; 2]; hits.len() + 1];
        for t in (0..hits.len()).rev() {
            sum[t] = [0, 1].map(|q| hits[t][q] + 0.98 * sum[t + 1][q]);
            usual[t] = [usual[t][0] + sum[t][0], usual[t][1] + sum[t][1], usual[t][2] + 1.0];
        }
        if let Some(far) = far {
            let first = mine.iter().find(|x| x.0 == 1).map_or(2, |x| x.1);
            let t = r.engine.rules.pickups.as_ref().unwrap().first_spawn as usize;
            races.push((far, first, i_won, sum[t.min(hits.len())]));
        }
        for (k, q, t, hp) in mine {
            takes.push((k, q, t, sum[t], [0, 1].map(|x| hits[t..hits.len().min(t + 50)].iter().map(|h| h[x]).sum()), (q == 0) == i_won, hp));
        }
    }
    println!("{games} games on {}, we won {won}", args[0]);
    for k in [1, 0] {
        for q in 0..2 {
            for (from, to) in [(0, 40), (40, 120), (120, 600)] {
                let v: Vec<_> = takes.iter().filter(|x| x.0 == k && x.1 == q && x.2 >= from && x.2 < to).collect();
                let n = v.len().max(1) as f64;
                let mean = |f: &dyn Fn(&(usize, usize, usize, [f64; 2], [f64; 2], bool, f64)) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / n;
                println!("  {} taken by {} at tick {from} to {to}: {:.2} a game, at tick {:.0}, with {:.0} hp; in the 50 ticks after we take {:.1}, they {:.1}; to come {:.1} and {:.1}, usual then {:.1} and {:.1}; the taker won {:.0}%", ["health", "power"][k], ["us", "them"][q], v.len() as f64 / games as f64,
                    mean(&|x| x.2 as f64), mean(&|x| x.6), mean(&|x| x.4[0]), mean(&|x| x.4[1]), mean(&|x| x.3[0]), mean(&|x| x.3[1]), mean(&|x| usual[x.2][0] / usual[x.2][2]), mean(&|x| usual[x.2][1] / usual[x.2][2]), 100.0 * mean(&|x| x.5 as u8 as f64));
            }
        }
    }
    for (name, of) in [("we are nearer", 1), ("as near", 0), ("they are nearer", -1)] {
        let v: Vec<_> = races.iter().filter(|x| (x.0[1] - x.0[0]).signum() == of).collect();
        let n = v.len().max(1) as f64;
        let count = |f: &dyn Fn(&&&([i32; 2], usize, bool, [f64; 2])) -> bool| v.iter().filter(|x| f(x)).count() as f64 / n;
        println!("  when they come {name} ({} games; {:.1} and {:.1} away): the first is ours in {:.0}%, theirs in {:.0}%; to come {:.1} and {:.1}; we win {:.0}%, {:.0}% where the first is ours, {:.0}% where it is theirs", v.len(), v.iter().map(|x| x.0[0] as f64).sum::<f64>() / n, v.iter().map(|x| x.0[1] as f64).sum::<f64>() / n,
            100.0 * count(&|x| x.1 == 0), 100.0 * count(&|x| x.1 == 1), v.iter().map(|x| x.3[0]).sum::<f64>() / n, v.iter().map(|x| x.3[1]).sum::<f64>() / n, 100.0 * count(&|x| x.2),
            100.0 * count(&|x| x.2 && x.1 == 0) / count(&|x| x.1 == 0), 100.0 * count(&|x| x.2 && x.1 == 1) / count(&|x| x.1 == 1));
    }
}

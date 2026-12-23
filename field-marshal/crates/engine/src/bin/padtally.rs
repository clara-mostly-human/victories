//! padtally NAME DIR..: the pads taken in the arena's replays of DIR, a game, by the fighter NAME and by its opponent: power pads and hp healed, each pad's first taking and all its
//! later ones apart, and the difference with its 95% range over the games.

use victris_engine::map::PadKind;
use victris_engine::replay::parse_replay;
use victris_engine::events::Event;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // a game's [first power, later power, first healed, later healed][side: 0 NAME]
    let mut games: Vec<[[f64; 2]; 4]> = Vec::new();
    for f in a[1..].iter().flat_map(|d| std::fs::read_dir(d).unwrap()) {
        let Ok(r) = parse_replay(&std::fs::read_to_string(f.unwrap().path()).unwrap()) else { continue };
        let Some(me) = r.bots.iter().position(|n| *n == a[0]) else { continue };
        let e = &r.engine;
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0, |h| h.amount);
        let (mut s, mut events, mut taken, mut g) = (e.new_match(r.seed), Vec::new(), vec![false; e.map.pads.len()], [[0.0; 2]; 4]);
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let hp = [s.fighters[0].hp, s.fighters[1].hp];
            e.step_events(&mut s, &t.turns, &mut events);
            for ev in &events {
                let Event::Pickup { fighter, pad, kind, .. } = ev else { continue };
                let (i, later) = (*fighter as usize - 1, std::mem::replace(&mut taken[*pad as usize - 1], true) as usize);
                let (row, worth) = match kind {
                    PadKind::Power => (later, 1.0),
                    PadKind::Health => (2 + later, heal.min((e.rules.max_hp - hp[i]).max(0)) as f64),
                };
                g[row][(i != me) as usize] += worth;
            }
        }
        games.push(g);
    }
    let n = games.len().max(1) as f64;
    println!("{} games, a game: {} / its opponent", games.len(), a[0]);
    for (k, name) in ["power pads, first", "power pads, later", "hp healed, first", "hp healed, later"].iter().enumerate() {
        let mean = |f: &dyn Fn(&[f64; 2]) -> f64| games.iter().map(|g| f(&g[k])).sum::<f64>() / n;
        let d = mean(&|x| x[0] - x[1]);
        let off = 1.96 * (mean(&|x| (x[0] - x[1] - d).powi(2)) / n).sqrt();
        println!("{name}: {:.2} / {:.2}, {d:+.2} +-{off:.2}", mean(&|x| x[0]), mean(&|x| x[1]));
    }
}

//! padcount NAME=DIR[:BOT|:!BOT].. [--map columns-21]: who takes the health pads in recorded games: how many a game, the hp they bring, and how
//! often one that lies there is taken by how much its taker is missing and how far it is.
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::replay::parse_replay;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let map = args.iter().position(|a| a == "--map").map_or("columns-21", |i| args[i + 1].as_str());
    let e = Engine::shipped(map);
    for part in args.iter().filter(|a| a.contains('=')) {
        let (name, rest) = part.split_once('=').unwrap();
        let (dir, bot) = rest.split_once(':').unwrap_or((rest, ""));
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
        files.sort();
        // a game each: pads taken, hp they brought, hp the taker was missing then, power-ups taken, ticks
        let mut games: Vec<[f64; 5]> = Vec::new();
        // [missing 0 to 9, to 25, to 51, more][its way 1 to 3, 4 to 6, 7 to 10, more tiles]: ticks one lies there, taken by it within 12 ticks
        let mut use_ = [[[0f64; 2]; 4]; 4];
        for f in files {
            let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
            if r.engine.map.name != e.map.name { continue }
            let mine = [0, 1].map(|i| match bot.strip_prefix('!') { Some(b) => !r.bots[i].starts_with(b), None => r.bots[i].starts_with(bot) });
            let mut s = r.engine.new_match(r.seed);
            let mut events = Vec::new();
            let mut sum = [[0f64; 5]; 2];
            let mut way: Vec<[Option<(usize, usize)>; 2]> = Vec::new();
            let mut took: Vec<(usize, usize)> = Vec::new();
            for turn in &r.ticks {
                if s.result.is_some() { break }
                let was = s;
                way.push([0, 1].map(|i| {
                    let x = &s.fighters[i];
                    let d = r.engine.map.pads.iter().enumerate().filter(|(k, p)| p.kind == PadKind::Health && s.pads[*k].available).map(|(_, p)| chebyshev(p.pos, x.pos)).min()?;
                    let missing = e.rules.max_hp - x.hp;
                    Some((match missing { ..=9 => 0, ..=25 => 1, ..=51 => 2, _ => 3 }, match d { ..=3 => 0, ..=6 => 1, ..=10 => 2, _ => 3 }))
                }));
                r.engine.step_events(&mut s, &turn.turns, &mut events);
                for x in &events {
                    if let Event::Pickup { fighter, pad, .. } = x {
                        let i = *fighter as usize - 1;
                        if r.engine.map.pads[*pad as usize - 1].kind == PadKind::Health {
                            let missing = (e.rules.max_hp - was.fighters[i].hp) as f64;
                            sum[i][0] += 1.0;
                            sum[i][1] += missing.min(32.0);
                            sum[i][2] += missing;
                            took.push((way.len() - 1, i));
                        } else { sum[i][3] += 1.0 }
                    }
                }
            }
            for i in (0..2).filter(|i| mine[*i]) {
                sum[i][4] = way.len() as f64;
                games.push(sum[i]);
                for (t, w) in way.iter().enumerate() {
                    if let Some((m, d)) = w[i] { use_[m][d][0] += 1.0; use_[m][d][1] += took.iter().any(|(x, j)| *j == i && *x >= t && *x < t + 12) as u8 as f64 }
                }
            }
        }
        let n = games.len().max(1) as f64;
        let mean = |k: usize| games.iter().map(|g| g[k]).sum::<f64>() / n;
        let err = |k: usize| (games.iter().map(|g| (g[k] - mean(k)).powi(2)).sum::<f64>() / n / n).sqrt();
        println!("{name}: {} games of {:.0} ticks; a game {:.2} (+-{:.2}) health pads, {:.1} (+-{:.1}) hp from them, {:.1} hp missing as one is taken; {:.2} (+-{:.2}) power-ups", games.len(), mean(4), mean(0), err(0), mean(1), err(1), mean(2) / mean(0).max(1e-9), mean(3), err(3));
        for (m, what) in ["0-9 ", "10-25", "26-51", "52+ "].iter().enumerate() {
            println!("   missing {what}: taken within 12 ticks, by how far the nearer one is: {}", ["1-3", "4-6", "7-10", "11+"].iter().enumerate().map(|(d, far)| format!("{far}: {:.3} ({:.0})", use_[m][d][1] / use_[m][d][0].max(1.0), use_[m][d][0])).collect::<Vec<_>>().join("  "));
        }
    }
}

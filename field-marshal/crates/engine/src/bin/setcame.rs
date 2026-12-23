//! setcame NAME DIR PACK..: what came of the setups that were on for each side in sight, in the arena's replays of DIR. A line for each such turn: game and side, 1 for the fighter
//! NAME, tick, the setup's gain, net and ticks, the share the turn that was played has in it (0: another one), 1 if something of the other's was in the air, hp less the
//! other's won in 3, 6, 10 and 20 ticks.

use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut packs: Vec<Pack> = Vec::new();
    for f in std::fs::read_dir(&a[1]).unwrap() {
        let f = f.unwrap().path();
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        let e = &r.engine;
        if packs.is_empty() {
            packs = a[2..].iter().map(|p| Pack::from_bytes(e, &std::fs::read(p).unwrap()).unwrap()).collect();
        }
        let mut boards = vec![e.new_match(r.seed)];
        for t in &r.ticks {
            let mut s = *boards.last().unwrap();
            if s.result.is_some() {
                break;
            }
            e.step(&mut s, &t.turns);
            boards.push(s);
        }
        for (k, s) in boards.iter().enumerate().take(r.ticks.len().min(boards.len() - 1)) {
            if !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                continue;
            }
            for i in 0..2 {
                let Some((p, on)) = packs.iter().filter_map(|p| p.on(s, i).map(|on| (p, on))).max_by(|a, b| a.0.win(a.1).net.total_cmp(&b.0.win(b.1).net)) else { continue };
                let w = p.win(on);
                let share: f32 = p.turns(on).iter().filter(|t| t.1 == r.ticks[k].turns[i]).map(|t| t.0).sum();
                let air = s.projectiles().iter().any(|p| p.owner as usize != i) || s.areas().iter().any(|a| a.owner as usize != i);
                let ahead = |k: usize| { let f = &boards[k.min(boards.len() - 1)].fighters; f[i].hp - f[1 - i].hp };
                let came = [3, 6, 10, 20].map(|n| (ahead(k + n) - ahead(k)).to_string()).join("\t");
                println!("{}-{i}\t{}\t{k}\t{:.1}\t{:.1}\t{}\t{share:.2}\t{}\t{came}", f.file_stem().unwrap().to_string_lossy(), (r.bots[i] == a[0]) as u8, w.gain, w.net, w.ticks, air as u8);
            }
        }
    }
}

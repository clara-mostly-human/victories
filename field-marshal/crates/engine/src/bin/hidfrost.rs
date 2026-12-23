//! hidfrost WHO MAP LIST DIR PACK..: a line for every turn out of sight that a fighter against one whose name begins with WHO began on the other's frost: game and
//! side, tick, turns until it goes off (0: in this turn), the move; after the turn: 1 if still on it, what our step waits for, 1 if they see each other, the gain of the best setup
//! the other has; our hp and the other's before the turn and 5, 10 and 20 turns later.

use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn on(e: &Engine, s: &State, i: usize) -> Option<i32> {
    s.areas().iter().filter(|b| b.owner as usize != i && b.explodes_tick >= s.tick && e.map.in_blast(b.pos, b.radius, s.fighters[i].pos)).map(|b| b.explodes_tick - s.tick).min()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&args[1]);
    let packs: Vec<Pack> = args[4..].iter().map(|f| Pack::from_bytes(e, &std::fs::read(f).unwrap()).unwrap()).collect();
    for id in std::fs::read_to_string(&args[2]).unwrap().lines().map(|l| l.split('\t').next().unwrap()) {
        let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[3])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
        let mut all = vec![e.new_match(r.seed)];
        for t in &r.ticks {
            let mut s = *all.last().unwrap();
            if s.result.is_some() {
                break;
            }
            e.step(&mut s, &t.turns);
            all.push(s);
        }
        for i in 0..2 {
            if !r.bots[1 - i].starts_with(&args[0]) {
                continue;
            }
            for k in 0..all.len() - 1 {
                let (s, n) = (&all[k], &all[k + 1]);
                let Some(left) = on(e, s, i) else { continue };
                if can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                    continue;
                }
                let gain = packs.iter().filter_map(|p| p.on(n, 1 - i).map(|on| p.win(on))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
                let hp = |d: usize| { let s = &all[(k + d).min(all.len() - 1)]; format!("{}\t{}", s.fighters[i].hp, s.fighters[1 - i].hp) };
                println!("{id}-{i}\t{k}\t{left}\t{}\t{}\t{}\t{}\t{gain:.1}\t{}\t{}\t{}\t{}", go_of(&r.ticks[k].turns[i]), on(e, n, i).is_some() as u8, n.fighters[i].cd_move, can_see(&e.rules, &e.map, n.fighters[0].pos, n.fighters[1].pos) as u8, hp(0), hp(5), hp(10), hp(20));
            }
        }
    }
}

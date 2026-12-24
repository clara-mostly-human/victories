//! hidopen LIST DIR PACK..: what comes of the openings one side has right after a turn in which neither saw the other. A line for each such turn and side:
//! game and side, its name and the other's, tick, turns they had not seen each other, 1 if they see each other now, tiles between them, its last move (0
//! stood, 1 a step, 2 a dash), waits of its dash and step, whether it has the power-up and whether the other has it; the best setup the other has against
//! it in the packs (`net`, `gain`) and the best it has itself; then the hp it loses in 1, 3, 5 and 10 ticks, the same for the other, and what of its own
//! 3 ticks was a push or a wall; at last what a dash or step beside it and a push into a wall would cost it now (`caught`), and what of its next tick was a
//! push or a wall.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::{MoveMap, GOS};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::step::step_events;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let bytes: Vec<Vec<u8>> = args[2..].iter().map(|f| std::fs::read(f).unwrap()).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| {
                let (mut packs, mut maps): (Vec<Pack>, Option<MoveMap>) = Default::default();
                while let Some(id) = list.get(next.fetch_add(1, Relaxed)) {
                    let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                    let e = &r.engine;
                    if packs.is_empty() {
                        packs = bytes.iter().map(|b| Pack::from_bytes(e, b).unwrap()).collect();
                    }
                    print!("{}", lines(e, maps.get_or_insert_with(|| MoveMap::new(e, |_| true)), &packs, id, &r));
                }
            });
        }
    });
}

/// What `s` lets the other do to fighter `i` in the next turn if that one stays: come beside it in one move and push it into a wall, in hp.
fn caught(m: &MoveMap, s: &State, i: usize) -> i32 {
    let (me, it) = (&s.fighters[i], &s.fighters[1 - i]);
    if it.cd_attack[2] > 0 || it.state != victris_engine::FState::Idle {
        return 0;
    }
    let a = me.pos;
    let hits = (0..GOS).filter(|g| if *g == 0 { true } else if *g < 9 { it.cd_move == 0 } else { it.cd_dash == 0 }).any(|g| {
        let b = m.tile(m.after(m.tile_at(a), m.tile_at(it.pos), 0, g).1);
        let d = [a[0] - b[0], a[1] - b[1]];
        chebyshev(a, b) == 1 && (1..=3).any(|k| !m.is_floor([a[0] + d[0] * k, a[1] + d[1] * k]))
    });
    if !hits { 0 } else if it.power_until > s.tick { 22 } else { 15 }
}

fn lines(e: &Engine, m: &MoveMap, packs: &[Pack], id: &str, r: &victris_engine::replay::Replay) -> String {
    let mut boards = vec![e.new_match(r.seed)];
    // by turn, what of each side's hp went to a push or a wall
    let (mut walls, mut events): (Vec<[i32; 2]>, Vec<Event>) = Default::default();
    for t in &r.ticks {
        let mut s = *boards.last().unwrap();
        if s.result.is_some() {
            break;
        }
        let mut lost = [0; 2];
        step_events(&e.rules, &e.map, &mut s, &t.turns, &mut events);
        for x in events.iter() {
            match x {
                Event::Hit { target, damage, attack, .. } if *attack == 2 => lost[*target as usize - 1] += damage,
                Event::WallSlam { target, damage, .. } => lost[*target as usize - 1] += damage,
                _ => {}
            }
        }
        walls.push(lost);
        boards.push(s);
    }
    let sees = |s: &State| can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
    let best = |s: &State, x: usize| packs.iter().filter_map(|p| p.on(s, x).map(|on| (p.win(on).net, p.win(on).gain))).fold((0.0, 0.0), |a: (f32, f32), b| if b.0 > a.0 { b } else { a });
    let (mut since, mut out) = (0, String::new());
    for k in 1..boards.len() {
        if sees(&boards[k - 1]) {
            since = 0;
            continue;
        }
        since += 1;
        let (s, now) = (&boards[k], &boards[k].fighters);
        if s.result.is_some() {
            break;
        }
        let of = [best(s, 0), best(s, 1)];
        let lost = |i: usize, n: usize| now[i].hp - boards[(k + n).min(boards.len() - 1)].fighters[i].hp;
        for i in 0..2 {
            let (f, o) = (&now[i], 1 - i);
            let went = match chebyshev(boards[k - 1].fighters[i].pos, f.pos) { 0 => 0, 1 => 1, _ => 2 };
            let power = |j: usize| (now[j].power_until > s.tick) as u8;
            out += &format!("{id}-{i}\t{}\t{}\t{k}\t{since}\t{}\t{}\t{went}\t{}\t{}\t{}\t{}", r.bots[i], r.bots[o], sees(s) as u8, chebyshev(now[0].pos, now[1].pos), f.cd_dash, f.cd_move, power(i), power(o));
            out += &format!("\t{:.1}\t{:.1}\t{:.1}\t{:.1}", of[o].0, of[o].1, of[i].0, of[i].1);
            for j in [i, o] {
                out += &[1, 3, 5, 10].map(|n| format!("\t{}", lost(j, n))).join("");
            }
            out += &format!("\t{}", walls[k..(k + 3).min(walls.len())].iter().map(|w| w[i]).sum::<i32>());
            out += &format!("\t{}\t{}\n", caught(m, s, i), walls.get(k).map_or(0, |w| w[i]));
        }
    }
    out
}

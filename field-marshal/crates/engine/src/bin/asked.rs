//! asked WEIGHTS.f32 STILL.worth GAME.jsonl SEAT FROM TO PACK..: what `Unseen::routes` answers in the turns of a game out of sight, asked with the settled tables
//! (`stillworth`) as what the end of a way is worth: by turn where we are and where they really are, the best way with what it costs and what its end is worth, the
//! same for the turn that was played, and the ms it took. (MAP=pillars-21 in the environment for another map.)

use std::time::Instant;
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, GOS};
use victris_engine::observe::View;
use victris_engine::openings::stands;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::route::{Ask, End, Route, Takes};
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::stillworth::Worth;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&std::env::var("MAP").unwrap_or_else(|_| "columns-21".into()));
    let facts = Facts::of_feet(&e);
    let weights = std::fs::read(&args[0]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t = Tables::new(&e, &facts, weights);
    let still = Worth::unpacked(t.m, &std::fs::read(&args[1]).unwrap()).unwrap();
    let r = parse_replay(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let [me, from, to] = [3, 4, 5].map(|k| args[k].parse::<usize>().unwrap());
    let packs: Vec<Pack> = args[6..].iter().map(|f| Pack::from_bytes(&e, &std::fs::read(f).unwrap()).unwrap()).collect();
    let (heal, lasts) = (e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount), e.rules.pickups.as_ref().and_then(|p| p.power).map_or(0, |p| p.duration));
    let turns: Vec<_> = (0..GOS).map(turn_of).collect();
    let (mut u, mut s, mut ms) = (Unseen::new(&t), e.new_match(r.seed), Vec::new());
    for (tick, turn) in r.ticks.iter().enumerate().take(to + 1) {
        let v = View::from_state(&e, &s, me);
        u.told(&v);
        if tick >= from && v.enemy.is_none() {
            let (us, power) = (&s.fighters[me], u.their_power() - s.tick);
            let of = |step: i32, dash: i32, held: bool| t.near(step.min(1), dash, held);
            let worth = |x: &End| {
                // (what was had on the way: hp, or a power-up that has just begun)
                let pads = || e.map.pads.iter().enumerate().filter(|p| x.had >> p.0 & 1 != 0);
                let hp: i32 = pads().filter(|p| p.1.kind == PadKind::Health).map(|_| heal.min(130 - us.hp)).sum();
                let mine = if pads().any(|p| p.1.kind == PadKind::Power) { lasts } else { x.power };
                let [held, step, dash, ..] = x.waits.map(|w| w as i32);
                let (we, they) = ((t.m.place(x.tile), of(step, dash, held > 0)), (t.m.place(x.their), of(x.their_wait.step, x.their_wait.dash, x.their_wait.held > 0)));
                hp as f32 + still.at(we, they, [mine, (power - x.after as i32).max(0)])
            };
            let began = Instant::now();
            let routes = u.routes(&packs, &s, me, &stands(&e, t.m, &s, me, &turns), [0, 0], Takes::SONGBIRD, &Ask { worth: &worth, of: 160 });
            ms.push(began.elapsed().as_secs_f64() * 1e3);
            let best = |x: &Route| x.gain - x.danger;
            let show = |g: usize, x: &Route| format!("{} {:+.1} (costs {:.1}, end {:+.1}) {}", go_name(g), best(x), x.danger, x.gain, x.way.iter().map(|w| format!("{},{}", w.0[0], w.0[1])).collect::<Vec<_>>().join(" "));
            if let Some(all) = routes {
                let top = (0..GOS).filter(|g| all[*g].is_some()).max_by(|a, b| best(all[*a].as_ref().unwrap()).total_cmp(&best(all[*b].as_ref().unwrap()))).unwrap();
                let played = go_of(&turn.turns[me]);
                println!("{tick}: we {:?} {} hp, they {:?} | best {} | played {} | {:.1} ms", us.pos, us.hp, s.fighters[1 - me].pos, show(top, all[top].as_ref().unwrap()), all[played].as_ref().map_or("-".into(), |x| show(played, x)), ms.last().unwrap());
            }
        }
        e.step(&mut s, &turn.turns);
    }
    ms.sort_by(f64::total_cmp);
    if !ms.is_empty() {
        println!("{} turns, {:.1} ms on average, {:.1} at most", ms.len(), ms.iter().sum::<f64>() / ms.len() as f64, ms[ms.len() - 1]);
    }
}

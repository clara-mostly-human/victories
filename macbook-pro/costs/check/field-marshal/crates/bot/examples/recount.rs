//! recount FOLDER: the arena's saved games played again on the engine: for A and B the hp dealt (hits, wall slams, collisions),
//! hp lost to the zone, pads taken (power, health) and longest stay on one tile, on average a game.
use serde_json::Value;
use victris_engine::events::Event;
use victris_engine::map::PadKind;
use victris_engine::{Engine, RawTurn};
fn main() {
    let mut files: Vec<_> = std::fs::read_dir(std::env::args().nth(1).unwrap()).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    let (mut n, mut wins, mut sum) = (0, [0u32; 3], [[0f64; 9]; 2]);
    for f in &files {
        let lines: Vec<Value> = std::fs::read_to_string(f).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let (head, last) = (&lines[0], lines.last().unwrap());
        if last["type"] != "result" { continue }
        let e = Engine::shipped(head["map_data"]["name"].as_str().unwrap());
        let a = (head["bots"][0]["name"] != "A") as usize; // A's seat
        let mut s = e.new_match(head["seed"].as_i64().unwrap());
        let mut of = [[0f64; 9]; 2];
        let mut stay = [0u32; 2];
        for l in lines.iter().filter(|l| l["type"] == "tick") {
            let pair = ["1", "2"].map(|k| RawTurn::from_json(l["turns"].get(k), &e.rules));
            let at = [0, 1].map(|i| s.fighters[i].pos);
            let mut events = Vec::new();
            e.step_events(&mut s, &pair, &mut events);
            for v in &events {
                match v {
                    Event::Hit { attacker, target, damage, .. } | Event::WallSlam { attacker, target, damage } if attacker != target => {
                        of[*attacker as usize - 1][matches!(v, Event::WallSlam { .. }) as usize] += *damage as f64
                    }
                    Event::Collision { attacker, fighters, damage } => {
                        for x in fighters { if x != attacker { of[*attacker as usize - 1][2] += *damage as f64 } else { of[*attacker as usize - 1][3] += *damage as f64 } }
                    }
                    Event::ZoneDamage { fighter, damage } => of[*fighter as usize - 1][4] += *damage as f64,
                    Event::Pickup { fighter, kind, .. } => of[*fighter as usize - 1][5 + (*kind != PadKind::Power) as usize] += 1.0,
                    _ => {}
                }
            }
            for i in 0..2 {
                stay[i] = if s.fighters[i].pos == at[i] { stay[i] + 1 } else { 0 };
                of[i][7] = of[i][7].max(stay[i] as f64);
            }
        }
        for i in 0..2 { of[i][8] = s.fighters[i].hp.max(0) as f64 }
        let same = s.result.is_some() && s.tick as i64 - 1 == last["final_tick"].as_i64().unwrap();
        let won = last["winner"].as_i64().map_or(2, |w| if w == 0 { 2 } else { (w as usize - 1 != a) as usize });
        wins[won] += 1;
        n += 1;
        for i in 0..2 { for k in 0..9 { sum[(i != a) as usize][k] += of[i][k] } }
        println!("seed {} A sits {} {} ticks {}{}: A dealt {:.0} hp, B dealt {:.0} hp, hp at the end {:.0} and {:.0}", head["seed"], a + 1, ["A won", "B won", "draw"][won], s.tick, if same { "" } else { " (NOT THE SAME GAME)" },
            of[a][..3].iter().sum::<f64>(), of[1 - a][..3].iter().sum::<f64>(), of[a][8], of[1 - a][8]);
    }
    println!("{n} games: A won {}, B won {}, drawn {}", wins[0], wins[1], wins[2]);
    for i in 0..2 {
        let m = sum[i].map(|x| x / n.max(1) as f64);
        println!("{}: dealt {:.1} hp a game (hits {:.1}, wall slams {:.1}, collisions {:.1}), lost {:.1} to the zone, {:.2} power-ups, {:.2} health, longest stay {:.0} ticks", ["A", "B"][i], m[0] + m[1] + m[2], m[0], m[1], m[2], m[4], m[5], m[6], m[7]);
    }
}

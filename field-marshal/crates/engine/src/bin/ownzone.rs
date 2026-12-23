//! ownzone MAP FILES.own...: hp a fighter gives the closing zone, a side a game, from the lessons (each side's own record tells its own hp and
//! how long it has stood outside). One line for all files together.
use victris_engine::ownlog::Game;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let z = &e.rules.zone;
    let g: Vec<Game> = a[1..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    let (mut sides, mut hp, mut ticks, mut heavy, mut late, mut taken, mut long) = (0u32, 0i64, 0u32, 0u32, 0u32, 0i64, 0u32);
    // by the winner's and the loser's side: hp to the zone; zone ticks with the other in sight; zone ticks after 5 in a row
    // the longest a side stands on one tile: sum, 100 ticks and more; with full hp; power-ups taken; sides with none though the game went past 150 ticks
    let (mut stays, mut campers, mut power, mut none, mut lost_camp) = (0i64, 0u32, 0u32, 0u32, 0i32);
    let (mut by, mut seen, mut each) = ([0i64; 3], 0u32, Vec::new());
    for q in &g {
        long += q.recs.last().map_or(0, |r| r.tick as u32);
        for x in 0..2usize {
            let r: Vec<_> = q.recs.iter().filter(|r| r.me as usize == x).collect();
            sides += 1;
            late += r.last().is_some_and(|r| r.tick >= z.start_tick) as u32;
            let mut mine = 0i64;
            let (mut stand, mut longest, mut mypower) = (0i32, 0i32, 0u32);
            for w in r.windows(2) {
                let (a, b) = (&w[0].s.fighters[x], &w[1].s.fighters[x]);
                stand = if a.pos == b.pos { stand + w[1].tick - w[0].tick } else { 0 };
                longest = longest.max(stand);
                mypower += (b.power_until > a.power_until && b.power_until > w[1].tick) as u32;
                taken += (a.hp - b.hp).max(0) as i64;
                if b.ticks_outside > a.ticks_outside {
                    mine += (z.damage_base + z.damage_step * a.ticks_outside.div_euclid(z.damage_step_ticks)) as i64;
                    ticks += 1;
                    seen += (w[0].kind == 1 || w[0].kind == 3) as u32;
                }
            }
            hp += mine;
            heavy += (mine >= 20) as u32;
            each.push(mine as f64);
            let won = q.z as i32 * if x == 0 { 1 } else { -1 };
            by[(won + 1) as usize] += mine;
            stays += longest as i64;
            campers += (longest >= 100) as u32;
            lost_camp += if longest >= 100 { won } else { 0 };
            power += mypower;
            none += (mypower == 0 && r.last().is_some_and(|r| r.tick >= 150)) as u32;
        }
    }
    let n = sides.max(1) as f64;
    let sd = (each.iter().map(|v| (v - hp as f64 / n).powi(2)).sum::<f64>() / n).sqrt();
    println!("longest stay on one tile {:.0} ticks, 100 or more {:.1}% of the sides (their points {:.1}%); power-ups {:.2} a side a game, none in {:.1}%", stays as f64 / n, 100.0 * campers as f64 / n,
        50.0 + 50.0 * lost_camp as f64 / campers.max(1) as f64, power as f64 / n, 100.0 * none as f64 / n);
    println!("{} games of {:.0} ticks; hp to the zone a side a game {:.2} +-{:.2} ({:.1}% of the {:.0} hp lost), {:.2} ticks, {:.0}% of them with the other in sight; {:.1}% of the sides lose 20 hp or more to it; of games that get as far as the zone ({:.0}%) {:.2}; losers {:.2}, winners {:.2} a game",
        g.len(), long as f64 / g.len().max(1) as f64, hp as f64 / n, 1.96 * sd / n.sqrt(), 100.0 * hp as f64 / taken.max(1) as f64, taken as f64 / n, ticks as f64 / n, 100.0 * seen as f64 / ticks.max(1) as f64,
        100.0 * heavy as f64 / n, 100.0 * late as f64 / n, hp as f64 / late.max(1) as f64, 2.0 * by[0] as f64 / n, 2.0 * by[2] as f64 / n);
}

//! cover MAP FILE.az...: of the shots (projectiles) that fighters fired in saved lessons, how many went off while neither saw the
//! other, a game and side; the games are played again from their turns.
use victris_engine::azdata::GameLog;
use victris_engine::geom::chebyshev;
use victris_engine::rules::AttackKind;
use victris_engine::turn::AttackIn;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let (mut games, mut ticks, mut hidden) = (0u64, 0u64, 0u64);
    let (mut seen, mut unseen, mut wrong) = ([0u64; 2], [0u64; 2], 0u64);
    for f in &a[1..] {
        for g in GameLog::read_all(&std::fs::read(f).expect("a file")) {
            let mut s = e.new_match(g.seed);
            games += 1;
            for t in &g.ticks {
                let (p, q) = (s.fighters[0].pos, s.fighters[1].pos);
                let sight = chebyshev(p, q) <= e.rules.sight_radius && e.map.has_line_of_sight(p, q);
                ticks += 1;
                hidden += !sight as u64;
                for x in 0..2 {
                    if let AttackIn::Named { attack, .. } = t.turns[x].attack {
                        if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                            if sight { seen[x] += 1 } else { unseen[x] += 1 }
                        }
                    }
                }
                e.step(&mut s, &t.turns);
            }
            wrong += (s.result.is_none()) as u64;
        }
    }
    let n = games.max(1) as f64;
    println!("{games} games of {:.0} ticks, {:.0}% of them out of sight; shots a game with sight: {:.1} and {:.1}; without: {:.1} and {:.1} (seat 0, seat 1); {wrong} games without an end when played again", ticks as f64 / n, 100.0 * hidden as f64 / ticks.max(1) as f64, seen[0] as f64 / n, seen[1] as f64 / n, unseen[0] as f64 / n, unseen[1] as f64 / n);
}

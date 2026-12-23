//! owndash MAP FILES.own...: how often a side has its dash ready when the two come into sight again, after 1, 3 and 6 ticks or more out of sight; how
//! often in all ticks, in sight and out of sight; and of the dashes a side starts, how many out of sight, and how many ticks before the two meet.
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let (mut met, mut all) = ([[0u64; 2]; 3], [[0u64; 2]; 2]);
    let (mut games, mut dashes, mut soon) = (0u64, [0u64; 2], 0u64);
    let mut lost = [0u64; 2];
    for g in a[1..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        games += 1;
        // by tick: where each stands and its dash's reload, as each knows of itself
        let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0) as usize;
        let mut by = vec![[None; 2]; last + 1];
        for r in &g.recs {
            let f = &r.s.fighters[r.me as usize];
            by[r.tick as usize][r.me as usize] = Some((f.pos, f.cd_dash));
        }
        let mut hidden = 0;
        let mut since = [None::<usize>; 2];
        let mut before: Option<[i32; 2]> = None;
        let mut seen_before = false;
        for (t, two) in by.iter().enumerate() {
            let [Some(p), Some(q)] = two else { continue };
            let see = can_see(&e.rules, &e.map, p.0, q.0);
            let cd = [p.1, q.1];
            for x in 0..2 {
                all[see as usize][0] += 1;
                all[see as usize][1] += (cd[x] <= 0) as u64;
                if before.is_some_and(|b| cd[x] > b[x]) {
                    // the dash was started the tick before
                    dashes[seen_before as usize] += 1;
                    since[x] = if seen_before { None } else { Some(t) };
                }
            }
            if see && hidden > 0 {
                for x in 0..2 {
                    for (k, least) in [1, 3, 6].iter().enumerate() {
                        if hidden >= *least {
                            met[k][0] += 1;
                            met[k][1] += (cd[x] <= 0) as u64;
                        }
                    }
                    soon += since[x].is_some_and(|s| t - s <= 10) as u64;
                    since[x] = None;
                }
            }
            if !see && seen_before { for x in 0..2 { lost[0] += 1; lost[1] += (cd[x] <= 0) as u64; } }
            hidden = if see { 0 } else { hidden + 1 };
            (before, seen_before) = (Some(cd), see);
        }
    }
    let p = |v: [u64; 2]| 100.0 * v[1] as f64 / v[0].max(1) as f64;
    println!("{games} games, {:.1} meetings a side and game; dash ready as they meet {:.1}% (after 3+ ticks hidden {:.1}%, 6+ {:.1}%), as they lose sight {:.1}%; ready in all ticks in sight {:.1}%, hidden {:.1}%; dashes a side and game {:.1}, {:.0}% of them out of sight, {:.0}% within 10 ticks before they meet",
        met[0][0] as f64 / 2.0 / games as f64, p(met[0]), p(met[1]), p(met[2]), p(lost), p(all[1]), p(all[0]), (dashes[0] + dashes[1]) as f64 / 2.0 / games as f64, 100.0 * dashes[0] as f64 / (dashes[0] + dashes[1]).max(1) as f64, 100.0 * soon as f64 / (dashes[0] + dashes[1]).max(1) as f64);
}

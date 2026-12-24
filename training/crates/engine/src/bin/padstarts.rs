//! padstarts MAP OUT NEARER TURNS...: boards of our OWN games 45 to 55 turns (or WINDOW) before a pad refills, one side already nearer to it, for training
//! games to begin on (`ownplay`, MAP/starts.txt). TURNS: files of attackers/boards.sh, a line a game: MAP ID SEED TURN0,TURN1 ... (packed).
//! One line a board: "power-pad" or "health-pad" TICK SEAT SEED GAME and the turns of both up to that tick, so that both trackers live through the game as it was. SEAT is the
//! nearer side ("low-hp", asked Dec 23, 22:43Z: a fight 0 to 10 turns before a health pad refills, both with 10 to 40 hp and at most 5 tiles apart; SEAT has more hp), NEARER the least difference in steps. Of each kind as many boards with fighter 0 nearer as with fighter 1.
use std::io::Write;
use victris_engine::geom::DIR_VEC;
use victris_engine::map::PadKind;
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

/// Steps on foot from every tile to `to`.
fn steps(e: &Engine, to: [i32; 2]) -> std::collections::HashMap<[i32; 2], i32> {
    let mut d = std::collections::HashMap::from([(to, 0)]);
    let mut open = std::collections::VecDeque::from([to]);
    while let Some(p) = open.pop_front() {
        for dir in 0..8u8 {
            // (a step is as free one way as the other)
            let v = DIR_VEC[dir as usize];
            let q = [p[0] + v[0], p[1] + v[1]];
            if !e.map.step_blocked(p, dir) && !d.contains_key(&q) {
                d.insert(q, d[&p] + 1);
                open.push_back(q);
            }
        }
    }
    d
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, nearer) = (&a[0], a[2].parse::<i32>().unwrap());
    let e = Engine::shipped(map);
    // WINDOW=30,50: that many turns before the refill (45 to 55)
    let (from, to) = std::env::var("WINDOW").ok().and_then(|w| { let (a, b) = w.split_once(',')?; Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)) }).unwrap_or((45, 55));
    let turn = |h: &str| RawTurn::unpack(u32::from_str_radix(h, 16).expect("a turn"));
    let games: Vec<String> = a[3..].iter().flat_map(|f| std::fs::read_to_string(f).unwrap().lines().filter(|l| l.split(' ').next() == Some(map)).map(str::to_string).collect::<Vec<_>>()).collect();
    let mut out = std::fs::File::create(&a[1]).unwrap();
    // "late" (asked Dec 24, 00:15Z: 3% of the training's games reach tick 480): a turn from tick 440 to 469 and one from 470 to 499 of every game that gets there; SEAT has more hp
    let mut late: [Vec<String>; 2] = Default::default();
    for l in &games {
        let w: Vec<&str> = l.split(' ').filter(|x| !x.is_empty()).collect();
        let mut s = e.new_match(w[2].parse().unwrap());
        let salt = w[1].parse::<u64>().unwrap().wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for (t, x) in w[3..].iter().enumerate() {
            if s.result.is_some() { break }
            if [440 + (salt >> 40) as i32 % 30, 470 + (salt >> 20 & 0xffff) as i32 % 30].contains(&s.tick) {
                let i = (s.fighters[1].hp > s.fighters[0].hp || s.fighters[1].hp == s.fighters[0].hp && salt >> 63 == 1) as usize;
                late[i].push(format!("late {t} {i} {} {} {}", w[2], w[1], w[3..3 + t].join(" ")));
            }
            let (f, g) = x.split_once(',').unwrap();
            e.step(&mut s, &[turn(f), turn(g)]);
        }
    }
    let most = late[0].len().min(late[1].len());
    for i in 0..most { for f in &late { writeln!(out, "{}", f[i]).unwrap(); } }
    println!("late: boards {} and {}, {} written", late[0].len(), late[1].len(), 2 * most);
    for (kind, name) in [(PadKind::Power, "power-pad"), (PadKind::Health, "health-pad"), (PadKind::Health, "low-hp")] {
        let pads: Vec<(usize, _)> = e.map.pads.iter().enumerate().filter(|(_, p)| p.kind == kind).map(|(i, p)| (i, steps(&e, p.pos))).collect();
        let mut found: [Vec<String>; 2] = Default::default();
        // refills met 50 and 20 turns before, and how often a side was nearer by NEARER then
        let (mut met, mut ahead, mut long) = ([0; 2], [[0; 2]; 2], 0);
        for l in &games {
            let w: Vec<&str> = l.split(' ').filter(|x| !x.is_empty()).collect();
            let mut s = e.new_match(w[2].parse().unwrap());
            let salt = w[1].parse::<u64>().unwrap().wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut done = std::collections::HashSet::new();
            for (t, x) in w[3..].iter().enumerate() {
                if s.result.is_some() { break }
                for (n, d) in &pads {
                    let p = &s.pads[*n];
                    let left = p.respawn_tick - s.tick;
                    // (the first fill, tick 20, is every game's opening)
                    if p.available || p.respawn_tick <= 20 { continue }
                    let [x, y] = [0, 1].map(|i| d.get(&s.fighters[i].pos).copied().unwrap_or(99));
                    let near = if y - x >= nearer { Some(0) } else if x - y >= nearer { Some(1) } else { None };
                    for (k, at) in [50, 20].into_iter().enumerate() {
                        if left == at { met[k] += 1; if let Some(i) = near { ahead[k][i] += 1 } }
                    }
                    if name == "low-hp" {
                        let hp = [0, 1].map(|i| s.fighters[i].hp as i32);
                        let far = (0..2).map(|k| (s.fighters[0].pos[k] - s.fighters[1].pos[k]).abs()).max().unwrap();
                        if left == (salt >> 40) as i32 % 11 && hp.iter().all(|h| (10..=40).contains(h)) && far <= 5 && hp[0] != hp[1] && done.insert((*n, p.respawn_tick)) {
                            let i = (hp[1] > hp[0]) as usize;
                            found[i].push(format!("{name} {t} {i} {} {} {}", w[2], w[1], w[3..3 + t].join(" ")));
                        }
                        continue;
                    }
                    // (which turn of the window goes by the game's number)
                    if left == from + (salt >> 40) as i32 % (to - from + 1) && done.insert((*n, p.respawn_tick)) {
                        if let Some(i) = near { found[i].push(format!("{name} {t} {i} {} {} {}", w[2], w[1], w[3..3 + t].join(" "))) }
                    }
                }
                let (f, g) = x.split_once(',').unwrap();
                e.step(&mut s, &[turn(f), turn(g)]);
            }
            long += s.tick;
        }
        let most = found[0].len().min(found[1].len());
        for i in 0..most { for f in &found { writeln!(out, "{}", f[i]).unwrap(); } }
        println!("{name}: {} games of {} ticks; refills met 50 and 20 turns before {met:?}, a side nearer by {nearer} or more {ahead:?}; boards {} and {}, {} written", games.len(), long as usize / games.len().max(1), found[0].len(), found[1].len(), 2 * most);
    }
}

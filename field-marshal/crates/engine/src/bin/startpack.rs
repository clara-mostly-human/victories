//! startpack OUT < REPLAY FILES (one path a line, plain .jsonl): boards of real games from which lesson games of an attacker begin (`ownplay`, attack.txt `starts=OUT`).
//! One line a board: KIND TICK SEAT SEED GAME and the turns of both fighters up to that tick, packed, so that both trackers live through the game as it was.
//! KIND power: one fighter alone has just got a power-up, SEAT is that fighter; close: 3 to 4 tiles apart in sight, nobody powered, both dashes ready and SEAT's gun loaded.
use std::io::Write;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::state::FState;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut n, mut bad) = ([0; 2], 0);
    let mut files: std::collections::BTreeMap<String, std::fs::File> = Default::default();
    for path in std::io::stdin().lines().map(|l| l.unwrap()) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(r) = parse_replay(&text) else { bad += 1; continue };
        let map = r.engine.map.name.clone();
        let e = Engine::shipped(&map);
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Projectile { .. })).unwrap();
        let mut s = e.new_match(r.seed);
        let (mut found, mut last) = (Vec::new(), [-99i32; 3]);
        for (t, k) in r.ticks.iter().enumerate() {
            if s.result.is_some() { break }
            let t = t as i32;
            let [f, g] = &s.fighters;
            let hot = [f, g].map(|f| (f.power_until - s.tick).max(0) * (f.power_until > 0) as i32);
            let hot = hot.map(|h| if h > 1000 { 0 } else { h });
            for i in 0..2 {
                if hot[i] >= 25 && hot[1 - i] == 0 && t - last[i] >= 40 { found.push(("power", t, i)); last[i] = t; }
            }
            let d = (f.pos[0] - g.pos[0]).abs().max((f.pos[1] - g.pos[1]).abs());
            if hot == [0, 0] && (3..=4).contains(&d) && f.cd_dash == 0 && g.cd_dash == 0 && f.state == FState::Idle && g.state == FState::Idle && can_see(&e.rules, &e.map, f.pos, g.pos) && t - last[2] >= 30 && t >= 15 {
                let i = (r.seed as usize + t as usize) % 2;
                let i = if s.fighters[i].cd_attack[gun] == 0 { i } else { 1 - i };
                if s.fighters[i].cd_attack[gun] == 0 { found.push(("close", t, i)); last[2] = t; }
            }
            e.step(&mut s, &k.turns);
        }
        // the engine here plays the game as it was
        let same = s.result.as_ref().is_some_and(|x| Some(x.winner.map(|w| w as i64)) == r.result.as_ref().map(|r| r.winner));
        if !same { bad += 1; continue }
        let out = files.entry(map.clone()).or_insert_with(|| std::fs::File::create(format!("{}-{map}.txt", a[0])).unwrap());
        let g = path.rsplit('/').next().unwrap().split('.').next().unwrap();
        for (kind, t, i) in found {
            n[(kind == "close") as usize] += 1;
            let Some(turns) = r.ticks[..t as usize].iter().map(|k| Some(format!("{:x},{:x}", k.turns[0].pack()?, k.turns[1].pack()?))).collect::<Option<Vec<String>>>() else { continue };
            writeln!(out, "{kind} {t} {i} {} {g} {}", r.seed, turns.join(" ")).unwrap();
        }
    }
    println!("{} power, {} close, {bad} games left out", n[0], n[1]);
}

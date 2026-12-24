//! Plays the games again that `play` wrote with PLAY_TURNS=1, and checks the hp of every line:  again MAP FILE
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
use victris_engine::{Engine, RawTurn};

fn turn(t: &str) -> RawTurn {
    let mut r = RawTurn::IDLE;
    let n = |s: &str| s.split(|c: char| !(c.is_ascii_digit() || c == '-')).filter(|v| !v.is_empty()).map(|v| v.parse::<i32>().unwrap()).collect::<Vec<_>>();
    if t.contains("shout") || t.contains("Bad") { panic!("a turn that is not known here: {t}"); }
    if let Some(i) = t.find("step ") { r.mv = DirIn::Dir(n(&t[i..])[0] as u8); }
    if let Some(i) = t.find("dash ") { r.dash = DirIn::Dir(n(&t[i..])[0] as u8); }
    if let Some(i) = t.find("attack ") { let v = n(&t[i..]); r.attack = AttackIn::Named { attack: v[0] as u8, target: TargetIn::Tile([v[1], v[2]]) }; }
    if let Some(i) = t.find("Named { attack: ") { r.attack = AttackIn::Named { attack: n(&t[i..])[0] as u8, target: TargetIn::Missing }; }
    r
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let (mut s, mut seat, mut lines, mut wrong, mut game) = (e.new_match(0), 0usize, 0, 0, 0);
    let end = |game: i64, s: &victris_engine::State, seat: usize, lines: u32, wrong: u32| if lines > 0 { println!("game {game}: {lines} turns, {wrong} with another hp than in the file, ended {} at tick {}, hp of A less B {}", s.result.is_some(), s.tick, s.fighters[seat].hp - s.fighters[1 - seat].hp) };
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        if let Some(j) = l.strip_prefix("START ") {
            let j: serde_json::Value = serde_json::from_str(j).unwrap();
            (s, seat, lines, wrong, game) = (e.new_match(j["seed"].as_i64().unwrap()), j["seat_of_A"].as_u64().unwrap() as usize, 0, 0, j["game"].as_i64().unwrap());
        } else if let Some(j) = l.strip_prefix("TURN ") {
            let j: serde_json::Value = serde_json::from_str(j).unwrap();
            while (s.tick as i64) < j["tick"].as_i64().unwrap() && s.result.is_none() { e.step(&mut s, &[RawTurn::IDLE; 2]); }
            lines += 1;
            if [s.fighters[seat].hp, s.fighters[1 - seat].hp].iter().zip(j["hp"].as_array().unwrap()).any(|(h, w)| *h as i64 != w.as_i64().unwrap()) || s.tick as i64 != j["tick"].as_i64().unwrap() { wrong += 1; }
            let mut pair = [RawTurn::IDLE; 2];
            pair[seat] = turn(j["A"]["turn"].as_str().unwrap());
            pair[1 - seat] = turn(j["B"]["turn"].as_str().unwrap());
            e.step(&mut s, &pair);
        } else if l.starts_with("GAME ") {
            while s.result.is_none() { e.step(&mut s, &[RawTurn::IDLE; 2]); }
            end(game, &s, seat, lines, wrong);
            println!("   in the file: {}", l.split(" lines").next().unwrap());
            lines = 0;
        }
    }
}

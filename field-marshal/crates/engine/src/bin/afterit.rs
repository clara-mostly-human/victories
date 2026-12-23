//! afterit LIST: "FILE SEAT TICK ..." a line: what came after that tick in the real game, for SEAT: hp lost and dealt in the next 8 ticks, hp lead after 20 and 40 ticks less the lead then, power-ups by tick 24, the other's | shots and
//! frosts of the other from that tick to tick 24
use victris_engine::replay::parse_replay;
fn main() {
    for l in std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (x, at) = (w[1].parse::<usize>().unwrap(), w[2].parse::<usize>().unwrap());
        let r = parse_replay(&std::fs::read_to_string(w[0]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut v = vec![s];
        for t in &r.ticks { if s.result.is_some() { break; } r.engine.step(&mut s, &t.turns); v.push(s); }
        let g = |t: usize| &v[t.min(v.len() - 1)];
        let lead = |t: usize| g(t).fighters[x].hp - g(t).fighters[1 - x].hp;
        let hp = |t: usize, x: usize| g(t).fighters[x].hp;
        let took = |x: usize| (18..24).filter(|t| g(t + 1).fighters[x].power_until > g(*t).fighters[x].power_until.max(*t as i32 + 1)).count();
        let mut ids: Vec<(u8, u32)> = (at..25).flat_map(|t| { let s = g(t + 1); s.projectiles().iter().filter(|p| p.owner as usize != x).map(|p| (0, p.id)).chain(s.areas().iter().filter(|p| p.owner as usize != x && p.launched_tick >= at as i32).map(|p| (1, p.id))).collect::<Vec<_>>() }).collect();
        ids.sort(); ids.dedup();
        println!("{} {at} {} {} {} {} {} {} {} {}", w[3], hp(at, x) - hp(at + 8, x), hp(at, 1 - x) - hp(at + 8, 1 - x), lead(at + 20) - lead(at), lead(at + 40) - lead(at), took(x), took(1 - x), ids.iter().filter(|i| i.0 == 0).count(), ids.iter().filter(|i| i.0 == 1).count());
    }
}

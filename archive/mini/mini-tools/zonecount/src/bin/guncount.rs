// For each replay (.jsonl): each fighter's gun shots, in sight and at an opponent out of sight when it decided, how many hit it, how many of those off a wall, for how much.
use serde_json::json;
use victris_engine::{events::Event, geom::chebyshev, replay::parse_replay, rules::AttackKind};
struct Shot { id: u32, owner: usize, blind: bool, damage: i64, off_wall: bool, hit: bool }
fn main() {
    for f in std::env::args().skip(1) {
        let r = match parse_replay(&std::fs::read_to_string(&f).unwrap()) { Ok(r) => r, Err(e) => { println!("{}", json!({"file": f, "error": e})); continue } };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut shots: Vec<Shot> = vec![];
        let (mut wrong, mut hidden) = (0, 0);
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            let blind = chebyshev(a, b) > e.rules.sight_radius || !e.map.has_line_of_sight(a, b);
            hidden += blind as i32;
            let mut ev = vec![];
            e.step_events(&mut s, &t.turns, &mut ev);
            if let Some(h) = &t.hash { if e.state_hash(&s) != *h { wrong += 1; } }
            // a shot's hit comes right before its end
            let mut last: Option<(i64, bool)> = None;
            for x in &ev { match x {
                Event::ProjectileSpawn { projectile, owner, .. } => shots.push(Shot { id: *projectile, owner: (*owner - 1) as usize, blind, damage: 0, off_wall: false, hit: false }),
                Event::Hit { attack, damage, ricochet, .. } if matches!(e.rules.attacks[*attack as usize].kind, AttackKind::Projectile { .. }) => last = Some((*damage as i64, *ricochet)),
                Event::ProjectileEnd { projectile, reason, .. } if *reason == "hit" => {
                    let (d, w) = last.take().expect("a hit before its shot's end");
                    let p = shots.iter_mut().find(|p| p.id == *projectile).expect("the shot");
                    p.hit = true; p.damage = d; p.off_wall = w;
                }
                _ => {}
            } }
        }
        let side = |i: usize| { let c = |blind: bool| { let v: Vec<_> = shots.iter().filter(|p| p.owner == i && p.blind == blind).collect(); json!({"fired": v.len(), "hit": v.iter().filter(|p| p.hit).count(), "off_wall": v.iter().filter(|p| p.off_wall).count(), "damage": v.iter().map(|p| p.damage).sum::<i64>()}) }; json!({"seen": c(false), "blind": c(true)}) };
        println!("{}", json!({"file": f, "map": e.map.name, "bots": r.bots, "winner": s.result.as_ref().and_then(|x| x.winner), "ticks": s.tick, "hidden": hidden, "wrong": wrong, "s": [side(0), side(1)]}));
    }
}

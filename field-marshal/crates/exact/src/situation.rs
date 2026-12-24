//! A whole situation out of the engine's own JSON (`Engine::state_json`), as the lists of solved
//! positions and the bot's list of misses hold it: with it a position can be looked up or solved
//! without the game it comes from.

use serde_json::Value;
use victris_engine::geom::P;
use victris_engine::state::{Area, Projectile, NO_BUFF};
use victris_engine::{Engine, FState, State};

/// `None` when anything is missing or cannot be of this map and these rules, or the match is over.
/// The JSON does not name its map, and columns-21 and pillars-21 have the same pads: whoever keeps
/// a situation has to keep the map's name with it.
pub fn from_json(e: &Engine, v: &Value) -> Option<State> {
    let int = |v: &Value, k: &str| v.get(k).and_then(Value::as_i64).map(|n| n as i32);
    let yes = |v: &Value, k: &str| v.get(k).and_then(Value::as_bool);
    let two = |v: &Value, k: &str| -> Option<P> {
        let a = v.get(k)?.as_array()?;
        Some([a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32])
    };
    let weapon = |v: &Value| v.get("attack").and_then(Value::as_str).and_then(|n| e.rules.attack_index(n));
    if !v.get("result")?.is_null() {
        return None;
    }
    let mut s = e.new_match(v.get("seed")?.as_i64()?);
    s.tick = int(v, "tick")?;
    s.rng = v.get("rng")?.get("s")?.as_str()?.parse().ok()?;
    s.zone_radius = int(v.get("zone")?, "radius")?;
    s.next_projectile_id = int(v, "next_projectile_id")? as u32;
    let fighters = v.get("fighters")?.as_array()?;
    if fighters.len() != 2 {
        return None;
    }
    for (f, v) in s.fighters.iter_mut().zip(fighters) {
        let cd = v.get("cooldowns")?;
        f.pos = two(v, "pos")?;
        if e.map.is_wall(f.pos) {
            return None;
        }
        f.hp = int(v, "hp")?;
        let state = v.get("state")?.as_str()?;
        f.state = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead].into_iter().find(|k| k.name() == state)?;
        f.state_end = int(v, "state_end")?;
        (f.cd_move, f.cd_dash, f.cd_shout) = (int(cd, "move")?, int(cd, "dash")?, int(cd, "shout")?);
        for (i, a) in e.rules.attacks.iter().enumerate() {
            f.cd_attack[i] = int(cd, &a.name)?;
        }
        f.ticks_outside = int(v, "ticks_outside")?;
        (f.alive, f.invulnerable) = (yes(v, "alive")?, yes(v, "invulnerable")?);
        f.damage_dealt = int(v, "damage_dealt")?;
        f.power_until = int(v.get("buffs")?, "power").unwrap_or(NO_BUFF);
    }
    let pads = v.get("pickups")?.as_array()?;
    if pads.len() != e.map.pads.len() {
        return None;
    }
    for (i, v) in pads.iter().enumerate() {
        if two(v, "pos")? != e.map.pads[i].pos {
            return None;
        }
        (s.pads[i].available, s.pads[i].respawn_tick) = (yes(v, "available")?, int(v, "respawn_tick")?);
    }
    let shots = v.get("projectiles")?.as_array()?;
    let areas = v.get("areas")?.as_array()?;
    if shots.len() > s.projectiles.len() || areas.len() > s.areas.len() {
        return None;
    }
    for (p, v) in s.projectiles.iter_mut().zip(shots) {
        *p = Projectile {
            id: int(v, "id")? as u32,
            owner: (int(v, "owner")? - 1) as u8,
            attack: weapon(v)?,
            origin: two(v, "origin")?,
            target: two(v, "target")?,
            traveled: int(v, "traveled")?,
            max_travel: int(v, "max_travel")?,
            pos: two(v, "pos")?,
            exact_pos: two(v, "exact_pos")?,
            speed: int(v, "speed")?,
            damage: int(v, "damage")?,
            bounces_left: int(v, "bounces_left")?,
        };
    }
    for (a, v) in s.areas.iter_mut().zip(areas) {
        *a = Area {
            id: int(v, "id")? as u32,
            owner: (int(v, "owner")? - 1) as u8,
            attack: weapon(v)?,
            pos: two(v, "pos")?,
            origin: two(v, "origin")?,
            launched_tick: int(v, "launched_tick")?,
            explodes_tick: int(v, "explodes_tick")?,
            radius: int(v, "radius")?,
            damage: int(v, "damage")?,
            slow: int(v, "slow")?,
        };
    }
    (s.n_projectiles, s.n_areas) = (shots.len() as u8, areas.len() as u8);
    Some(s)
}

/// The same the other way.
pub fn to_json(e: &Engine, s: &State) -> Value {
    let mut text = String::new();
    e.state_json(s, &mut text);
    serde_json::from_str(&text).expect("a state")
}

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::turn::RawTurn;

    /// Games of random turns: every situation reads back as it was, and plays on the same.
    #[test]
    fn a_situation_reads_back_as_it_was() {
        for map in ["columns-21", "pillars-21", "arena-21"] {
            let e = Engine::shipped(map);
            let mut x = 0x9e37_79b9_7f4a_7c15u64;
            let mut roll = move |n: usize| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 20) as usize % n
            };
            let (mut met, mut shots) = (0, 0);
            for seed in 0..12 {
                let mut s = e.new_match(1000 + seed);
                let mut lists = [Vec::new(), Vec::new()];
                while s.result.is_none() {
                    let v = to_json(&e, &s);
                    let mut back = from_json(&e, &v).expect("reads back");
                    assert_eq!(to_json(&e, &back), v);
                    for (side, l) in lists.iter_mut().enumerate() {
                        l.clear();
                        victris_engine::pvnet::turns(&e, &s, side, l);
                    }
                    let t: [RawTurn; 2] = [0, 1].map(|i| lists[i].get(roll(lists[i].len().max(1))).copied().unwrap_or(RawTurn::IDLE));
                    e.step(&mut s, &t);
                    e.step(&mut back, &t);
                    assert_eq!(to_json(&e, &back), to_json(&e, &s));
                    (met, shots) = (met + 1, shots + s.n_projectiles as usize + s.n_areas as usize);
                }
            }
            assert!(met > 500 && shots > 200, "{map}: {met} situations, {shots} shots and blasts in them");
        }
    }
}

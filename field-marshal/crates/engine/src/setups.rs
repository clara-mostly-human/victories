//! Winning setups marked on the movement map and worked backwards.
//!
//! A setup is a pattern found in played games: both fighters' tiles, how long each may still wait
//! for a step and a dash, and beside the position what our weapons have to have ready and theirs
//! not. One JSON object a line:
//!
//! ```json
//! {"id": "w1", "me": [2, 5], "them": [3, 5], "me_step": [0, 1], "me_dash": [0, 11],
//!  "them_step": [0, 1], "them_dash": [1, 10], "needs": {"push": 0}, "theirs": {"gun": 2},
//!  "gain": 15, "ticks": 1}
//! ```
//!
//! `me_step` to `them_dash` are the least and most ticks still to wait (left out: any). `needs` is
//! the most our gun, push and frost may still wait, and `"power": true` when we need the power-up;
//! `theirs` is the least theirs must still wait, `"them_no_power": true` when they must not have it. What is left out or null doesn't matter. The
//! position is the one before the first move that cashes the setup in.
//!
//! The weapons' waits only run down while nobody attacks, so they need no place in the position:
//! `Setups::marked` gives the setups that are on after so many ticks, and `Setups::force` hands
//! `MoveMap::back` a different set for every tick.

use crate::geom::P;
use crate::movemap::{Layer, MoveMap, Wait};
use serde_json::Value;

/// The weapons in the order the waits are kept in.
pub const WEAPONS: [&str; 3] = ["gun", "push", "frost"];

/// What a fighter has beside its place on the movement map, as it stands before a turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arms {
    /// ticks until gun, push and frost may be used again
    pub waits: [i32; 3],
    /// ticks the power-up still runs
    pub power: i32,
}

impl Arms {
    /// The same after `ticks` in which it attacks with nothing.
    pub fn after(&self, ticks: i32) -> Arms {
        Arms { waits: self.waits.map(|w| (w - ticks).max(0)), power: (self.power - ticks).max(0) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub id: String,
    pub me: P,
    pub them: P,
    /// least and most wait for a step and for a dash: ours, theirs
    pub mine: [[i32; 2]; 2],
    pub other: [[i32; 2]; 2],
    pub needs: [Option<i32>; 3],
    pub power: bool,
    pub theirs: [Option<i32>; 3],
    /// not when they have the power-up
    pub no_power: bool,
    pub gain: f64,
    pub ticks: i32,
}

impl Setup {
    fn read(v: &Value) -> Result<Setup, String> {
        let known = |v: &Value, names: &[&str]| match v.as_object().and_then(|o| o.keys().find(|k| !names.contains(&k.as_str()))) {
            Some(k) => Err(format!("does not know \"{k}\"")),
            None => Ok(()),
        };
        // a setup that starts slowed or stunned is no position of the movement map
        for k in ["slowed", "stunned"] {
            if v.get(k).is_some_and(|x| !x.is_null() && *x != Value::Bool(false)) {
                return Err(format!("starts {k}, which the movement map does not hold"));
            }
        }
        let pair = |k: &str| -> Result<Option<P>, String> {
            match v.get(k).filter(|x| !x.is_null()) {
                None => Ok(None),
                Some(x) => match x.as_array().map(|a| a.iter().map(|n| n.as_i64()).collect::<Vec<_>>()).as_deref() {
                    Some([Some(a), Some(b)]) => Ok(Some([*a as i32, *b as i32])),
                    _ => Err(format!("\"{k}\" is not two whole numbers")),
                },
            }
        };
        let tile = |k: &str| pair(k)?.ok_or(format!("has no \"{k}\""));
        let range = |k: &str| Ok::<_, String>(pair(k)?.unwrap_or([0, i32::MAX]));
        let arms = |k: &str| -> Result<[Option<i32>; 3], String> {
            let Some(o) = v.get(k).filter(|x| !x.is_null()) else { return Ok([None; 3]) };
            known(o, &["gun", "push", "frost", "power"])?;
            Ok(WEAPONS.map(|w| o.get(w).and_then(Value::as_i64).map(|n| n as i32)))
        };
        Ok(Setup {
            id: v.get("id").map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).unwrap_or_default(),
            me: tile("me")?,
            them: tile("them")?,
            mine: [range("me_step")?, range("me_dash")?],
            other: [range("them_step")?, range("them_dash")?],
            needs: arms("needs")?,
            power: v.get("needs").and_then(|n| n.get("power")).and_then(Value::as_bool).unwrap_or(false),
            theirs: arms("theirs")?,
            no_power: v.get("them_no_power").and_then(Value::as_bool).unwrap_or(false),
            gain: v.get("gain").and_then(Value::as_f64).ok_or("has no \"gain\"")?,
            ticks: v.get("ticks").and_then(Value::as_i64).unwrap_or(0) as i32,
        })
    }

    /// Is it on with these weapons?
    pub fn on(&self, ours: &Arms, theirs: &Arms) -> bool {
        (0..3).all(|k| self.needs[k].is_none_or(|most| ours.waits[k] <= most) && self.theirs[k].is_none_or(|least| theirs.waits[k] >= least))
            && (!self.power || ours.power > 0)
            && !(self.no_power && theirs.power > 0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Setups {
    pub all: Vec<Setup>,
}

impl Setups {
    /// Reads one setup a line. Lines that cannot be used are returned with the reason.
    pub fn read(m: &MoveMap, text: &str) -> (Setups, Vec<String>) {
        let (mut all, mut refused) = (Vec::new(), Vec::new());
        for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let setup = serde_json::from_str::<Value>(line).map_err(|e| e.to_string()).and_then(|v| Setup::read(&v)).and_then(|s| {
                if s.me == s.them || !m.is_floor(s.me) || !m.is_floor(s.them) {
                    Err(format!("{:?} and {:?} are not two floor tiles", s.me, s.them))
                } else {
                    Ok(s)
                }
            });
            match setup {
                Ok(s) => all.push(s),
                Err(why) => refused.push(format!("line {}: {why}", i + 1)),
            }
        }
        (Setups { all }, refused)
    }

    /// The positions in which one of the setups worth at least `gain` is on with these weapons.
    pub fn marked(&self, m: &MoveMap, ours: &Arms, theirs: &Arms, gain: f64) -> Layer {
        let mut l = m.none();
        let within = |r: &[[i32; 2]; 2], w: Wait| r[0][0] <= w.step && w.step <= r[0][1] && r[1][0] <= w.dash && w.dash <= r[1][1];
        for s in self.all.iter().filter(|s| s.gain >= gain && s.on(ours, theirs)) {
            m.mark(&mut l, s.me, s.them, |w| within(&s.mine, w), |w| within(&s.other, w));
        }
        l
    }

    /// From where we can make sure of one of the setups worth at least `gain` within `ticks`
    /// ticks, whatever they do with their feet, the weapons now being as given. Entry `j` is the
    /// answer for the position after `j` ticks; entry 0 is for now.
    pub fn force(&self, m: &MoveMap, ours: &Arms, theirs: &Arms, gain: f64, ticks: usize) -> Vec<Layer> {
        let on = |j: usize| self.marked(m, &ours.after(j as i32), &theirs.after(j as i32), gain);
        let mut out = vec![on(ticks)];
        for j in (0..ticks).rev() {
            let l = m.back(Some(&on(j)), None, &out[out.len() - 1]);
            out.push(l);
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    const LINES: &str = r#"
{"id":"a","me":[2,5],"them":[3,5],"me_step":[0,1],"me_dash":[0,11],"them_step":[0,1],"them_dash":[1,10],"needs":{"gun":null,"push":0,"frost":null,"power":false},"theirs":null,"gain":15,"ticks":1}
{"id":"b","me":[9,3],"them":[9,5],"needs":{"gun":2,"power":true},"theirs":{"gun":3},"gain":6,"ticks":2,"moves":["dash S"],"escapes":3}
{"id":"c","me":[7,1],"them":[3,5],"gain":1}
{"id":"d","me":[2,1],"them":[3,5],"gain":1,"stunned":true}
{"id":"e","me":[2,1],"them":[3,5],"needs":{"rocket":1},"gain":1}
"#;

    #[test]
    fn lines_are_read_and_marked_when_the_weapons_allow() {
        let m = MoveMap::new(&Engine::shipped("columns-21"), |_| true);
        let (s, refused) = Setups::read(&m, LINES);
        assert_eq!(s.all.len(), 2);
        assert_eq!(refused.len(), 3, "{refused:?}");
        let count = |ours: Arms, theirs: Arms, gain: f64| m.count(&s.marked(&m, &ours, &theirs, gain));
        let ready = Arms::default();
        // a: all 22 waits of ours with the 19 of theirs that have a dash wait of 1 to 10
        assert_eq!(count(ready, ready, 0.0), 22 * 19);
        assert_eq!(count(Arms { waits: [0, 1, 0], power: 0 }, ready, 0.0), 0);
        let b = (Arms { waits: [2, 5, 0], power: 9 }, Arms { waits: [3, 0, 0], power: 0 });
        assert_eq!(count(b.0, b.1, 0.0), 22 * 22);
        assert_eq!(count(b.0, b.1, 7.0), 0);
        assert_eq!(count(Arms { power: 0, ..b.0 }, b.1, 0.0), 0);
    }

    #[test]
    fn a_setup_counts_from_the_tick_its_weapon_is_ready() {
        let m = MoveMap::new(&Engine::shipped("columns-21"), |_| true);
        let (s, _) = Setups::read(&m, LINES);
        let ready = Arms::default();
        let slow = Arms { waits: [0, 2, 0], power: 0 };
        let f = s.force(&m, &slow, &ready, 0.0, 3);
        assert_eq!(f.len(), 4);
        // the push is ready after two ticks: from then on it is the plain question with fewer ticks
        let plain = s.force(&m, &ready, &ready, 0.0, 1);
        assert!(f[2] == plain[0] && f[3] == plain[1]);
        // before that no position counts for being a setup, only for leading to one
        assert!(f[1] == m.back(None, None, &f[2]) && f[0] == m.back(None, None, &f[1]));
        assert!(m.count(&f[2]) > m.count(&f[3]) && m.count(&f[1]) > 0);
    }
}

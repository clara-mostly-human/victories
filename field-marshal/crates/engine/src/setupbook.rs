//! The setups of a file looked up by position: which one is on for a fighter right now, what it
//! wins and how it is played.
//!
//! The file is the one of "winning setups" (one JSON object a line, `setups` has the form). A
//! setup there holds for its four mirror images. `me_step`, `me_dash` and `needs` are the most we
//! may still wait, `them_step`, `them_dash` and `theirs` the least they must still wait;
//! `me_blocked` / `them_blocked` are ticks in which a fighter can do nothing at all (it just
//! dashed, or is stunned). `gain` is the hp the turn in `moves` makes sure of over `ticks` ticks
//! with best play by both, without shots in the air, pads and the zone; `net` the same less what the
//! abilities it spends cost in the ticks after it.

use crate::geom::P;
use crate::rules::AttackKind;
use crate::state::{FState, State, NO_BUFF};
use crate::turn::{AttackIn, DirIn, TargetIn};
use crate::{Engine, RawTurn};
use serde_json::Value;
use std::collections::HashMap;

/// What a fighter still waits for: blocked, step, dash, gun, push, frost.
pub type Waits = [u8; 6];
/// As a wait of ours in a setup: any.
pub(crate) const ANY: u8 = u8::MAX;

/// Which attacks are the gun, the push and the frost burst.
pub fn weapons(e: &Engine) -> [usize; 3] {
    let kind = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap_or(0);
    [
        kind(|k| matches!(k, AttackKind::Projectile { .. })),
        kind(|k| matches!(k, AttackKind::Burst { .. })),
        kind(|k| matches!(k, AttackKind::Area { .. })),
    ]
}

/// `Waits` of fighter `i` and for how many ticks its power-up still runs, the one to come counted.
pub fn waits(s: &State, i: usize, weapons: &[usize; 3]) -> (Waits, i32) {
    let f = &s.fighters[i];
    let blocked = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).max(0) };
    let power = if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick + 1).max(0) };
    let [gun, push, frost] = weapons.map(|w| f.cd_attack[w]);
    ([blocked, f.cd_move, f.cd_dash, gun, push, frost].map(|w| w.clamp(0, ANY as i32 - 1) as u8), power)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// the most we may wait
    pub most: Waits,
    /// the least they must wait
    pub least: Waits,
    /// we need the power-up for this many ticks more (0: we don't); they must not have it
    pub power: u8,
    pub no_power: bool,
    pub gain: f32,
    /// `gain` less what is spent for it
    pub net: f32,
    pub ticks: u8,
    /// the turns to play, each with its share, in `Book::turns`
    first: u32,
    turns: u8,
    /// which line of the file
    pub line: u32,
}

impl Entry {
    /// Is it on, by what both wait for and how long their power-ups still run?
    pub fn on(&self, me: &(Waits, i32), them: &(Waits, i32)) -> bool {
        self.feet(&[me.0[0], me.0[1], me.0[2]], &[them.0[0], them.0[1], them.0[2]]) && self.armed(me, them)
    }

    /// The part of it that asks for the feet: blocked, step, dash.
    pub fn feet(&self, me: &[u8; 3], them: &[u8; 3]) -> bool {
        (0..3).all(|k| me[k] <= self.most[k] && them[k] >= self.least[k])
    }

    /// The part of it that asks for the weapons and the power-ups.
    pub fn armed(&self, me: &(Waits, i32), them: &(Waits, i32)) -> bool {
        (3..6).all(|k| me.0[k] <= self.most[k] && them.0[k] >= self.least[k]) && me.1 >= self.power as i32 && (!self.no_power || them.1 == 0)
    }
}

/// A setup that is on: the line of the file, and the mirror image it is on in.
#[derive(Clone, Copy, Debug)]
pub struct On<'a> {
    pub entry: &'a Entry,
    mirror: (bool, bool),
}

pub struct Book {
    /// by our tile and theirs as the file has them, the most `net` first
    at: HashMap<(P, P), Vec<Entry>>,
    turns: Vec<(f32, RawTurn)>,
    /// the ways to turn the map that take it onto itself
    mirrors: Vec<(bool, bool)>,
    size: (i32, i32),
    /// which attacks are the gun, the push and the frost burst
    weapons: [usize; 3],
    pub lines: usize,
}

impl Book {
    /// Reads the file's text for the map and rules of `e`. Lines that cannot be used are returned
    /// with the reason.
    pub fn read(e: &Engine, text: &str) -> (Book, Vec<String>) {
        let weapons = weapons(e);
        let (w, h) = (e.map.w, e.map.h);
        let floor = |p: P| p[0] >= 0 && p[1] >= 0 && p[0] < w && p[1] < h && !e.map.is_wall(p);
        // a mirror may be used when it takes the map onto itself
        let mirrors: Vec<(bool, bool)> = [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .filter(|m| (0..w * h).all(|i| floor([i % w, i / w]) == floor(flip([i % w, i / w], *m, (w, h)))))
            .collect();
        let mut book = Book { at: HashMap::new(), turns: Vec::new(), mirrors, size: (w, h), weapons, lines: 0 };
        let mut refused = Vec::new();
        for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let read = serde_json::from_str::<Value>(l).map_err(|e| e.to_string()).and_then(|v| entry(e, &v, i as u32));
            match read {
                Ok((me, them, turns, x)) if me != them && floor(me) && floor(them) => {
                    book.lines += 1;
                    let first = book.turns.len() as u32;
                    book.at.entry((me, them)).or_default().push(Entry { first, turns: turns.len() as u8, ..x });
                    book.turns.extend(turns);
                }
                Ok(_) => refused.push(format!("line {}: not two floor tiles", i + 1)),
                Err(why) => refused.push(format!("line {}: {why}", i + 1)),
            }
        }
        for v in book.at.values_mut() {
            v.sort_by(|a, b| b.net.total_cmp(&a.net).then(b.gain.total_cmp(&a.gain)).then(a.line.cmp(&b.line)));
            v.shrink_to_fit();
        }
        (book, refused)
    }

    /// The setup that wins fighter `x` most here, if one is on.
    pub fn on(&self, s: &State, x: usize) -> Option<On<'_>> {
        let (at, to) = (s.fighters[x].pos, s.fighters[1 - x].pos);
        let mut waiting = None;
        self.best(at, to, |t| {
            let (me, them) = waiting.get_or_insert_with(|| (waits(s, x, &self.weapons), waits(s, 1 - x, &self.weapons)));
            t.on(me, them)
        })
    }

    /// The setup with the most `net` for a fighter on `at` against one on `to` that passes `on`.
    pub fn best(&self, at: P, to: P, mut on: impl FnMut(&Entry) -> bool) -> Option<On<'_>> {
        let mut best: Option<On> = None;
        for &mirror in &self.mirrors {
            let Some(list) = self.at.get(&(flip(at, mirror, self.size), flip(to, mirror, self.size))) else { continue };
            let found = list.iter().take_while(|t| best.is_none_or(|b| t.net > b.entry.net)).find(|t| on(t));
            best = found.map(|entry| On { entry, mirror }).or(best);
        }
        best
    }

    /// Every setup of the file for a fighter on `at` against one on `to`, in no order.
    pub fn all(&self, at: P, to: P) -> impl Iterator<Item = &Entry> {
        self.mirrors.iter().filter_map(move |m| self.at.get(&(flip(at, *m, self.size), flip(to, *m, self.size)))).flatten()
    }

    /// The turns to play for a setup that is on, each with its share.
    pub fn turns(&self, on: &On) -> Vec<(f32, RawTurn)> {
        let from = on.entry.first as usize;
        self.turns[from..from + on.entry.turns as usize].iter().map(|(p, t)| (*p, mirrored(t, on.mirror, self.size.0, self.size.1))).collect()
    }

    pub fn weapons(&self) -> &[usize; 3] {
        &self.weapons
    }
}

fn flip(p: P, m: (bool, bool), (w, h): (i32, i32)) -> P {
    [if m.0 { w - 1 - p[0] } else { p[0] }, if m.1 { h - 1 - p[1] } else { p[1] }]
}

/// One line: our tile, theirs, the turns and the rest.
pub(crate) fn entry(e: &Engine, v: &Value, line: u32) -> Result<(P, P, Vec<(f32, RawTurn)>, Entry), String> {
    let pair = |k: &str| -> Option<[i32; 2]> {
        let a = v.get(k)?.as_array()?;
        Some([a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32])
    };
    let of = |o: &str, k: &str| v.get(o).and_then(|o| o.get(k));
    let number = |o: &str, k: &str| of(o, k).and_then(Value::as_i64).map(|n| n as u8);
    let yes = |o: &str, k: &str| of(o, k).and_then(Value::as_bool).unwrap_or(false);
    let blocked = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0) as u8;
    let gain = v.get("gain").and_then(Value::as_f64).ok_or("has no \"gain\"")? as f32;
    let turns: Vec<(f32, RawTurn)> = v
        .get("moves")
        .and_then(Value::as_array)
        .ok_or("has no \"moves\"")?
        .iter()
        .filter_map(|m| Some((m.get(0)?.as_f64()? as f32, RawTurn::from_json(m.get(1), &e.rules))))
        .collect();
    if turns.is_empty() {
        return Err("has no moves".into());
    }
    Ok((
        pair("me").ok_or("has no \"me\"")?,
        pair("them").ok_or("has no \"them\"")?,
        turns,
        Entry {
            most: [
                blocked("me_blocked"),
                pair("me_step").map_or(ANY, |p| p[1] as u8),
                pair("me_dash").map_or(ANY, |p| p[1] as u8),
                number("needs", "gun").unwrap_or(ANY),
                number("needs", "push").unwrap_or(ANY),
                number("needs", "frost").unwrap_or(ANY),
            ],
            least: [
                blocked("them_blocked"),
                pair("them_step").map_or(0, |p| p[0] as u8),
                pair("them_dash").map_or(0, |p| p[0] as u8),
                number("theirs", "gun").unwrap_or(0),
                number("theirs", "push").unwrap_or(0),
                number("theirs", "frost").unwrap_or(0),
            ],
            power: if yes("needs", "power") { v.get("power_least").and_then(Value::as_i64).unwrap_or(3) as u8 } else { 0 },
            no_power: v.get("them_no_power").and_then(Value::as_bool).unwrap_or(false),
            gain,
            net: v.get("net").and_then(Value::as_f64).map_or(gain, |n| n as f32),
            ticks: v.get("ticks").and_then(Value::as_i64).unwrap_or(0) as u8,
            first: 0,
            turns: 0,
            line,
        },
    ))
}

pub(crate) fn mirrored(t: &RawTurn, m: (bool, bool), w: i32, h: i32) -> RawTurn {
    use crate::geom::DIR_VEC;
    let dir = |d: DirIn| match d {
        DirIn::Dir(d) => {
            let v = DIR_VEC[d as usize];
            let to = [if m.0 { -v[0] } else { v[0] }, if m.1 { -v[1] } else { v[1] }];
            DirIn::Dir(DIR_VEC.iter().position(|x| *x == to).unwrap() as u8)
        }
        other => other,
    };
    let attack = match t.attack {
        AttackIn::Named { attack, target: TargetIn::Tile(p) } => {
            AttackIn::Named { attack, target: TargetIn::Tile([if m.0 { w - 1 - p[0] } else { p[0] }, if m.1 { h - 1 - p[1] } else { p[1] }]) }
        }
        other => other,
    };
    RawTurn { mv: dir(t.mv), dash: dir(t.dash), attack, shout: t.shout }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::{position, Wait};

    const LINE: &str = r#"{"id":"a","me":[2,8],"them":[1,3],"me_step":[0,0],"me_dash":[0,1],"them_step":[2,9],"them_dash":[2,11],"needs":{"gun":0,"push":1,"frost":null,"power":false},"theirs":{"gun":2,"push":null,"frost":null},"them_no_power":true,"gain":20.0,"net":9.0,"ticks":3,"moves":[[1.0,{"attack":{"name":"ranged","target":[0,4]},"move":"N"}]],"them_blocked":1}"#;

    #[test]
    fn a_setup_is_found_in_its_mirror_images_with_its_turn_turned() {
        let e = Engine::shipped("columns-21");
        let (b, refused) = Book::read(&e, LINE);
        assert!(refused.is_empty() && b.lines == 1, "{refused:?}");
        let (w, h) = (e.map.w, e.map.h);
        for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
            let f = |p: P| [if x { w - 1 - p[0] } else { p[0] }, if y { h - 1 - p[1] } else { p[1] }];
            let mut s = position(&e, [f([1, 3]), f([2, 8])], [Wait { step: 2, dash: 11, held: 1 }, Wait { step: 0, dash: 0, held: 0 }]);
            // their gun is loaded: not on
            assert!(b.on(&s, 1).is_none());
            s.fighters[0].cd_attack[b.weapons[0]] = 3;
            let on = b.on(&s, 1).expect("on");
            assert_eq!((on.entry.gain, on.entry.net), (20.0, 9.0));
            // a power-up of theirs in its last tick still counts
            let mut last = s;
            last.fighters[0].power_until = last.tick;
            assert!(b.on(&last, 1).is_none());
            let t = b.turns(&on)[0].1;
            assert_eq!(t.mv, DirIn::Dir(if y { 4 } else { 0 }));
            assert_eq!(t.attack, AttackIn::Named { attack: b.weapons[0] as u8, target: TargetIn::Tile(f([0, 4])) });
            // ours may not wait longer than it says, and it is ours, not theirs
            s.fighters[1].cd_dash = 2;
            assert!(b.on(&s, 1).is_none() && b.on(&s, 0).is_none());
        }
    }
}

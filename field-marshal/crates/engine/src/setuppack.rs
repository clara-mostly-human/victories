//! The winning setups of a file (`setupbook` has its form) packed for asking often: which setup that is on
//! for a fighter wins it most.
//!
//! What a setup asks for is one number: 14 fields of 4 bits, each the most of something there may be (for
//! the other's waits, which have to be long, 15 less the least). A position is written down the same way, and a
//! setup is on where no field of the position is larger than its own, which is two subtractions. Setups that
//! another one covers, asking for no more and winning no less, are left out, and the rest lie one after
//! another by where the two fighters stand, mirror images once, the most `net` first.
//!
//! All of it is plain numbers in a row, for a file and for the graphics chip.

use crate::movemap::{Mirror, MoveMap};
use crate::setupbook::{entry, mirrored, waits, Entry, Waits};
use crate::state::State;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};
use std::collections::HashMap;

const NONE: u32 = u32::MAX;
const MAGIC: u32 = 0x5e70_0001;

/// The fields 0, 2, 4... of a position or a setup, each with room above it, and that room's lowest bit.
const HALF: u64 = 0x0f0f_0f0f_0f0f_0f0f;
const OVER: u64 = 0x1010_1010_1010_1010;

/// Is no field of `of` larger than the same one of `most`?
#[inline]
pub(crate) fn fits(of: u64, most: u64) -> bool {
    let part = |k: u32| ((most >> k & HALF) | OVER).wrapping_sub(of >> k & HALF) & OVER;
    part(0) & part(4) == OVER
}

/// The 14 fields: what we wait for (or the most we may), 15 less what the other waits for (or has to), 15 less the ticks
/// our power-up lasts (or has to), and whether the other has one (or may).
fn fields(me: &Waits, them: &Waits, power: i32, theirs: u64) -> u64 {
    let four = |x: u8| x.min(15) as u64;
    let mut out = 0;
    for k in 0..6 {
        out |= four(me[k]) << (4 * k) | (15 - four(them[k])) << (24 + 4 * k);
    }
    out | (15 - power.clamp(0, 15) as u64) << 48 | theirs << 52
}

/// The fields of what the one that has the setup waits for: a setup that asks for no less in these than another one, and wins no less, makes that one needless.
pub(crate) const OWN: u64 = 0xff_ffff | 15 << 48;

/// What a position asks with: fighter 0's or 1's side of `setupbook::waits` first.
#[inline]
pub fn query(me: &(Waits, i32), them: &(Waits, i32)) -> u64 {
    fields(&me.0, &them.0, me.1, (them.1 > 0) as u64)
}

/// From which tick to which a setup that asks for this is hot, `ticks` the last one looked at (from after to: never).
#[inline]
pub fn times(ask: u64, me: &(Waits, i32), them: &(Waits, i32), ticks: i32) -> (i32, i32) {
    let field = |k: u32| (ask >> (4 * k) & 15) as i32;
    let (mut from, mut to) = (0, ticks);
    for k in 3..6u32 {
        let (most, least) = (field(k), 15 - field(6 + k));
        if most < 15 {
            from = from.max(me.0[k as usize] as i32 - most);
        }
        if least > 0 {
            to = to.min(them.0[k as usize] as i32 - least);
        }
    }
    let power = 15 - field(12);
    if power > 0 {
        to = to.min(me.1 - power);
    }
    if field(13) == 0 {
        from = from.max(them.1);
    }
    (from, to)
}

/// What a setup wins and how it is played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Win {
    /// hp, less what the abilities spent for it cost in the ticks after
    pub net: f32,
    /// hp it makes sure of
    pub gain: f32,
    /// within so many ticks
    pub ticks: u32,
    /// its line in the file
    pub line: u32,
    /// its turns in `Pack::turns`, and by how the map was turned to keep it (1 left to right, 2 top to bottom)
    first: u32,
    turns: u32,
    turned: u32,
}

/// A setup that is on in a position: its place in the pack, and how the map is turned from there to here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct On {
    pub place: usize,
    turned: u32,
}

/// A setup that will be hot from one tick on to another.
#[derive(Clone, Copy, Debug)]
pub struct Hot {
    /// which pair of tiles, mirror images once, and which place in the pack
    pub pair: u32,
    pub place: u32,
    pub from: u8,
    pub to: u8,
}

pub struct Pack {
    w: i32,
    h: i32,
    /// which attacks are the gun, the push and the frost burst
    weapons: [usize; 3],
    /// by our tile and theirs, both as the map counts them: which pair of tiles, and in bits 30 and 31 how the map is
    /// turned to get there; `NONE` where no setup starts
    pairs: Vec<u32>,
    /// by pair, where its setups start; one more for the end
    starts: Vec<u32>,
    /// what each asks for
    asks: Vec<u64>,
    wins: Vec<Win>,
    turns: Vec<(f32, Code)>,
}

/// A turn as two numbers: `RawTurn::pack` without the tile it aims at, and that, which may be far off the map.
type Code = [u32; 2];

fn code(t: &RawTurn) -> Option<Code> {
    let AttackIn::Named { attack, target: TargetIn::Tile(p) } = t.attack else { return Some([t.pack()?, 0]) };
    let far = |v: i32| (0..0xffff).contains(&(v + 0x8000)).then_some((v + 0x8000) as u32);
    let bare = RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile([0, 0]) }, ..*t };
    Some([bare.pack()?, far(p[0])? | far(p[1])? << 16])
}

fn turn(c: Code) -> RawTurn {
    let mut t = RawTurn::unpack(c[0]);
    if let AttackIn::Named { target: TargetIn::Tile(p), .. } = &mut t.attack {
        *p = [(c[1] & 0xffff) as i32 - 0x8000, (c[1] >> 16) as i32 - 0x8000];
    }
    t
}

fn bits(m: Mirror) -> u32 {
    m.x as u32 | (m.y as u32) << 1
}

impl Pack {
    /// Packs the file's text for the map and rules of `e`. Lines that cannot be used come back with the reason.
    pub fn new(e: &Engine, text: &str) -> (Pack, Vec<String>) {
        let m = MoveMap::new(e, |_| true);
        let mut lists: HashMap<(u16, u16), Vec<(u64, Win)>> = HashMap::new();
        let (mut turns, mut refused) = (Vec::new(), Vec::new());
        for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let read = serde_json::from_str(l).map_err(|e| e.to_string()).and_then(|v| entry(e, &v, i as u32));
            match read {
                Ok((.., x)) if x.power > 15 => refused.push(format!("line {}: a power-up for {} ticks", i + 1, x.power)),
                Ok((me, them, t, x)) if me != them && m.is_floor(me) && m.is_floor(them) => {
                    let (a, b, mirror) = m.home(m.tile_at(me), m.tile_at(them));
                    let Some(codes) = t.iter().map(|(odds, t)| Some((*odds, code(t)?))).collect::<Option<Vec<_>>>() else {
                        refused.push(format!("line {}: a turn that cannot be played", i + 1));
                        continue;
                    };
                    let win = Win { net: x.net, gain: x.gain, ticks: x.ticks as u32, line: i as u32, first: turns.len() as u32, turns: codes.len() as u32, turned: bits(mirror) };
                    turns.extend(codes);
                    lists.entry((a, b)).or_default().push((asks(&x), win));
                }
                Ok(_) => refused.push(format!("line {}: not two floor tiles", i + 1)),
                Err(why) => refused.push(format!("line {}: {why}", i + 1)),
            }
        }
        let mut p = Pack { w: e.map.w, h: e.map.h, weapons: crate::setupbook::weapons(e), pairs: Vec::new(), starts: vec![0], asks: Vec::new(), wins: Vec::new(), turns: Vec::new() };
        let mut order: Vec<_> = lists.into_iter().collect();
        order.sort_unstable_by_key(|(at, _)| *at);
        let mut nr = HashMap::new();
        for (at, mut list) in order {
            nr.insert(at, p.starts.len() as u32 - 1);
            list.sort_by(|x, y| y.1.net.total_cmp(&x.1.net).then(y.1.gain.total_cmp(&x.1.gain)).then(x.1.line.cmp(&y.1.line)));
            let from = p.asks.len();
            for (ask, win) in list {
                // (all before it win no less)
                if p.asks[from..].iter().any(|k| fits(ask, *k)) {
                    continue;
                }
                let first = p.turns.len() as u32;
                p.turns.extend_from_slice(&turns[win.first as usize..][..win.turns as usize]);
                p.asks.push(ask);
                p.wins.push(Win { first, ..win });
            }
            p.starts.push(p.asks.len() as u32);
        }
        let n = (e.map.w * e.map.h) as usize;
        p.pairs = vec![NONE; n * n];
        for a in &m.tiles {
            for b in m.tiles.iter().filter(|b| *b != a) {
                let (x, y, mirror) = m.home(*a, *b);
                if let Some(k) = nr.get(&(x, y)) {
                    p.pairs[*a as usize * n + *b as usize] = k | bits(mirror) << 30;
                }
            }
        }
        (p, refused)
    }

    /// The setup with the most `net` of those that are on for a fighter on tile `a` (counted row by row) against one on
    /// `b`, `query` being what `query` gives for the two.
    #[inline]
    pub fn best(&self, a: usize, b: usize, query: u64) -> Option<On> {
        let k = self.pairs[a * (self.w * self.h) as usize + b];
        if k == NONE {
            return None;
        }
        let pair = (k & 0x3fff_ffff) as usize;
        let (from, to) = (self.starts[pair] as usize, self.starts[pair + 1] as usize);
        let place = from + self.asks[from..to].iter().position(|ask| fits(query, *ask))?;
        Some(On { place, turned: k >> 30 ^ self.wins[place].turned })
    }

    /// The setups for a fighter on tile `a` against one on `b` that can be on where neither side stands with less against it than in `query`: what each asks for,
    /// its `net` and its `gain`, the most `net` first.
    pub fn may_be(&self, a: usize, b: usize, query: u64) -> impl Iterator<Item = (u64, f32, f32)> + '_ {
        let k = self.pairs[a * (self.w * self.h) as usize + b];
        let (from, to) = if k == NONE { (0, 0) } else { let pair = (k & 0x3fff_ffff) as usize; (self.starts[pair] as usize, self.starts[pair + 1] as usize) };
        (from..to).filter(move |x| fits(query, self.asks[*x])).map(|x| (self.asks[x], self.wins[x].net, self.wins[x].gain))
    }

    /// Is there any setup for a fighter on tile `a` (counted row by row) against one on `b`?
    #[inline]
    pub fn any(&self, a: usize, b: usize) -> bool {
        self.pairs[a * (self.w * self.h) as usize + b] != NONE
    }

    /// The setup that wins fighter `x` most in `s`, if one is on. (Whether the two see each other is not looked at.)
    pub fn on(&self, s: &State, x: usize) -> Option<On> {
        let at = |i: usize| (s.fighters[i].pos[1] * self.w + s.fighters[i].pos[0]) as usize;
        if self.pairs[at(x) * (self.w * self.h) as usize + at(1 - x)] == NONE {
            return None;
        }
        self.best(at(x), at(1 - x), query(&waits(s, x, &self.weapons), &waits(s, 1 - x, &self.weapons)))
    }

    /// Which setups are hot at which of the ticks to come, for a fighter that waits for `me` now against one that waits for
    /// `them`: each that is within `ticks` with the first and the last tick. Only gun, push, frost and the power-up are
    /// looked at, as they run down when nobody uses them; where the two stand and what their feet wait for is `feet`'s.
    pub fn hot(&self, me: &(Waits, i32), them: &(Waits, i32), ticks: usize) -> Vec<Hot> {
        let mut out = Vec::new();
        for pair in 0..self.starts.len() - 1 {
            for place in self.starts[pair] as usize..self.starts[pair + 1] as usize {
                let ask = self.asks[place];
                let (from, to) = times(ask, me, them, ticks as i32);
                if from <= to {
                    out.push(Hot { pair: pair as u32, place: place as u32, from: from as u8, to: to as u8 });
                }
            }
        }
        out
    }

    /// What the setups of a pair of tiles ask for, and their places in the pack.
    #[inline]
    pub fn asks(&self, pair: usize) -> (std::ops::Range<usize>, &[u64]) {
        let places = self.starts[pair] as usize..self.starts[pair + 1] as usize;
        (places.clone(), &self.asks[places])
    }

    /// May a setup start with our feet waiting for `me` and theirs for `them` (blocked, step, dash)?
    pub fn feet(&self, place: usize, me: [u8; 3], them: [u8; 3]) -> bool {
        (0..3).all(|k| {
            let (most, least) = ((self.asks[place] >> (4 * k) & 15) as u8, 15 - (self.asks[place] >> (24 + 4 * k) & 15) as u8);
            (most == 15 || me[k] <= most) && them[k] >= least
        })
    }

    /// The setups of a pair of tiles, their places in the pack, the one that wins most first.
    pub fn of_pair(&self, pair: usize) -> std::ops::Range<usize> {
        self.starts[pair] as usize..self.starts[pair + 1] as usize
    }

    /// Is a setup on as far as `query` goes?
    #[inline]
    pub fn fits(&self, place: usize, query: u64) -> bool {
        fits(query, self.asks[place])
    }

    /// The most our feet may wait for it (blocked, step, dash; 15: any) and the least theirs have to.
    #[inline]
    pub fn asks_of_feet(&self, place: usize) -> [[u8; 3]; 2] {
        let field = |k: u32| (self.asks[place] >> (4 * k) & 15) as u8;
        [[field(0), field(1), field(2)], [15 - field(6), 15 - field(7), 15 - field(8)]]
    }

    /// Every pair of tiles there are setups for (counted row by row), and which list each has.
    pub fn places(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        let n = (self.w * self.h) as usize;
        self.pairs.iter().enumerate().filter(|p| *p.1 != NONE).map(move |(k, p)| (k / n, k % n, (p & 0x3fff_ffff) as usize))
    }

    /// The setup at a place in the pack.
    pub fn at(&self, place: usize) -> &Win {
        &self.wins[place]
    }

    pub fn win(&self, on: On) -> &Win {
        &self.wins[on.place]
    }

    /// The turns to play for a setup that is on, each with its share.
    pub fn turns(&self, on: On) -> Vec<(f32, RawTurn)> {
        let w = &self.wins[on.place];
        let mirror = (on.turned & 1 != 0, on.turned & 2 != 0);
        self.turns[w.first as usize..][..w.turns as usize].iter().map(|(p, t)| (*p, mirrored(&turn(*t), mirror, self.w, self.h))).collect()
    }

    /// How many setups there are.
    pub fn len(&self) -> usize {
        self.asks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.asks.is_empty()
    }

    // ---------------------------------------------------------------- as a file

    fn head(&self, e: &Engine) -> [u32; 11] {
        let rules = u64::from_str_radix(&crate::hash::hash_string(&format!("{} {}", e.map.name, e.rules.hash)), 16).unwrap() as u32;
        let n = [self.pairs.len(), self.starts.len(), self.asks.len(), self.turns.len()].map(|n| n as u32);
        let w = self.weapons.map(|w| w as u32);
        [MAGIC, rules, self.w as u32, self.h as u32, w[0], w[1], w[2], n[0], n[1], n[2], n[3]]
    }

    pub fn to_bytes(&self, e: &Engine) -> Vec<u8> {
        let mut out: Vec<u32> = self.head(e).to_vec();
        out.extend(&self.pairs);
        out.extend(&self.starts);
        out.extend(self.asks.iter().flat_map(|a| [*a as u32, (*a >> 32) as u32]));
        out.extend(self.wins.iter().flat_map(|w| [w.net.to_bits(), w.gain.to_bits(), w.ticks, w.line, w.first, w.turns, w.turned]));
        out.extend(self.turns.iter().flat_map(|(p, t)| [p.to_bits(), t[0], t[1]]));
        out.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    /// Reads what `to_bytes` wrote, for the same map and rules.
    pub fn from_bytes(e: &Engine, bytes: &[u8]) -> Result<Pack, String> {
        let all: Vec<u32> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        let head = all.get(..11).ok_or("too short for packed setups")?;
        let n: Vec<usize> = head[7..].iter().map(|n| *n as usize).collect();
        let mut p = Pack { w: head[2] as i32, h: head[3] as i32, weapons: [head[4], head[5], head[6]].map(|w| w as usize), pairs: Vec::new(), starts: Vec::new(), asks: Vec::new(), wins: Vec::new(), turns: Vec::new() };
        if head[0] != MAGIC || all.len() != 11 + n[0] + n[1] + 9 * n[2] + 3 * n[3] {
            return Err("not packed setups, or not all of them".into());
        }
        let mut rest = &all[11..];
        let mut take = |n: usize| {
            let (a, b) = rest.split_at(n);
            rest = b;
            a
        };
        p.pairs = take(n[0]).to_vec();
        p.starts = take(n[1]).to_vec();
        p.asks = take(2 * n[2]).chunks(2).map(|a| a[0] as u64 | (a[1] as u64) << 32).collect();
        p.wins = take(7 * n[2]).chunks(7).map(|w| Win { net: f32::from_bits(w[0]), gain: f32::from_bits(w[1]), ticks: w[2], line: w[3], first: w[4], turns: w[5], turned: w[6] }).collect();
        p.turns = take(3 * n[3]).chunks(3).map(|t| (f32::from_bits(t[0]), [t[1], t[2]])).collect();
        if p.head(e)[..] != *head {
            return Err("setups for another map or other rules".into());
        }
        Ok(p)
    }
}

/// What a setup asks for.
fn asks(x: &Entry) -> u64 {
    // (any wait of ours: `u8::MAX`, which is 15 here and more than there is)
    fields(&x.most, &x.least, x.power as i32, if x.no_power { 0 } else { 15 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setupbook::Book;
    use crate::state::{FState, NO_BUFF};
    use std::fmt::Write;

    /// For setups and positions drawn at random, the pack finds what the book finds: the same hp, and turns the book has
    /// for that line in some mirror image of the position.
    #[test]
    fn a_pack_says_what_the_book_says() {
        let e = Engine::shipped("columns-21");
        let mut dice = 11u64;
        let mut below = |n: i64| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((dice >> 33) % n as u64) as i64
        };
        // few tiles, so that many setups start from the same two
        let floor: Vec<_> = e.map.floor_tiles().collect();
        let mid = e.map.center;
        let some: Vec<_> = floor.iter().filter(|p| crate::geom::chebyshev(**p, mid) == 3 || p[0] == mid[0] && (p[1] - mid[1]).abs() < 5).collect();
        let mut text = String::new();
        for i in 0..4000 {
            let (me, them) = (some[below(some.len() as i64) as usize], some[below(some.len() as i64) as usize]);
            let mut w = |n: i64| if below(3) == 0 { "null".into() } else { below(n).to_string() };
            let (needs, theirs) = ([w(7), w(13), w(15)], [w(7), w(13), w(15)]);
            let flag = |b: bool| if b { "true" } else { "false" };
            let (net, power) = (1 + below(60), below(3) == 0);
            writeln!(text, r#"{{"me":{me:?},"them":{them:?},"me_step":[0,{}],"me_dash":[0,{}],"them_step":[{},9],"them_dash":[{},11],"needs":{{"gun":{},"push":{},"frost":{},"power":{}}},"theirs":{{"gun":{},"push":{},"frost":{}}},"power_least":{},"them_no_power":{},"me_blocked":{},"them_blocked":{},"gain":{}.5,"net":{}.5,"ticks":3,"moves":[[0.75,{{"dash":"NE","attack":{{"name":"ranged","target":[{},-66]}}}}],[0.25,{{"move":"W"}}]]}}"#,
                below(4), below(12), below(3), below(12), needs[0], needs[1], needs[2], flag(power), theirs[0], theirs[1], theirs[2], 1 + below(5), flag(below(2) == 0), below(2), below(3), net + 5, net, i % 90 - 40).unwrap();
        }
        let (book, bad) = Book::read(&e, &text);
        let (pack, refused) = Pack::new(&e, &text);
        assert!(bad == refused && pack.len() < book.lines, "{} of {}", pack.len(), book.lines);
        let pack = Pack::from_bytes(&e, &pack.to_bytes(&e)).unwrap();
        assert!(Pack::from_bytes(&Engine::shipped("arena-21"), &pack.to_bytes(&e)).is_err());
        let (mut on, mut off) = (0, 0);
        for _ in 0..40_000 {
            let mut s = e.new_match(0);
            s.tick = 50;
            let (a, b) = (some[below(some.len() as i64) as usize], some[below(some.len() as i64) as usize]);
            if a == b {
                continue;
            }
            for (i, p) in [a, b].into_iter().enumerate() {
                let f = &mut s.fighters[i];
                (f.pos, f.cd_move, f.cd_dash) = (*p, below(4) as i32, below(12) as i32);
                for (k, most) in pack.weapons.iter().zip([7, 13, 15]) {
                    f.cd_attack[*k] = below(most) as i32;
                }
                if below(4) == 0 {
                    (f.state, f.state_end) = (FState::Stunned, 50 + below(4) as i32);
                }
                f.power_until = if below(2) == 0 { 50 + below(12) as i32 - 2 } else { NO_BUFF };
            }
            for x in 0..2 {
                let (old, new) = (book.on(&s, x), pack.on(&s, x));
                assert_eq!(old.map(|o| o.entry.net), new.map(|o| pack.win(o).net));
                // the same among those that can be on whatever its feet and gun wait for
                let (me, them) = (waits(&s, x, &pack.weapons), waits(&s, 1 - x, &pack.weapons));
                let at = |i: usize| (s.fighters[i].pos[1] * e.map.w + s.fighters[i].pos[0]) as usize;
                let among = pack.may_be(at(x), at(1 - x), query(&([0, 0, 0, 0, me.0[4], me.0[5]], me.1), &them)).find(|y| fits(query(&me, &them), y.0));
                assert_eq!(among.map(|y| y.1), new.map(|o| pack.win(o).net));
                *if new.is_some() { &mut on } else { &mut off } += 1;
                // the same line: the turns are the book's too (on a mirror line it may have them the other way round)
                let (Some(o), Some(n)) = (old, new) else { continue };
                if o.entry.line == pack.win(n).line {
                    let (t, u) = (book.turns(&o), pack.turns(n));
                    assert_eq!(t.len(), u.len());
                    let axis = |v: i32| v * 2 == e.map.w - 1;
                    if (0..2).all(|k| !(axis(a[k]) && axis(b[k]))) {
                        assert_eq!(t, u);
                    }
                }
            }
        }
        assert!(on > 5000 && off > 5000, "{on} {off}");
    }
}

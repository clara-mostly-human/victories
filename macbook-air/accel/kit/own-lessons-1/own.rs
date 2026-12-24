//! Lessons from self-play in which each bot sees only its own view (`AZG3`), and the network's inputs built from what each
//! side believed, never from the true position: the opponent as the side's tracker had it, standing on the tile its search
//! guessed; the pads as it last saw them; only the shots and blasts it knew of; only the kinds of turn its search had on offer.
//!
//! A game: "AZG3", seed i64, z i8 (1 fighter 0 won, -1 fighter 1, 0 a draw), ticks u32. A tick: both turns (6 bytes each, as
//! in AZG2), flags u8 (bit x: side x has shares; bit 2+x: side x has a search value; bit 4+x: side x has a belief), the two
//! search values i8 (each from its own side's point of view, x 127), then for each side with shares a count and pairs
//! (kind, share of 255), then for each side with a belief `BLOCK` bytes (`Side`). A tick teaches the score when both sides
//! have a belief, and side x's turn shares when it has shares as well.
use victris_engine::observe::can_see;
use victris_engine::pvnet::*;
use victris_engine::pvsearch::Rng;
use victris_engine::state::*;
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
use victris_engine::{Engine, RawTurn};

pub const BLOCK: usize = 31;
const NP: usize = 4;

/// What one side believed when it decided a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// the opponent as this side's tracker has it (out of sight: as last seen, its cooldowns run down)
    pub pos: [i32; 2],
    pub hp: i32,
    pub state: u8,
    pub state_left: i32,
    pub slow: i32,
    pub power: i32,
    pub cd_move: i32,
    pub cd_dash: i32,
    pub cd_attack: [i32; 3],
    /// ticks since it was last seen (0: in sight)
    pub age: i32,
    /// per pad 0 = out now, else ticks until it appears
    pub pads: [i32; NP],
    /// the opponent's shots and blasts it knows of, by their place in the true position's lists
    pub shots: u16,
    pub areas: u8,
    /// the kinds of turn its search had on offer, over all its guesses
    pub offer: [u8; 9],
    /// its search's likeliest guess at the opponent's tile
    pub guess: Option<[i32; 2]>,
}

impl Side {
    pub fn offers(&self, c: usize) -> bool { self.offer[c >> 3] >> (c & 7) & 1 == 1 }
    pub fn put(&self, o: &mut Vec<u8>) {
        let u = |v: i32| v.clamp(0, 255) as u8;
        o.extend_from_slice(&[self.pos[0] as i8 as u8, self.pos[1] as i8 as u8, u(self.hp), self.state, u(self.state_left), u(self.slow), u(self.power), u(self.cd_move), u(self.cd_dash)]);
        for c in self.cd_attack { o.push(u(c)); }
        o.push(u(self.age));
        for p in self.pads { o.push(u(p)); }
        o.extend_from_slice(&self.shots.to_le_bytes());
        o.push(self.areas);
        o.extend_from_slice(&self.offer);
        match self.guess { Some(p) => o.extend_from_slice(&[p[0] as i8 as u8, p[1] as i8 as u8]), None => o.extend_from_slice(&[128, 128]) }
    }
    pub fn get(b: &[u8]) -> Side {
        let (u, s) = (|i: usize| b[i] as i32, |i: usize| b[i] as i8 as i32);
        Side {
            pos: [s(0), s(1)], hp: u(2), state: b[3], state_left: u(4), slow: u(5), power: u(6), cd_move: u(7), cd_dash: u(8), cd_attack: [u(9), u(10), u(11)], age: u(12),
            pads: [u(13), u(14), u(15), u(16)], shots: u16::from_le_bytes([b[17], b[18]]), areas: b[19], offer: b[20..29].try_into().unwrap(),
            guess: if b[29] == 128 { None } else { Some([s(29), s(30)]) },
        }
    }
}

#[derive(Clone)]
pub struct Tick { pub turns: [RawTurn; 2], pub q: [Option<f32>; 2], pub pol: [Option<[u8; CLASSES]>; 2], pub side: [Option<Side>; 2] }
#[derive(Clone)]
pub struct Game { pub seed: i64, pub z: i8, pub ticks: Vec<Tick> }

fn put_turn(t: &RawTurn, o: &mut Vec<u8>) {
    let dir = |d: DirIn| match d { DirIn::Dir(d) => d, _ => 255 };
    o.push(dir(t.mv));
    o.push(dir(t.dash));
    match t.attack {
        AttackIn::Named { attack, target: TargetIn::Tile(p) } => o.extend_from_slice(&[attack, 1, p[0] as i8 as u8, p[1] as i8 as u8]),
        AttackIn::Named { attack, .. } => o.extend_from_slice(&[attack, 0, 0, 0]),
        _ => o.extend_from_slice(&[255, 0, 0, 0]),
    }
}
fn get_turn(b: &[u8]) -> RawTurn {
    let dir = |d: u8| if d < 8 { DirIn::Dir(d) } else { DirIn::None };
    let attack = match (b[2], b[3]) {
        (255, _) => AttackIn::None,
        (a, 1) => AttackIn::Named { attack: a, target: TargetIn::Tile([b[4] as i8 as i32, b[5] as i8 as i32]) },
        (a, _) => AttackIn::Named { attack: a, target: TargetIn::Missing },
    };
    RawTurn { mv: dir(b[0]), dash: dir(b[1]), attack, ..RawTurn::IDLE }
}

impl Game {
    pub fn write(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(b"AZG3");
        o.extend_from_slice(&self.seed.to_le_bytes());
        o.push(self.z as u8);
        o.extend_from_slice(&(self.ticks.len() as u32).to_le_bytes());
        for t in &self.ticks {
            for x in 0..2 { put_turn(&t.turns[x], o); }
            o.push((0..2).map(|x| (t.pol[x].is_some() as u8) << x | (t.q[x].is_some() as u8) << (2 + x) | (t.side[x].is_some() as u8) << (4 + x)).sum());
            for x in 0..2 { o.push((t.q[x].unwrap_or(0.0).clamp(-1.0, 1.0) * 127.0).round() as i8 as u8); }
            for p in t.pol.iter().flatten() {
                o.push(p.iter().filter(|v| **v > 0).count() as u8);
                for c in 0..CLASSES { if p[c] > 0 { o.extend_from_slice(&[c as u8, p[c]]); } }
            }
            for s in t.side.iter().flatten() { s.put(o); }
        }
    }
    /// Every game in a file's bytes; stops quietly at a cut-off game.
    pub fn read_all(b: &[u8]) -> Vec<Game> {
        let (mut games, mut at) = (Vec::new(), 0usize);
        'games: while at + 17 <= b.len() && &b[at..at + 4] == b"AZG3" {
            let (seed, z, n) = (i64::from_le_bytes(b[at + 4..at + 12].try_into().unwrap()), b[at + 12] as i8, u32::from_le_bytes(b[at + 13..at + 17].try_into().unwrap()) as usize);
            at += 17;
            let mut ticks = Vec::with_capacity(n.min(4000));
            for _ in 0..n {
                if at + 15 > b.len() { break 'games }
                let (turns, fl) = ([get_turn(&b[at..at + 6]), get_turn(&b[at + 6..at + 12])], b[at + 12]);
                let q = [0, 1].map(|x| (fl >> (2 + x) & 1 == 1).then(|| b[at + 13 + x] as i8 as f32 / 127.0));
                at += 15;
                let mut pol = [None; 2];
                for x in 0..2 {
                    if fl >> x & 1 == 0 { continue }
                    if at >= b.len() { break 'games }
                    let k = b[at] as usize;
                    at += 1;
                    if at + 2 * k > b.len() { break 'games }
                    let mut p = [0u8; CLASSES];
                    for i in 0..k { p[b[at + 2 * i] as usize] = b[at + 2 * i + 1]; }
                    at += 2 * k;
                    pol[x] = Some(p);
                }
                let mut side = [None; 2];
                for x in 0..2 {
                    if fl >> (4 + x) & 1 == 0 { continue }
                    if at + BLOCK > b.len() { break 'games }
                    side[x] = Some(Side::get(&b[at..at + BLOCK]));
                    at += BLOCK;
                }
                ticks.push(Tick { turns, q, pol, side });
            }
            games.push(Game { seed, z, ticks });
        }
        games
    }
}

/// The position fighter `x` believed it was in. From the true one it takes only what the live game tells `x`: the tick, the
/// zone, its own fighter, its own shots and blasts, and those of the opponent's it knew of.
pub fn believed(s: &State, x: usize, b: &Side) -> State {
    let mut v = *s;
    let o = &mut v.fighters[1 - x];
    *o = Fighter {
        pos: match (b.age, b.guess) { (0, _) | (_, None) => b.pos, (_, Some(p)) => p },
        hp: b.hp,
        state: [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead][b.state as usize],
        state_end: s.tick + b.state_left - 1,
        cd_move: b.cd_move, cd_dash: b.cd_dash, cd_shout: 0,
        cd_attack: { let mut c = [0; victris_engine::rules::MAX_ATTACKS]; for i in 0..3.min(c.len()) { c[i] = b.cd_attack[i]; } c },
        ticks_outside: 0, invulnerable: false, alive: true, damage_dealt: 0,
        power_until: if b.power == 0 { NO_BUFF } else { s.tick + b.power - 1 },
    };
    // (LEAK=1, to see that `check` finds a leak: the true pads)
    static LEAK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*LEAK.get_or_init(|| std::env::var("LEAK").is_ok()) { for i in 0..NP { v.pads[i] = Pad { available: b.pads[i] == 0, respawn_tick: s.tick + b.pads[i] }; } }
    let mut n = 0;
    v.projectiles = [EMPTY_PROJECTILE; MAX_PROJECTILES];
    for i in 0..s.n_projectiles as usize { if s.projectiles[i].owner as usize == x || b.shots >> i & 1 == 1 { v.projectiles[n] = s.projectiles[i]; n += 1; } }
    v.n_projectiles = n as u8;
    n = 0;
    v.areas = [EMPTY_AREA; MAX_AREAS];
    for i in 0..s.n_areas as usize { if s.areas[i].owner as usize == x || b.areas >> i & 1 == 1 { v.areas[n] = s.areas[i]; n += 1; } }
    v.n_areas = n as u8;
    v
}

/// One lesson: each side's believed position, its shares and what was on offer (as 0/1 a kind), and the score's target.
#[derive(Clone)]
pub struct Lesson { pub v: [State; 2], pub legal: [[u8; CLASSES]; 2], pub pol: [[u8; CLASSES]; 2], pub t: f32 }

impl Lesson {
    pub fn of(s: &State, t: &Tick, z: i8, mix: f32) -> Option<Lesson> {
        let (a, b) = (t.side[0]?, t.side[1]?);
        let mut l = Lesson { v: [believed(s, 0, &a), believed(s, 1, &b)], legal: [[0; CLASSES]; 2], pol: [t.pol[0].unwrap_or([0; CLASSES]), t.pol[1].unwrap_or([0; CLASSES])], t: 0.0 };
        for (x, d) in [a, b].iter().enumerate() { for c in 0..CLASSES { l.legal[x][c] = (d.offers(c) || l.pol[x][c] > 0) as u8; } }
        // each side's search value is its own; fighter 0's chance is the middle of what the two believe
        let q = match t.q { [Some(p), Some(r)] => Some((p - r) / 2.0), [Some(p), None] => Some(p), [None, Some(r)] => Some(-r), _ => None };
        l.t = 0.5 * (1.0 + q.map_or(z as f32, |q| (1.0 - mix) * z as f32 + mix * q));
        Some(l)
    }
    pub fn image(&self, sym: &Sym, k: usize) -> Lesson {
        let mut l = Lesson { v: [sym.state(k, &self.v[0]), sym.state(k, &self.v[1])], legal: [[0; CLASSES]; 2], pol: [[0; CLASSES]; 2], t: self.t };
        for x in 0..2 { for c in 0..CLASSES { let d = sym.class(k, c); l.legal[x][d] = self.legal[x][c]; l.pol[x][d] = self.pol[x][c]; } }
        l
    }
    /// The trainer's record (see `spread`): 2 x (pad u16 idx, pad f16 val), 2 x 68 on offer, 2 x 68 shares, target f32.
    pub fn lay(&self, e: &Engine, pad: usize, x: &mut Inputs, o: &mut Vec<u8>) {
        for f in 0..2 {
            encode(e, &self.v[f], f, x);
            assert!(x.n <= pad, "{} inputs", x.n);
            for k in 0..pad { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
            for k in 0..pad { o.extend_from_slice(&crate::half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
        }
        for f in 0..2 { o.extend_from_slice(&self.legal[f]); }
        for f in 0..2 { o.extend_from_slice(&self.pol[f]); }
        o.extend_from_slice(&self.t.to_le_bytes());
    }
}

/// Every lesson of a game with the true position it was played in; None when it does not replay to its own end.
pub fn lessons(e: &Engine, g: &Game, mix: f32) -> Option<Vec<(State, usize, Lesson)>> {
    let (mut s, mut v) = (e.new_match(g.seed), Vec::new());
    for (i, t) in g.ticks.iter().enumerate() {
        if s.result.is_some() { break }
        if let Some(l) = Lesson::of(&s, t, g.z, mix) { v.push((s, i, l)); }
        e.step(&mut s, &t.turns);
    }
    (victris_engine::pvsearch::outcome(&s).map(|r| r as i8) == Some(g.z)).then_some(v)
}

/// For tests, until the lesson maker's own files are here: an AZG2 game with each side's belief worked out from its replay by what
/// that side saw. The guess is the tile the opponent was last seen on.
pub fn from_old(e: &Engine, g: &victris_engine::azdata::GameLog, ts: &mut Vec<RawTurn>) -> Game {
    let mut s = e.new_match(g.seed);
    let mut ticks = Vec::new();
    // both start knowing the map, the seed and so the start
    let mut last = [s.fighters[1], s.fighters[0]];
    let (mut age, mut pads) = ([1i32; 2], [[(true, 0); NP]; 2]);
    for x in 0..2 { for i in 0..NP { pads[x][i] = (s.pads[i].available, s.pads[i].respawn_tick); } }
    for t in &g.ticks {
        if s.result.is_some() { break }
        let mut side = [None; 2];
        for x in 0..2 {
            let from = s.fighters[x].pos;
            if can_see(&e.rules, &e.map, from, s.fighters[1 - x].pos) { last[x] = s.fighters[1 - x]; age[x] = 0; } else { age[x] += 1; }
            for (i, d) in e.map.pads.iter().enumerate().take(NP) { if can_see(&e.rules, &e.map, from, d.pos) { pads[x][i] = (s.pads[i].available, s.pads[i].respawn_tick); } }
            let (o, a) = (last[x], age[x]);
            let mut b = Side {
                pos: o.pos, hp: o.hp, state: if a > 0 { 0 } else { o.state as u8 }, state_left: if a > 0 || o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(0) }, slow: 0,
                power: if o.power_until == NO_BUFF { 0 } else { (o.power_until - s.tick + 1).max(0) },
                cd_move: (o.cd_move - a).max(0), cd_dash: (o.cd_dash - a).max(0), cd_attack: [0, 1, 2].map(|i| (o.cd_attack[i] - a).max(0)), age: a,
                pads: [0, 1, 2, 3].map(|i| if pads[x][i].0 { 0 } else { (pads[x][i].1 - s.tick).max(0) }), shots: 0, areas: 0, offer: [0; 9], guess: (a > 0).then_some(o.pos),
            };
            for (i, p) in s.projectiles().iter().enumerate() { if p.owner as usize != x && can_see(&e.rules, &e.map, from, p.pos) { b.shots |= 1 << i; } }
            for (i, p) in s.areas().iter().enumerate() { if p.owner as usize != x && can_see(&e.rules, &e.map, from, p.pos) { b.areas |= 1 << i; } }
            turns_full(e, &believed(&s, x, &b), x, &[b.guess, None, None], 2, ts);
            for t in ts.iter() { let c = class_of(t); b.offer[c >> 3] |= 1 << (c & 7); }
            side[x] = Some(b);
        }
        ticks.push(Tick { turns: t.turns, q: t.q.map_or([None; 2], |q| [Some(q), Some(-q)]), pol: t.pol.map_or([None; 2], |p| [Some(p[0]), Some(p[1])]), side });
        e.step(&mut s, &t.turns);
    }
    Game { seed: g.seed, z: g.z, ticks }
}

/// Looks for hidden facts in lessons, in two ways. First: everything a side was not told is changed at random in the true
/// position, and its inputs must stay the same to the last bit. Second: how often what a side believed of hidden things is
/// right; a belief that is always right about what it cannot see was copied from the truth.
pub fn check(e: &Engine, games: &[Game]) {
    let mut rng = Rng::new(7);
    let (mut a, mut b) = (Inputs::default(), Inputs::default());
    let open: Vec<[i32; 2]> = (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).filter(|p| !e.map.is_wall(*p)).collect();
    let (mut n, mut bad, mut unsure) = (0usize, 0usize, 0usize);
    let (mut seen_wrong, mut seen_n, mut hid_shares, mut shot_n, mut shot_known) = (0usize, 0usize, 0usize, 0usize, 0usize);
    // hidden things: [right, of] by ticks hidden (1 to 5, 6 to 15, 16 and more): last-seen tile, guessed tile, hp
    let mut hid = [[[0usize; 2]; 3]; 3];
    let (mut pad, mut cd) = ([0usize; 2], [0usize; 2]);
    for (gi, g) in games.iter().enumerate() {
        let Some(ls) = lessons(e, g, 0.0) else { println!("game {gi} (seed {}) does not replay to its end", g.seed); bad += 1; continue };
        for (s, i, _) in &ls {
            for x in 0..2 {
                let d = g.ticks[*i].side[x].unwrap();
                n += 1;
                let (me, o) = (&s.fighters[x], &s.fighters[1 - x]);
                let sees = can_see(&e.rules, &e.map, me.pos, o.pos);
                if sees != (d.age == 0) { unsure += 1; }
                if sees {
                    seen_n += 1;
                    seen_wrong += (d.pos != o.pos || d.hp != o.hp || d.cd_dash != o.cd_dash || d.state != o.state as u8) as usize;
                    for k in 0..3 { cd[1] += 1; cd[0] += (d.cd_attack[k] == o.cd_attack[k]) as usize; }
                } else {
                    let w = if d.age <= 5 { 0 } else if d.age <= 15 { 1 } else { 2 };
                    hid[0][w][1] += 1; hid[0][w][0] += (d.pos == o.pos) as usize;
                    if let Some(p) = d.guess { hid[1][w][1] += 1; hid[1][w][0] += (p == o.pos) as usize; }
                    hid[2][w][1] += 1; hid[2][w][0] += (d.hp == o.hp) as usize;
                    hid_shares += g.ticks[*i].pol[x].is_some() as usize;
                }
                for (k, q) in e.map.pads.iter().enumerate().take(NP) {
                    let left = if s.pads[k].available { 0 } else { (s.pads[k].respawn_tick - s.tick).max(0) };
                    if !can_see(&e.rules, &e.map, me.pos, q.pos) { pad[1] += 1; pad[0] += (d.pads[k] == left) as usize; }
                }
                // change what this side was not told
                let mut t = *s;
                {
                    let f = &mut t.fighters[1 - x];
                    f.pos = open[rng.below(open.len())];
                    f.hp = 1 + rng.below(e.rules.max_hp as usize) as i32;
                    (f.cd_move, f.cd_dash) = (rng.below(4) as i32, rng.below(12) as i32);
                    for c in f.cd_attack.iter_mut() { *c = rng.below(12) as i32; }
                    f.state = [FState::Idle, FState::Stunned, FState::Recovering][rng.below(3)];
                    f.state_end = s.tick + rng.below(9) as i32;
                    f.power_until = if rng.below(2) == 0 { NO_BUFF } else { s.tick + rng.below(40) as i32 };
                }
                for p in t.pads.iter_mut() { *p = Pad { available: rng.below(2) == 0, respawn_tick: s.tick + rng.below(200) as i32 }; }
                for k in 0..t.n_projectiles as usize {
                    let p = &mut t.projectiles[k];
                    if p.owner as usize == x { continue }
                    shot_n += 1;
                    if d.shots >> k & 1 == 1 { shot_known += 1; } else { p.pos = open[rng.below(open.len())]; p.target = open[rng.below(open.len())]; }
                }
                for k in 0..t.n_areas as usize { let p = &mut t.areas[k]; if p.owner as usize != x && d.areas >> k & 1 == 0 { p.pos = open[rng.below(open.len())]; } }
                encode(e, &believed(s, x, &d), x, &mut a);
                encode(e, &believed(&t, x, &d), x, &mut b);
                if a.n != b.n || a.idx[..a.n] != b.idx[..b.n] || a.val[..a.n] != b.val[..b.n] { bad += 1; }
            }
        }
    }
    let pc = |q: [usize; 2]| if q[1] == 0 { "-".into() } else { format!("{:.1}% of {}", 100.0 * q[0] as f64 / q[1] as f64, q[1]) };
    println!("{} games, {n} sides' lessons; inputs that changed with hidden facts, or games that do not replay: {bad}", games.len());
    println!("in sight or not differs from the true position: {unsure}; in sight, tile, hp, dash or state differ from the truth: {seen_wrong} of {seen_n}");
    println!("in sight, the opponent's attack cooldowns believed right: {} (always right would mean copied from the truth, unless it never leaves sight)", pc(cd));
    for (k, w) in ["1 to 5", "6 to 15", "16 and more"].iter().enumerate() { println!("hidden for {w:11} ticks: last-seen tile is the true one {}, the guess {}, hp {}", pc(hid[0][k]), pc(hid[1][k]), pc(hid[2][k])); }
    println!("pads out of sight believed right: {}; the opponent's shots known: {}; hidden ticks with shares: {hid_shares}", pc(pad), pc([shot_known, shot_n]));
}

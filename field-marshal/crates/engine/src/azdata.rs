//! Self-play games as `azgen` saves them and `aztrain` reads them: the seed, every tick's pair
//! of turns, and for every searched tick where the search put its visits and what it thought
//! the position was worth. The trainer replays the game on the engine to get the positions
//! back, so what the network is shown of a position can change without playing the games again.

use crate::pvnet::{class_of, Known, Sample, CLASSES};
use crate::turn::{AttackIn, DirIn, TargetIn};
use crate::{Engine, RawTurn};

const MAGIC: &[u8; 4] = b"AZG2";

#[derive(Clone)]
pub struct TickLog {
    pub turns: [RawTurn; 2],
    /// the search's value for fighter 0, when it counts in wins (-1 to 1)
    pub q: Option<f32>,
    /// per fighter, the share of visits on each kind of turn (out of 255); `None` when the tick
    /// was not searched (neither fighter could act)
    pub pol: Option<[[u8; CLASSES]; 2]>,
    /// per fighter, the tile it believed the other stood on when it decided this tick with the
    /// other out of sight (its search's likeliest guess); `None` in sight, or where the game
    /// was not played under fog. Saved by the arena, read by `GameLog::samples_known`.
    pub guess: [Option<[i32; 2]>; 2],
}

#[derive(Clone)]
pub struct GameLog {
    pub seed: i64,
    /// 1 fighter 0 won, -1 fighter 1 won, 0 a draw
    pub z: i8,
    pub ticks: Vec<TickLog>,
}

/// Earned visits (`Search::root_earned`) by kind of turn, as shares out of 255. A kind that
/// earned less than half a visit is left out.
pub fn shares_earned(visits: &[(RawTurn, f32)]) -> [u8; CLASSES] {
    let mut by = [0.0f32; CLASSES];
    for (t, n) in visits {
        by[class_of(t)] += *n;
    }
    let total: f32 = by.iter().filter(|v| **v >= 0.5).sum();
    let mut out = [0u8; CLASSES];
    for c in 0..CLASSES {
        if by[c] >= 0.5 && total > 0.0 {
            out[c] = ((by[c] as f64 / total as f64) * 255.0).round().max(1.0) as u8;
        }
    }
    out
}

/// Visits by kind of turn, as shares out of 255 (a visited kind never rounds down to zero).
pub fn shares(visits: &[(RawTurn, u32)]) -> [u8; CLASSES] {
    let mut by = [0u32; CLASSES];
    for (t, n) in visits {
        by[class_of(t)] += *n;
    }
    let total: u32 = by.iter().sum();
    let mut out = [0u8; CLASSES];
    for c in 0..CLASSES {
        if by[c] > 0 {
            out[c] = ((by[c] as f64 / total as f64) * 255.0).round().max(1.0) as u8;
        }
    }
    out
}

fn put_turn(t: &RawTurn, out: &mut Vec<u8>) {
    let dir = |d: DirIn| match d {
        DirIn::Dir(d) => d,
        _ => 255,
    };
    out.push(dir(t.mv));
    out.push(dir(t.dash));
    match t.attack {
        AttackIn::Named { attack, target: TargetIn::Tile(p) } => out.extend_from_slice(&[attack, 1, p[0] as i8 as u8, p[1] as i8 as u8]),
        AttackIn::Named { attack, .. } => out.extend_from_slice(&[attack, 0, 0, 0]),
        _ => out.extend_from_slice(&[255, 0, 0, 0]),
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

impl GameLog {
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.push(self.z as u8);
        out.extend_from_slice(&(self.ticks.len() as u32).to_le_bytes());
        for t in &self.ticks {
            put_turn(&t.turns[0], out);
            put_turn(&t.turns[1], out);
            let guessed = t.guess.iter().any(|g| g.is_some());
            out.push(t.pol.is_some() as u8 | (t.q.is_some() as u8) << 1 | (guessed as u8) << 2);
            out.push((t.q.unwrap_or(0.0).clamp(-1.0, 1.0) * 127.0).round() as i8 as u8);
            if let Some(pol) = &t.pol {
                for f in 0..2 {
                    let n = pol[f].iter().filter(|v| **v > 0).count();
                    out.push(n as u8);
                    for c in 0..CLASSES {
                        if pol[f][c] > 0 {
                            out.push(c as u8);
                            out.push(pol[f][c]);
                        }
                    }
                }
            }
            if guessed {
                for g in &t.guess {
                    match g {
                        Some(p) => out.extend_from_slice(&[p[0] as i8 as u8, p[1] as i8 as u8]),
                        None => out.extend_from_slice(&[128, 128]),
                    }
                }
            }
        }
    }

    /// Every game in a file's bytes. Stops quietly at a cut-off game.
    pub fn read_all(b: &[u8]) -> Vec<GameLog> {
        let mut games = Vec::new();
        let mut at = 0usize;
        'games: while at + 17 <= b.len() && &b[at..at + 4] == MAGIC {
            let seed = i64::from_le_bytes(b[at + 4..at + 12].try_into().unwrap());
            let z = b[at + 12] as i8;
            let n = u32::from_le_bytes(b[at + 13..at + 17].try_into().unwrap()) as usize;
            at += 17;
            let mut ticks = Vec::with_capacity(n);
            for _ in 0..n {
                if at + 14 > b.len() {
                    break 'games;
                }
                let turns = [get_turn(&b[at..at + 6]), get_turn(&b[at + 6..at + 12])];
                let (flags, q) = (b[at + 12], b[at + 13] as i8 as f32 / 127.0);
                at += 14;
                let mut pol = None;
                if flags & 1 != 0 {
                    let mut p = [[0u8; CLASSES]; 2];
                    for f in 0..2 {
                        if at >= b.len() {
                            break 'games;
                        }
                        let k = b[at] as usize;
                        at += 1;
                        if at + 2 * k > b.len() {
                            break 'games;
                        }
                        for i in 0..k {
                            let c = b[at + 2 * i] as usize;
                            if c < CLASSES {
                                p[f][c] = b[at + 2 * i + 1];
                            }
                        }
                        at += 2 * k;
                    }
                    pol = Some(p);
                }
                let mut guess = [None; 2];
                if flags & 4 != 0 {
                    if at + 4 > b.len() {
                        break 'games;
                    }
                    for f in 0..2 {
                        if b[at + 2 * f] != 128 {
                            guess[f] = Some([b[at + 2 * f] as i8 as i32, b[at + 2 * f + 1] as i8 as i32]);
                        }
                    }
                    at += 4;
                }
                ticks.push(TickLog { turns, q: if flags & 2 != 0 { Some(q) } else { None }, pol, guess });
            }
            games.push(GameLog { seed, z, ticks });
        }
        games
    }

    /// Replays the game and adds its searched positions to `out`. False when the replay does
    /// not end as the game did (a file from another engine or map): nothing is added then.
    pub fn samples(&self, e: &Engine, out: &mut Vec<Sample>) -> bool {
        let mut s = e.new_match(self.seed);
        let start = out.len();
        for t in &self.ticks {
            if s.result.is_some() {
                break;
            }
            if let Some(pol) = &t.pol {
                out.push(Sample { s, pol: *pol, q: t.q.unwrap_or(0.0), has_q: t.q.is_some(), z: self.z, known: None });
            }
            e.step(&mut s, &t.turns);
        }
        let z = crate::pvsearch::outcome(&s).map(|v| v as i8);
        if z != Some(self.z) {
            out.truncate(start);
            return false;
        }
        true
    }

    /// As `samples`, with each position marked by what the fighters knew of each other in it
    /// (`pvnet::Known`: the other as it was on the last tick the two were in sight, and the
    /// ticks since), so that each fighter is taught on what it could know and never on where
    /// a hidden opponent was. For games played under the game's fog (the arena's ARENA_AZ).
    pub fn samples_known(&self, e: &Engine, out: &mut Vec<Sample>) -> bool {
        self.samples_fog(e, false, out)
    }

    /// As `samples`, with each fighter taught on the position it believed it was in: out of
    /// sight the other stands where the fighter's own search guessed it to be (`TickLog::guess`,
    /// saved by the arena; as last seen where there is no guess), its shots and bursts the
    /// fighter did not see are left out, and the board is read as the bot reads its guess in
    /// play (`Known::believed`). The lesson is then given on what the search was looking at when
    /// it chose, not on the true position it could not see.
    pub fn samples_believed(&self, e: &Engine, out: &mut Vec<Sample>) -> bool {
        self.samples_fog(e, true, out)
    }

    fn samples_fog(&self, e: &Engine, believed: bool, out: &mut Vec<Sample>) -> bool {
        let mut s = e.new_match(self.seed);
        let start = out.len();
        let mut known = Known::start(e, &s);
        for t in &self.ticks {
            if s.result.is_some() {
                break;
            }
            if let Some(pol) = &t.pol {
                let mut k = known;
                if believed && k.age > 0 {
                    k.believed = true;
                    for x in 0..2 {
                        if let Some(p) = t.guess[x] {
                            k.seen[1 - x].pos = p;
                        }
                    }
                }
                out.push(Sample { s, pol: *pol, q: t.q.unwrap_or(0.0), has_q: t.q.is_some(), z: self.z, known: Some(k) });
            }
            e.step(&mut s, &t.turns);
            known = known.next(e, &s);
        }
        let z = crate::pvsearch::outcome(&s).map(|v| v as i8);
        if z != Some(self.z) {
            out.truncate(start);
            return false;
        }
        true
    }
}

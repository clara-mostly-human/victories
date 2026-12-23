//! What a push can bring where it is no sure win: by both tiles and by what each may do, the most a move with a push brings on average where the
//! other moves by its odds (`Pushes`). What pushes really brought there, counted in real games, is `real` of that.

use super::{kind, Crossing};
use crate::habits::Odds;
use crate::movemap::{parallel, turn_of, GOS};
use crate::setupbook::weapons;
use crate::turn::{AttackIn, TargetIn};
use crate::Engine;

/// By the pusher's tile and the other's, what the pusher may do and what the other may (`Crossing::can`).
pub struct Pushes {
    hp: Vec<f32>,
    tiles: usize,
}

impl Pushes {
    /// `odds`: of the moves of the one who is pushed, with us on the first tile and it on the second.
    pub fn new(e: &Engine, c: &Crossing, odds: &Odds) -> Pushes {
        let n = c.m.tiles.len();
        let push = weapons(e)[1];
        let mut start = crate::crossing::calm(e);
        // (before the zone)
        start.tick = 20;
        let rows = parallel(n, |a| {
            let mut out = vec![0.0f32; n * 16];
            for (b, _) in &c.near[a] {
                let b = *b as usize;
                let mut s = start;
                (s.fighters[0].pos, s.fighters[1].pos) = (c.m.tile(c.m.tiles[a]), c.m.tile(c.m.tiles[b]));
                let hp = s.fighters[1].hp;
                // what it loses by our move and its own
                let lost: Vec<[f32; GOS]> = (0..GOS).map(|go| std::array::from_fn(|h| {
                    let (mut n, mut t) = (s, turn_of(go));
                    t.attack = AttackIn::Named { attack: push as u8, target: TargetIn::Missing };
                    e.step(&mut n, &[t, turn_of(h)]);
                    (hp - n.fighters[1].hp) as f32
                })).collect();
                let may = |can: usize, go: usize| go == 0 || can >> (kind(go) - 1) & 1 != 0;
                for theirs in 0..4 {
                    let p: Vec<f32> = (0..GOS).map(|h| if !may(theirs, h) { 0.0 } else if theirs == 0 { 1.0 } else { odds.of(a, theirs, h)[b] }).collect();
                    let all: f32 = p.iter().sum();
                    for ours in 0..4 {
                        let of = |go: usize| lost[go].iter().zip(&p).map(|(hp, p)| hp * p).sum::<f32>() / all;
                        out[b * 16 + ours * 4 + theirs] = (0..GOS).filter(|g| may(ours, *g)).map(of).fold(0.0, f32::max);
                    }
                }
            }
            out
        });
        Pushes { hp: rows.concat(), tiles: n }
    }

    #[inline]
    pub fn of(&self, pusher: usize, other: usize, ours: usize, theirs: usize) -> f32 {
        self.hp[(pusher * self.tiles + other) * 16 + ours * 4 + theirs]
    }
}

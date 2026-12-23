//! What a turn out of the other's sight opens to it, and to us: the setups (`setuppack`, solved with both sides at their best) that are on right after each
//! of our moves, over where the other can be then. Mike's rule for every turn: never move into a bad position; the plan for a hidden opponent
//! (`seek`) comes after that.

use crate::movemap::GOS;
use crate::setupbook::Waits;
use crate::setuppack::{query, Pack};
use crate::unseen::Unseen;

/// Hp of setups after a move, each times how likely the other stands so: those it has on us while we see each other, and while we don't; and ours on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub seen: f32,
    pub hidden: f32,
    pub ours_seen: f32,
    pub ours_hidden: f32,
}

impl Unseen<'_> {
    /// By our move. `ours`: what our gun, push and frost wait for now; `theirs`: their push and frost, as far as we know (their gun the picture knows).
    /// None: we can't make it, or are slowed or stunned.
    pub fn openings(&self, packs: &[Pack], ours: [i32; 3], theirs: [i32; 2]) -> Option<[Option<Open>; GOS]> {
        let (t, me) = (self.t, self.me?);
        let m = t.m;
        let at = m.tile_at(me.0);
        // (the waits as they are one tick on)
        let then = |x: i32| (x - 1).max(0) as u8;
        let feet: Vec<[u8; 3]> = m.waits.iter().map(|w| [w.held as u8, w.step as u8, w.dash as u8]).collect();
        let arms = |f: [u8; 3], [gun, push, frost]: [u8; 3]| -> Waits { [f[0], f[1], f[2], gun, push, frost] };
        let [our_power, their_power] = [self.mine.1, self.power_until()].map(|p| (p - self.tick - 1).max(0));
        // (their gun: ready, or just fired)
        let ready = self.loaded_next();
        let there: Vec<(usize, usize, f32)> = self.after_next().chunks(t.w).enumerate().flat_map(|(b, r)| r.iter().enumerate().filter(|x| *x.1 > LEAST).map(move |(x, p)| (b, x, *p))).collect();
        let their: Vec<[(Waits, i32); 2]> = feet.iter().map(|f| [0, 4].map(|gun| (arms(*f, [gun, then(theirs[0]), then(theirs[1])]), their_power))).collect();
        Some(std::array::from_fn(|g| {
            let (a, wait) = (m.alone(at, g), m.may(at, me.1, g)?);
            let mine = (arms(feet[wait], ours.map(then)), our_power);
            let from = m.place(a);
            let mut out = Open::default();
            for (b, x, p) in &there {
                let tile = m.tiles[*b];
                let seen = t.sees[from][*b];
                for (them, p) in their[*x].iter().zip([p * ready, p * (1.0 - ready)]).filter(|x| x.1 > LEAST) {
                    let win = |who: u16, on: u16, q: u64| packs.iter().filter_map(|k| k.best(who as usize, on as usize, q).map(|o| k.win(o))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
                    let (theirs, ours) = (win(tile, a, query(them, &mine)), win(a, tile, query(&mine, them)));
                    if seen {
                        (out.seen, out.ours_seen) = (out.seen + p * theirs, out.ours_seen + p * ours);
                    } else {
                        (out.hidden, out.ours_hidden) = (out.hidden + p * theirs, out.ours_hidden + p * ours);
                    }
                }
            }
            Some(out)
        }))
    }
}

/// Less likely places than this are left out.
const LEAST: f32 = 1e-4;

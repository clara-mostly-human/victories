//! Several shots of one move in the air at once.
//!
//! A shot in the air can only help the one who fired it, so a move with all the shots of a group
//! is worth at least as much as the move with any one of them, and a group that comes to no more
//! than the limit rules out every shot in it. What it leads to is a position like any other. (A
//! hit can also hurt who fired the shot: when the other is healed to the full after it, when a
//! power pad could have been taken first, or when it ends a game in which there was still a
//! health pad to be had. The caller makes no groups then: `Hooks::groups`.)
//!
//! A shot aimed at the tile it would leave from is none, and stays ready: that can be worth more
//! than any shot. `Info::of` keeps those that a move can lead to out of its groups; where one
//! comes up all the same, the group says nothing.

use crate::window::Window;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// A turn that is a group: the move in the low 8 bits, then which turn of the list its shots
/// start at, then how many there are, less one.
pub(super) const GROUP: u32 = 1 << 31;
/// The most shots in the air after one: more than that and the position under it could not be
/// played on the GPU, where every seat fires on.
pub(super) const ROOM: usize = victris_gpu::GP - 2;
/// The most shots in one.
pub(super) const MOST: usize = 32;

pub(super) fn code(body: u32, first: usize, n: usize) -> u32 {
    assert!(body < 256 && first < 1 << 16 && (1..=MOST).contains(&n));
    GROUP | body | (first as u32) << 8 | (n as u32 - 1) << 24
}
/// Its shots: the first, and how many.
pub(super) fn shots(code: u32) -> (usize, usize) {
    ((code >> 8 & 0xFFFF) as usize, (code >> 24 & 31) as usize + 1)
}

/// The position after a pair of turns, by seat, of which one can be a group; `lists`: the seats'
/// turns. `d` ticks are left then. False: the group says nothing of its shots there, since one of
/// them is none, or there are more than there is room for. The GPU does the same in `volley`
/// (cells.metal).
pub(super) fn after(e: &Engine, win: &Window, s: &State, pair: [u32; 2], lists: [&[u32]; 2], d: u32) -> (State, bool) {
    // (a position is large: it is written where it is to be, and copied as seldom as can be)
    let play = |to: &mut State, pair: [u32; 2]| {
        *to = *s;
        e.step(to, &pair.map(RawTurn::unpack));
    };
    let mut bare = *s;
    let Some(i) = (0..2).find(|i| pair[*i] & GROUP != 0) else {
        e.step(&mut bare, &pair.map(RawTurn::unpack));
        return (bare, true);
    };
    let with = |c: u32| {
        let mut p = pair;
        p[i] = c;
        p
    };
    e.step(&mut bare, &with(pair[i] & 255).map(RawTurn::unpack));
    let (first, n) = shots(pair[i]);
    let new = |p: &victris_engine::state::Projectile| p.owner as usize == i && p.id >= s.next_projectile_id;
    let gun = |s: &State| s.fighters[i].cd_attack;
    let hits = |one: &State| one.fighters[1 - i].hp != bare.fighters[1 - i].hp || one.result.is_some();
    // the first of them, what each has put in the air, and the first that hits at once
    let (mut one, mut to, mut hit, mut none) = (bare, None, None, 0);
    let mut flown = [None; MOST];
    for (k, c) in lists[i][first..first + n].iter().enumerate() {
        play(&mut one, with(*c));
        none += usize::from(gun(&one) == gun(&bare));
        if none > 0 || hit.is_some() {
            continue;
        }
        if hits(&one) {
            hit = Some(one);
            continue;
        }
        flown[k] = one.projectiles().iter().find(|p| new(p)).copied();
        if k == 0 {
            to = Some(one);
        }
    }
    if none > 0 {
        return (bare, none == n);
    }
    if let Some(one) = hit {
        // it hits at once, and no other can do more
        return (one, true);
    }
    let mut to = to.expect("a group has a shot");
    if let Some(k) = to.projectiles().iter().position(new) {
        let last = to.n_projectiles as usize - 1;
        to.projectiles[k] = to.projectiles[last];
        to.projectiles[last] = bare.projectiles[15];
        to.n_projectiles -= 1;
    }
    // (none in the air is kept that can hit nobody any more: there is little room; how far the
    // two can go does not depend on what is in the air)
    let look = win.look(&to, d);
    let mut kept = 0;
    for k in 0..to.n_projectiles as usize {
        let p = to.projectiles[k];
        if win.way(&to, &look, &p).is_some() {
            to.projectiles[kept] = p;
            kept += 1;
        }
    }
    to.projectiles[kept..].fill(bare.projectiles[15]);
    to.n_projectiles = kept as _;
    let mut ways: Vec<(u64, u64)> = Vec::with_capacity(n);
    for shot in &flown[..n] {
        let Some(p) = shot else { continue };
        let Some(way) = win.way(&to, &look, p) else { continue };
        if !ways.contains(&way) {
            ways.push(way);
            if to.n_projectiles as usize > ROOM {
                return (to, false);
            }
            to.projectiles[to.n_projectiles as usize] = *p;
            to.n_projectiles += 1;
        }
    }
    (to, true)
}

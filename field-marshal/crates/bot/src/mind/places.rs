//! Where an opponent out of sight can be: the positions of the last turn, each played on with the turn we sent and with every turn that its search expected of the
//! other. What we see of the board now rules most of them out.

use super::Guess;
use crate::tracker::Tracker;
use victris_engine::events::Event;
use victris_engine::map::{PadKind, MAX_PADS};
use victris_engine::observe::can_see;
use victris_engine::state::{Fighter, Pad};
use victris_engine::turn::AttackIn;
use victris_engine::{RawTurn, State};

type Pads = [Pad; MAX_PADS];

/// So many of them are searched, the likeliest ones.
const MOST: usize = 3;
/// How likely a place is where the other would have been hit, or have taken a pad, and it is known that it wasn't or hasn't.
const HARDLY: f32 = 0.01;

/// `s` as we know it, with the other fighter wherever it can be, and how likely each is (together 1), the likeliest first. `last`: what was held possible a
/// tick ago; `ours`: the turn we sent then.
pub(super) fn places(t: &Tracker, s: &State, last: &[Guess], ours: &RawTurn) -> Vec<(State, f32)> {
    let mut found: Vec<(Fighter, f32, Pads)> = Vec::new();
    for g in last {
        let all: f32 = g.theirs.iter().map(|a| a.1 as f32).sum();
        for (turn, n) in g.theirs.iter().filter(|a| a.1 > 0) {
            let Some((o, pads, fits)) = after(t, s, &g.at, ours, turn) else { continue };
            let w = fits * g.weight * *n as f32 / all;
            match found.iter_mut().find(|p| p.0 == o && p.2 == pads) {
                Some(p) => p.1 += w,
                None => found.push((o, w, pads)),
            }
        }
    }
    // (nothing that was expected fits what we see: the tracker's own guess)
    if found.is_empty() { found.push((s.fighters[1 - t.me], 1.0, s.pads)); }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(MOST);
    let sum = found.iter().map(|p| p.1).sum::<f32>().max(1e-9);
    found.into_iter().map(|(o, w, pads)| (with(t, s, o, pads), w / sum)).collect()
}

/// The other fighter and the pads after `from`, when we sent `ours` and it `theirs`, and how well that fits what we were told since (1: nothing speaks against it).
/// None: we would see it there, or it can't be there.
fn after(t: &Tracker, s: &State, from: &State, ours: &RawTurn, theirs: &RawTurn) -> Option<(Fighter, Pads, f32)> {
    let (e, me, them) = (&t.engine, t.me, 1 - t.me);
    let here = s.fighters[me].pos;
    let sees = |p| can_see(&e.rules, &e.map, here, p);
    // (an attack from out of sight would show)
    let mut turns = [RawTurn { attack: AttackIn::None, ..*theirs }; 2];
    turns[me] = *ours;
    let (mut next, mut events) = (*from, Vec::new());
    e.step_events(&mut next, &turns, &mut events);
    let (mut o, mut pads, mut fits) = (next.fighters[them], s.pads, 1.0);
    // Its hp and the pads are this place's own: healed where it walked onto a pad, less what the zone took. Of our hits we are told.
    let hurt = hits_on(&events, them);
    o.hp = (o.hp + hurt - t.told_hurt).max(1);
    o.alive = true;
    if hurt != t.told_hurt { fits = HARDLY; }
    for (i, pad) in e.map.pads.iter().enumerate() {
        if !sees(pad.pos) {
            pads[i] = next.pads[i];
        } else if s.pads[i].available != next.pads[i].available {
            fits *= HARDLY;
            // (gone, and not by us: it had it)
            if next.pads[i].available {
                match pad.kind {
                    PadKind::Health => o.hp = (o.hp + e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0, |h| h.amount)).min(e.rules.max_hp),
                    PadKind::Power => o.power_until = s.fighters[them].power_until,
                }
            }
        }
    }
    let can_be = e.map.in_bounds(o.pos) && t.possible.get((o.pos[1] * e.map.w + o.pos[0]) as usize) == Some(&true);
    (can_be && o.pos != here && !sees(o.pos)).then_some((o, pads, fits))
}

/// `s` with the other fighter as `o` and these pads. How long its weapons still take is known better from what we saw it do.
fn with(t: &Tracker, s: &State, o: Fighter, pads: Pads) -> State {
    let mut root = State { pads, ..*s };
    let known = root.fighters[1 - t.me];
    let f = &mut root.fighters[1 - t.me];
    *f = o;
    f.cd_attack.iter_mut().zip(&known.cd_attack).for_each(|(a, k)| *a = (*a).max(*k));
    f.power_until = f.power_until.max(known.power_until);
    root
}

/// The damage fighter `x` took from the other in these events: all that the other is told of it when it can't see it.
fn hits_on(events: &[Event], x: usize) -> i32 {
    let no = x as u8 + 1;
    events.iter().map(|v| match v {
        Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target == no => *damage,
        Event::Collision { damage, .. } => *damage,
        _ => 0,
    }).sum()
}

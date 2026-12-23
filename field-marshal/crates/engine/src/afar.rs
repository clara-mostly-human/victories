//! What the end of a way is worth while the other is out of sight, by the settled tables: the question of the route search (`route::Ask`) answered as the live turn
//! answers it for the ends of its ticks, with the pads, the weapons that still load, the power-ups and the zone from there on.

use super::oneturn::{near_waits, ours_of, theirs_of, wait_nr, Then};
use super::padtables::Coming;
use super::settled::Mix;
use super::{more, OnePass};
use crate::heals::Race;
use crate::healths::Missing;
use crate::map::PadKind;
use crate::movemap::Wait;
use crate::route::End;
use crate::setupbook::{waits, weapons};
use crate::state::State;
use crate::Engine;
use std::cell::RefCell;

/// The turns a way has at most.
const TURNS: usize = 9;

pub struct Afar<'a> {
    o: &'a OnePass<'a>,
    waits: Vec<u8>,
    begins: i32,
    /// by turns gone: what is read the same wherever the two are
    after: Vec<Turn>,
    /// the hp a health pad brings us, and what each misses then without one and with one had on the way
    heals: f32,
    missing: Option<[Missing; 2]>,
    /// the health pads of the map, by bit
    healing: u32,
    powering: u32,
}

struct Turn {
    /// with the power-ups as they are, and with one we have just taken
    settled: [Mix; 2],
    pay: [[f32; 2]; 2],
    /// what gun, push and frost of the other's still wait for
    theirs: [usize; 3],
    /// the pads that count, and which of the map's each is
    coming: Vec<(Coming, u32)>,
    lying: Vec<(usize, u32)>,
    /// the health pads that come back later (`OnePass::heals`), without a heal on the way and with one
    later: [Vec<Race>; 2],
    /// what the zone leaves of the health pads
    visits: Option<[Vec<f32>; 2]>,
}

impl<'a> Afar<'a> {
    /// For fighter `x` of `s`, the other as it is believed to be. `power`: how long its power-up lasts.
    pub fn new(o: &'a OnePass<'a>, e: &Engine, s: &State, x: usize, power: i32) -> Afar<'a> {
        let (ours, theirs) = (waits(s, x, &weapons(e)), waits(s, 1 - x, &weapons(e)));
        let hp = [x, 1 - x].map(|i| s.fighters[i].hp);
        let (heal, lasts) = e.rules.pickups.as_ref().map_or((0, 0), |p| (p.health.map_or(0, |h| h.amount), p.power.map_or(0, |p| p.duration)));
        let heals = heal.min(e.rules.max_hp - hp[0]);
        let bits = |kind: PadKind| e.map.pads.iter().enumerate().filter(|p| p.1.kind == kind).map(|p| 1 << p.0).sum();
        let after = (0..TURNS).map(|t| {
            let left = |ours: i32| [ours - t as i32, power - t as i32].map(|x| x.max(0));
            let both = [left(ours.1), left(lasts + t as i32)];
            let lying = o.healths.as_ref().map_or(Vec::new(), |h| h.lying(s, t));
            let visits = o.healths.as_ref().zip(o.ring.as_ref()).and_then(|(h, r)| h.left(e, o.c, r, s.tick + t as i32 - 1, &lying.iter().map(|x| (x.0, None)).collect::<Vec<_>>(), hp));
            let later = [hp[0], hp[0] + heals].map(|us| o.heals.as_ref().map_or(Vec::new(), |h| h.races(e, s, t, t, [us, hp[1]])));
            Turn {
                settled: both.map(|l| o.settled.mix(l)),
                pay: both.map(|l| l.map(|x| more(e, x > 0))),
                theirs: [0, 1, 2].map(|i| (theirs.0[3 + i] as usize).saturating_sub(t)),
                coming: o.pads.as_ref().map_or(Vec::new(), |p| p.coming(s, t).into_iter().map(|x| (x, 1 << p.pad(x.0))).collect()),
                lying: lying.into_iter().map(|x| (x.0, 1 << x.1)).collect(),
                later,
                visits,
            }
        }).collect();
        let missing = o.healths.as_ref().map(|h| [h.missing(hp), h.missing([hp[0] + heals, hp[1]])]);
        Afar { o, waits: near_waits(o.c.m), begins: s.tick, after, heals: heals as f32, missing, healing: bits(PadKind::Health), powering: bits(PadKind::Power) }
    }

    /// Hp from the end of a way on, ours less theirs, with what the pads on it brought: to be asked for many ends.
    pub fn worth(&'a self) -> impl Fn(&End) -> f32 + 'a {
        let o = self.o;
        // (by the turns gone and the pads had, of which there are few: what holds wherever the two are)
        let known: RefCell<Vec<(usize, u32, Then)>> = RefCell::new(Vec::new());
        move |x: &End| {
            let mut known = known.borrow_mut();
            let nr = known.iter().position(|k| (k.0, k.1) == (x.after, x.had)).unwrap_or_else(|| {
                known.push((x.after, x.had, self.then(x.after, x.had)));
                known.len() - 1
            });
            let (m, then) = (o.c.m, &known[nr].2);
            let [held, step, dash, gun, push, frost] = x.waits.map(|w| w as usize);
            let us = wait_nr(&self.waits, Wait { step: step as i32, dash: dash as i32, held: held as i32 });
            let seats = [(m.place(x.tile), us as usize), (m.place(x.their), wait_nr(&self.waits, x.their_wait) as usize)];
            let here = o.there(then, o.c.number(seats[0], seats[1]), seats, [[gun, push, frost], self.after[x.after.min(TURNS - 1)].theirs]);
            let zone = seats.map(|s| o.ring.as_ref().map_or(0.0, |r| r.after(self.begins + x.after as i32 - 1, s.0, s.1)));
            let healed = x.had & self.healing != 0;
            let later = o.heals.as_ref().map_or(0.0, |h| h.at(self.after[x.after.min(TURNS - 1)].later[healed as usize].iter(), seats));
            ours_of(&here) - theirs_of(&here) - zone[0] + zone[1] + later + if healed { self.heals } else { 0.0 }
        }
    }

    fn then(&'a self, after: usize, had: u32) -> Then<'a> {
        let t = &self.after[after.min(TURNS - 1)];
        let (healed, powered) = ((had & self.healing != 0) as usize, (had & self.powering != 0) as usize);
        let coming = t.coming.iter().filter(|p| p.1 & had == 0).map(|p| p.0).collect();
        let lying = t.lying.iter().filter(|p| p.1 & had == 0).map(|p| p.0).collect();
        self.o.then(self.begins + after as i32, &t.settled[powered], coming, lying, self.missing.as_ref().map(|l| &l[healed]), t.visits.as_ref(), t.pay[powered])
    }
}

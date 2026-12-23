//! What the health pads that lie there add to the settled tables, by how much hp the two miss (MAP-8e-health.json says how the Air's files lie). Read from both
//! sides, so one number a position does for both: what the one who misses so much gets against the other who misses so much.

use super::crossing::onepass::padtables::Halves;
use super::crossing::onepass::ring::Ring;
use crate::crossing::Crossing;
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::parallel;
use crate::state::State;
use crate::Engine;
use std::borrow::Cow;

/// The shares of all hp missing that there are tables for: of the one who gets it, and of the other. Nobody can use more than the pad heals.
const MISS: [f32; 3] = [0.0, 0.12, 0.25];
const OTHER: [f32; 4] = [0.0, 0.12, 0.25, 0.75];
/// The numbers of the tables to 1 hp, with both pads and with one.
const PER_HP: [f32; 2] = [2.0, 4.0];

pub struct Healths {
    /// signed bytes: with both pads, by `MISS` and `OTHER` without the first of all (nobody misses any), by position; then the same with the first pad alone
    all: Cow<'static, [u8]>,
    halves: Halves,
    /// how many positions a table has, with both and with one
    sizes: [usize; 2],
    /// the health pads of the map, and how much all hp are
    pads: [usize; 2],
    full: f32,
    /// how much a pad heals
    heals: f32,
}

/// Which tables count how much for a turn, for us and for them.
pub struct Missing([Vec<(usize, f32)>; 2]);

impl Healths {
    pub fn read(e: &Engine, c: &Crossing, all: Cow<'static, [u8]>) -> Result<Healths, String> {
        let halves = Halves::of(e, c.m)?;
        let sizes = [c.places(), halves.places()];
        let mut pads: Vec<usize> = (0..e.map.pads.len()).filter(|k| e.map.pads[*k].kind == PadKind::Health).collect();
        pads.sort_by_key(|k| e.map.pads[*k].pos[1]);
        if all.len() != (MISS.len() * OTHER.len() - 1) * (sizes[0] + sizes[1]) {
            return Err(format!("health: {} bytes", all.len()));
        }
        Ok(Healths { all, halves, sizes, pads: pads.try_into().map_err(|_| "health: not two pads")?, full: e.rules.max_hp as f32, heals: e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0.0, |h| h.amount as f32) })
    }

    /// All the tables from the Air's (`file`: by what we miss, what they miss, and "one" or "both"; what we get by position, then what they get).
    pub fn table(e: &Engine, c: &Crossing, file: &dyn Fn(f32, f32, &str) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
        let (n, w, halves) = (c.m.tiles.len(), c.m.n_waits(), Halves::of(e, c.m)?);
        let mut out = Vec::new();
        for (one, name) in ["both", "one"].into_iter().enumerate() {
            let places: Vec<usize> = if one == 0 { c.m.homes.iter().map(|h| c.m.place(*h)).collect() } else { halves.tiles() };
            let half = places.len() * w * w * n;
            for (x, y) in MISS.iter().flat_map(|x| OTHER.iter().map(move |y| (*x, *y))).skip(1) {
                let ours = file(x, y, name)?;
                // (seen from the other side: we miss what they do there)
                let theirs = file(y.min(MISS[2]), x, name)?;
                if ours.len() != 2 * half || theirs.len() != 2 * half {
                    return Err(format!("health {x},{y}-{name}: {} and {} bytes", ours.len(), theirs.len()));
                }
                let mean = parallel(places.len(), |h| {
                    (0..w * w * n).map(|k| {
                        let (us, them) = ((places[h], k / n / w), (k % n, k / n % w));
                        let seen = if one == 0 { c.number(them, us) } else { halves.number(them, us) };
                        ((ours[h * w * w * n + k] as i8 as i16 + theirs[half + seen] as i8 as i16) >> 1) as i8 as u8
                    }).collect::<Vec<u8>>()
                });
                out.extend(mean.concat());
            }
        }
        Ok(out)
    }

    /// The health pads that lie there `ahead` ticks from now, as `at` has them, and which pads of the map they are.
    pub fn lying(&self, s: &State, ahead: usize) -> Vec<(usize, usize)> {
        (0..2).map(|k| (k, self.pads[k])).filter(|x| Facts::pad_clock(s, x.1) <= ahead).collect()
    }

    /// Of fighters with so much hp, we first.
    pub fn missing(&self, hp: [i32; 2]) -> Missing {
        let share = hp.map(|hp| 1.0 - hp as f32 / self.full);
        let near = |list: &[f32], x: f32| -> Vec<(usize, f32)> {
            let k = list.iter().rposition(|m| *m <= x).unwrap_or(0);
            match list.get(k + 1) {
                Some(next) => { let q = ((x - list[k]) / (next - list[k])).clamp(0.0, 1.0); vec![(k, 1.0 - q), (k + 1, q)] }
                None => vec![(k, 1.0)],
            }
        };
        Missing([[share[0], share[1]], [share[1], share[0]]].map(|[x, y]| {
            let (x, y) = (near(&MISS, x), near(&OTHER, y));
            x.iter().flat_map(|x| y.iter().map(move |y| (x.0 * OTHER.len() + y.0, x.1 * y.1))).filter(|t| t.0 > 0 && t.1 > 0.0).map(|t| (t.0 - 1, t.1)).collect()
        }))
    }

    /// How much of what they add is left when going there costs hp in the zone: by side, by its place at the last tick gone through (`tick`: the one before it);
    /// none while the zone reaches no pad. The tables know of no zone.
    pub fn left(&self, e: &Engine, c: &Crossing, ring: &Ring, tick: i32, lying: &[(usize, Option<usize>)], hp: [i32; 2]) -> Option<[Vec<f32>; 2]> {
        if lying.is_empty() || !ring.on(tick) {
            return None;
        }
        let pads: Vec<usize> = lying.iter().map(|x| c.m.place(c.m.tile_at(e.map.pads[self.pads[x.0]].pos))).collect();
        let costs: Vec<f32> = (0..c.m.tiles.len()).map(|a| pads.iter().map(|p| ring.visit(c, tick, a, *p)).fold(f32::MAX, f32::min)).collect();
        Some(hp.map(|hp| {
            let gains = self.heals.min(self.full - hp as f32).max(1.0);
            costs.iter().map(|x| (1.0 - x / gains).max(0.0)).collect()
        }))
    }

    /// What the pads of `lying` add for us and for them. `settled`: the position's number in the settled tables, from our side and from theirs; our place and wait, theirs.
    pub fn at(&self, lying: &[usize], missing: &Missing, settled: impl Fn(usize) -> usize, seats: [(usize, usize); 2]) -> [f32; 2] {
        let one = (lying.len() < 2) as usize;
        let from = one * (MISS.len() * OTHER.len() - 1) * self.sizes[0];
        std::array::from_fn(|side| {
            if lying.is_empty() || missing.0[side].is_empty() {
                return 0.0;
            }
            let k = if one == 0 { settled(side) } else { self.halves.of_pad(lying[0], seats[side], seats[1 - side]) };
            missing.0[side].iter().map(|(t, q)| q * self.all[from + t * self.sizes[one] + k] as i8 as f32).sum::<f32>() / PER_HP[one]
        })
    }
}

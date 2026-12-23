//! What a search may use of the machine at this moment.
//!
//! The router (`fleet chip`) works it out for every bot whenever one of them starts or ends a move; the bot's
//! own thread for it stores the answer here, and the search reads it before every hand-over. It is one
//! word, so the parts always belong together and nobody ever waits. Until a router answers it says
//! `Part::WHOLE`: everybody hands over all it can, and the GPU, which takes what it is given in the order it is given,
//! shares itself out evenly.
//!
//! Before each hand-over a search takes `SHARE.now()`, asks its `Purse` whether a wave may go, keeps `Part::out` waves out at
//! most and fills them with `Part::lines` lines (`Waves::go`). (How exactly the parts come out in a queue is tested with the router:
//! `chip.rs` and `tests/chipwaves.rs` of the bot.)

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// of the GPU's time, 0 to 1
    pub gpu: f32,
    /// how large its waves are against a full one, 0 to 1. The search with the largest part always sends full ones: where
    /// the GPU goes round, only how they compare counts, and small waves cost it nearly as much as full ones.
    pub wave: f32,
    /// waves out at once: 2 alone, 1 beside others, whose waves keep the GPU at work meanwhile
    pub out: u8,
    /// of every 8 batches that the Neural Engine takes
    pub ane: u8,
    /// threads that search, its own among them. 0: it stands still until the word changes (only while it waits for its next tick)
    pub cores: u8,
}

impl Part {
    /// Everything, with one core.
    pub const WHOLE: Part = Part { gpu: 1.0, wave: 1.0, out: 2, ane: 8, cores: 1 };

    pub fn holds(&self) -> bool {
        self.cores == 0 || self.gpu <= 0.0 && self.ane == 0
    }

    /// Whether nothing limits it but its own core: the search with the largest part, whose waves fill what the others leave.
    pub fn first(&self) -> bool {
        self.wave >= 1.0
    }

    /// Lines of its waves, when `full` are the most that go in one and fewer than `least` cost the GPU about as much
    /// time as `least` do. (Smaller than a full one for a small part: so many lines are chosen before one of
    /// them has its result, and a search with fewer lines in all stands fewer of those. `Purse` does the rest.)
    pub fn lines(&self, full: u32, least: u32) -> u32 {
        ((self.wave.clamp(0.0, 1.0) as f64 * full as f64).round() as u32).max(least).min(full)
    }

    /// Waves out and lines waiting for a search that goes by these two alone (`flow`), when it is held back: `most` lines are a
    /// full wave there.
    pub(crate) fn less(&self, most: u32) -> Option<(u32, u32)> {
        (!self.first() || self.out < 2).then(|| (self.out.max(1) as u32, self.lines(most, most / 8)))
    }

    fn word(&self) -> u64 {
        let part = |x: f32| (x.clamp(0.0, 1.0) as f64 * 65_535.0).round() as u64;
        part(self.gpu) | part(self.wave) << 16 | (self.out as u64) << 32 | (self.ane as u64) << 40 | (self.cores as u64) << 48
    }
    fn of(word: u64) -> Part {
        let part = |at: u32| ((word >> at & 0xffff) as f64 / 65_535.0) as f32;
        let small = |at: u32| (word >> at & 0xff) as u8;
        Part { gpu: part(0), wave: part(16), out: small(32), ane: small(40), cores: small(48) }
    }
}

/// In the word: a router has written it.
const TOLD: u64 = 1 << 56;
/// The word itself.
#[derive(Debug)]
pub struct Share(AtomicU64);

impl Share {
    pub const fn whole() -> Share {
        // (`Part::WHOLE.word()`, which is no constant; a test compares them)
        Share(AtomicU64::new(0x0001_0802_ffff_ffff))
    }
    pub fn now(&self) -> Part {
        Part::of(self.0.load(Relaxed))
    }
    /// Whether a router has said that this search has all of the GPU. (Without one nobody knows who else is there.)
    pub fn alone(&self) -> bool {
        let word = self.0.load(Relaxed);
        let part = Part::of(word);
        word & TOLD != 0 && part.gpu >= 1.0 && part.first() && part.out >= Part::WHOLE.out
    }
    pub fn set(&self, part: Part) {
        self.0.store(part.word() | TOLD, Relaxed);
    }
}

/// Keeps a search to its part of the GPU's time. It gets the part as time goes by, pays with the time
/// that its waves took there, and hands no wave over while it owes. The first search (`Part::first`) never has to
/// wait, so that no time is left unused. Seconds of any clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct Purse {
    has: f64,
    at: f64,
}

impl Purse {
    /// What it can have put by at most: a pause (our own core was busy with the tree) must not end in a rush that
    /// holds the others up.
    const MOST: f64 = 0.002;

    /// Whether a wave may go now. Asked again and again; it never waits.
    pub fn may(&mut self, now: f64, part: &Part) -> bool {
        self.has = (self.has + (now - self.at).max(0.0) * part.gpu as f64).min(Self::MOST);
        self.at = now;
        if part.first() {
            // (what it takes beyond its part is what the others leave: it owes nothing for that later)
            self.has = self.has.max(0.0);
        }
        !part.holds() && (part.first() || self.has >= 0.0)
    }
    /// Seconds until a wave may go, as things are.
    pub fn wait(&self, part: &Part) -> f64 {
        if part.first() { 0.0 } else { -self.has.min(0.0) / part.gpu.max(1e-3) as f64 }
    }
    /// A wave has been handed over that takes the GPU `seconds` (as the last one of its size did). Below 0: that was too much.
    pub fn pays(&mut self, seconds: f64) {
        self.has = (self.has - seconds).max(-0.02);
    }
}

/// This process's.
pub static SHARE: Share = Share::whole();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_holds_a_part() {
        assert_eq!(Share::whole().now(), Part::WHOLE);
        assert_eq!(Part::WHOLE.word(), 0x0001_0802_ffff_ffff);
        let s = Share::whole();
        for p in [Part { gpu: 0.37, wave: 0.8, out: 1, ane: 3, cores: 2 }, Part { gpu: 0.0, wave: 0.0, out: 0, ane: 0, cores: 0 }] {
            s.set(p);
            let q = s.now();
            assert!((p.gpu - q.gpu).abs() < 1e-4 && (p.wave - q.wave).abs() < 1e-4, "{q:?}");
            assert_eq!((p.out, p.ane, p.cores, p.holds()), (q.out, q.ane, q.cores, q.holds()));
        }
        assert!(s.now().holds() && !Part::WHOLE.holds());
        assert!(!s.alone() && !Share::whole().alone(), "nobody has said so");
        s.set(Part { cores: 2, ..Part::WHOLE });
        assert!(s.alone());
        s.set(Part { gpu: 0.7, out: 1, ..Part::WHOLE });
        assert!(!s.alone(), "the first of several");
    }

    #[test]
    fn a_small_part_makes_smaller_waves_down_to_what_pays() {
        let at = |wave: f32| Part { wave, ..Part::WHOLE }.lines(4096, 1024);
        assert_eq!([at(1.0), at(0.5), at(0.25), at(0.125), at(0.0)], [4096, 2048, 1024, 1024, 1024]);
        // a full wave smaller than what pays goes out as it is
        assert_eq!(Part::WHOLE.lines(512, 1024), 512);
        assert!(Part::WHOLE.first() && !Part { wave: 0.99, ..Part::WHOLE }.first());
    }

    #[test]
    fn a_purse_holds_a_search_to_its_part_of_the_time() {
        let small = Part { gpu: 0.2, wave: 0.4, out: 1, ..Part::WHOLE };
        let (mut p, mut first, mut spent, mut most) = (Purse::default(), Purse::default(), 0.0, 0.0);
        for k in 0..100_000 {
            let now = k as f64 * 1e-5;
            // (a stop of 50 ms in the middle)
            if (50_000..55_000).contains(&k) {
                continue;
            }
            if p.may(now, &small) {
                p.pays(0.0005);
                spent += 0.0005;
            }
            assert!(first.may(now, &Part::WHOLE), "the first search never waits");
            first.pays(0.001);
            most = f64::max(most, spent - 0.2 * now);
        }
        assert!((0.188..0.2).contains(&spent), "{spent}");
        assert!(most < 0.003, "{most}");
        assert!(!p.may(2.0, &Part { gpu: 0.5, ane: 0, cores: 0, ..small }), "told to stand still, it stands still");
    }
}

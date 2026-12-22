//! What a search may use of the machine at this moment.
//!
//! The router (`fleet chip`) works it out for every bot whenever one of them starts or ends a move; the bot's
//! own thread for it stores the answer here, and the search reads it before every hand-over. It is one
//! word, so the parts always belong together and nobody ever waits. Until a router answers it says
//! `Part::WHOLE`: everybody hands over all it can, and the GPU, which takes what it is given in the order it is given,
//! shares itself out evenly.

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

    /// Lines of a wave, and to send one only every so many times it could: `full` lines are the most that go in one, and
    /// below `least` a wave costs the GPU about as much as one of `least`. (The two together always make `wave`.)
    pub fn waves(&self, full: u32, least: u32) -> (u32, u32) {
        let size = (self.wave.clamp(0.0, 1.0) as f64 * full as f64).max(1.0);
        let every = (least.min(full) as f64 / size).ceil().max(1.0);
        ((size * every).round().min(full as f64) as u32, every as u32)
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
    pub fn set(&self, part: Part) {
        self.0.store(part.word(), Relaxed);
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
    }

    #[test]
    fn small_parts_send_fewer_waves_and_not_smaller_ones() {
        let at = |wave: f32| Part { wave, ..Part::WHOLE }.waves(4096, 1024);
        assert_eq!([at(1.0), at(0.5), at(0.25)], [(4096, 1), (2048, 1), (1024, 1)]);
        assert_eq!(at(0.125), (1024, 2));
        assert_eq!(at(0.0).0, 1024);
        for k in 1..=1000 {
            let (n, every) = at(k as f32 / 1000.0);
            assert!((1024..=4096).contains(&n));
            assert!((n as f64 / every as f64 / 4096.0 - k as f64 / 1000.0).abs() < 0.001, "{k}: {n} every {every}");
        }
        // a full wave smaller than what pays goes out as it is
        assert_eq!(Part::WHOLE.waves(512, 1024), (512, 1));
    }
}

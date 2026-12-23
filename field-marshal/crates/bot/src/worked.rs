//! What a bot works out while it plays is kept (Mike, Dec 22 2026: "every time you play, you save the work"): every position a
//! solve settled on its way, not only the one on the board. Its worth where that came out, and where a turn was dropped the
//! "no better than this" that dropped it, each with the turns that show it.
//!
//! The solver's threads only hand over lists (`Saver::take`); a thread of its own, the last in the queue for the cores, makes
//! records of them and writes them to one file a game and fighter. `workadd` puts those files together after the games.
//!
//! THE KEY of a record is `Window::key` of the position over the record's ticks, as in the store: of the two fighters' keys the
//! smaller. The one it belongs to is the record's FIRST fighter; everything in the record is in the picture that key was made in
//! (`Sym`). Shots that can't matter in those ticks are not in the key, so most records are of a position "without shots".
//!
//! OTHER SHOTS. A record rests on tiles, tick by tick: those on which a shot of one fighter would matter to the way the other
//! plays. So it also holds where more is in the air. A position has a record's answer when its key is the record's after some of its
//! shots are left out, and none of those left out crosses the tiles where a shot of its owner matters (`storeplay::solver::fits`).
//! To look a position up: by its key; then with all shots left out (the store's mask); then with one of them left out.
//! It does not work the other way: a position solved with a shot in the air is worth something else without it, even if the
//! shot crosses none of the tiles (it may be what keeps a fighter off a better way).
//!
//! VICTRIS_WORKED_WHOLE=N also writes the whole position behind one in N of the keys, each time it is met, beside the file (`.whole`), for `workcheck`.

use crate::policy::Playbook;
use crate::store::VERSION as KEYS;
use crate::storeplay::solver::{lasting, Live};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use victris_engine::geom::P;
use victris_engine::{Engine, State};

const MAGIC: &[u8; 8] = b"VWORKED3";

/// What a record says.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Said {
    /// the worth to the first fighter when both choose without seeing the other's turn
    Worth = 0,
    /// the first fighter gets no more than this, whatever it does
    First = 1,
    /// the second does not
    Second = 2,
    /// the first cannot guarantee more than this when the other answers knowing its turns: for the solver, no limit on its worth
    FloorFirst = 3,
    FloorSecond = 4,
    /// what each way to move gives up, for the shot mask (`grow3 --values`): `v` the worth, `mix` up to 17 turns a fighter, the best
    /// with each move, and `given` in place of the odds; no tiles. A move that can't be made has no turn there.
    Gives = 5,
}

const ALL: [Said; 6] = [Said::Worth, Said::First, Said::Second, Said::FloorFirst, Said::FloorSecond, Said::Gives];

/// `Said::Gives`: the hp a turn gives up, in hundredths (12.00 on a bare move: that much or more), and over how many ticks fewer than
/// the record's that was worked out (0 to 3), in the 16 bits where other records have the odds.
pub fn given(hp: f64, fewer: u32) -> f32 {
    ((hp.max(0.0) * 100.0).round().min(16383.0) as u32 | fewer.min(3) << 14) as f32
}

/// What `given` was made of.
pub fn gives(v: f32) -> (f64, u32) {
    (((v as u32) & 16383) as f64 / 100.0, v as u32 >> 14)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Record {
    pub key: u128,
    pub ticks: u8,
    pub said: Said,
    pub v: f32,
    /// the turns that show it with their odds, the first fighter's first (`store::pack`, each from its own fighter's tile)
    pub mix: [Vec<(u32, f32)>; 2],
    /// where a shot of the first fighter, and of the second, would matter (`spot`, in order), each counted from the tile of the
    /// OTHER fighter, whose way they are on. A limit has only those of the one it is for.
    pub tiles: [Vec<u16>; 2],
    /// (a worth) the second fighter's key, and `Window::gist` of the position (0: it has none): what the store needs of it
    pub other: (u128, u64),
}

/// A tile at a tick in 16 bits: `k` ticks on (0: in the next one), at `p` from a fighter's tile in the picture.
pub fn spot(k: usize, p: P) -> u16 {
    ((k & 7) << 12 | ((p[0] + 32) & 63) as usize | (((p[1] + 32) & 63) as usize) << 6) as u16
}

/// What `spot` was made of.
pub fn unspot(v: u16) -> (usize, P) {
    ((v >> 12) as usize & 7, [(v & 63) as i32 - 32, (v >> 6 & 63) as i32 - 32])
}

impl Record {
    /// Key 16 (as in the store), ticks 1, said 1, number of turns 1 + 1, v 4 (f32), number of tiles 2 + 2; then the turns (4, and
    /// odds 2, of 65535), the tiles (2 each), and of a worth the other's key 16 and the gist 8. `Said::Gives` has `given` for the odds.
    /// Numbers but the key have the low byte first.
    pub fn put(&self, out: &mut Vec<u8>) {
        out.extend(self.key.to_be_bytes());
        out.extend([self.ticks, self.said as u8, self.mix[0].len() as u8, self.mix[1].len() as u8]);
        out.extend(self.v.to_le_bytes());
        self.tiles.iter().for_each(|t| out.extend((t.len() as u16).to_le_bytes()));
        for (t, p) in self.mix.iter().flatten() {
            out.extend(t.to_le_bytes());
            let p = if self.said == Said::Gives { *p as u16 } else { ((p.clamp(0.0, 1.0) * 65535.0).round() as u16).max(1) };
            out.extend(p.to_le_bytes());
        }
        self.tiles.iter().flatten().for_each(|t| out.extend(t.to_le_bytes()));
        if self.said == Said::Worth {
            out.extend(self.other.0.to_be_bytes());
            out.extend(self.other.1.to_le_bytes());
        }
    }

    /// The record at the start of `b`, and its length. None: cut off, or not one.
    pub fn get(b: &[u8]) -> Option<(Record, usize)> {
        let mut at = 0;
        let mut take = |n: usize| {
            at += n;
            b.get(at - n..at)
        };
        let two = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let key = u128::from_be_bytes(take(16)?.try_into().ok()?);
        let h: [u8; 4] = take(4)?.try_into().ok()?;
        let said = *ALL.get(h[1] as usize)?;
        let all = if said == Said::Gives { 1.0 } else { 65535.0 };
        let v = f32::from_le_bytes(take(4)?.try_into().ok()?);
        let l = [two(take(2)?) as usize, two(take(2)?) as usize];
        let mut mix: [Vec<(u32, f32)>; 2] = Default::default();
        for z in 0..2 {
            let l = take(6 * h[2 + z] as usize)?;
            mix[z] = l.chunks_exact(6).map(|c| (u32::from_le_bytes([c[0], c[1], c[2], c[3]]), two(&c[4..]) as f32 / all)).collect();
        }
        let mut tiles: [Vec<u16>; 2] = Default::default();
        for z in 0..2 {
            tiles[z] = take(2 * l[z])?.chunks_exact(2).map(two).collect();
        }
        let other = if said == Said::Worth { (u128::from_be_bytes(take(16)?.try_into().ok()?), u64::from_le_bytes(take(8)?.try_into().ok()?)) } else { (0, 0) };
        Some((Record { key, ticks: h[0], said, v, mix, tiles, other }, at))
    }

    /// Records of one name say the same of the same: one of them is enough.
    pub fn name(&self) -> Name {
        (self.key, self.said)
    }
}

pub type Name = (u128, Said);

/// The first line of a file: what its records are of.
pub fn head(e: &Engine, game: i64, me: usize) -> Vec<u8> {
    head_of(serde_json::json!({ "map": e.map.name, "game": game, "x": me, "engine": e.rules.version }))
}

/// The same with whatever else there is to say.
pub fn head_of(mut what: serde_json::Value) -> Vec<u8> {
    what["keys"] = KEYS.into();
    let what = what.to_string();
    let mut out = MAGIC.to_vec();
    out.extend((what.len() as u32).to_le_bytes());
    out.extend(what.as_bytes());
    out
}

/// A file's head and records; what is cut off at its end is left out. None: not such a file, or made with other keys.
pub fn read(b: &[u8]) -> Option<(serde_json::Value, Vec<Record>)> {
    let n = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?) as usize;
    let what: serde_json::Value = serde_json::from_slice(b.get(12..12 + n)?).ok()?;
    if &b[..8] != MAGIC || what["keys"].as_u64() != Some(KEYS as u64) {
        return None;
    }
    let (mut at, mut all) = (12 + n, Vec::new());
    while let Some((r, n)) = b.get(at..).and_then(Record::get) {
        all.push(r);
        at += n;
    }
    Some((what, all))
}

/// How much was handed over, written, and was known already in that game; bytes written; microseconds the writing took.
pub static DONE: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
/// Handed over and not yet written.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Where a game's work goes. Every solver of the game has one.
#[derive(Clone)]
pub struct Saver(Arc<Game>);

struct Game {
    e: &'static Engine,
    file: PathBuf,
    head: Vec<u8>,
}

type Work = Box<dyn FnOnce(&mut dyn FnMut(Record, &State)) + Send>;

impl Saver {
    /// As the playbook has it (`store_worked`).
    pub fn by(e: &Engine, pb: &Playbook, game: i64, me: usize) -> Option<Saver> {
        if pb.store_worked_least > 0 {
            Live::keep_from(pb.store_worked_least);
        }
        (!pb.store_worked.is_empty()).then(|| Saver::of(lasting(e), &pb.store_worked, game, me)).flatten()
    }

    /// For the game `game` of fighter `me`, in the folder `to`; none when that is empty.
    pub fn of(e: &'static Engine, to: &str, game: i64, me: usize) -> Option<Saver> {
        static OPEN: Mutex<Vec<(String, i64, usize, Saver)>> = Mutex::new(Vec::new());
        if to.is_empty() {
            return None;
        }
        let mut open = OPEN.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(g) = open.iter().find(|g| g.0 == to && (g.1, g.2) == (game, me) && std::ptr::eq(g.3 .0.e, e)) {
            return Some(g.3.clone());
        }
        // (the same game may be played again, by the same process too)
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let name = format!("{}-{game}-{me}-{at}-{}.work", e.map.name, NEXT.fetch_add(1, Relaxed));
        let _ = std::fs::create_dir_all(to);
        let s = Saver(Arc::new(Game { e, file: Path::new(to).join(name), head: head(e, game, me) }));
        if open.len() >= 32 {
            open.remove(0);
        }
        open.push((to.to_string(), game, me, s.clone()));
        Some(s)
    }

    /// Takes over `n` things settled, to be written when nothing else is to be done.
    pub fn take(&self, n: usize, work: Work) {
        static TO: OnceLock<Mutex<Sender<(Saver, Work)>>> = OnceLock::new();
        DONE[0].fetch_add(n as u64, Relaxed);
        WAITING.fetch_add(1, Relaxed);
        let to = TO.get_or_init(|| {
            let (to, from) = channel::<(Saver, Work)>();
            std::thread::spawn(move || {
                last_in_line();
                let mut games: Vec<(PathBuf, Option<std::fs::File>, HashMap<Name, f32>)> = Vec::new();
                for (s, work) in from {
                    write(&s.0, work, &mut games);
                    WAITING.fetch_sub(1, Relaxed);
                }
            });
            Mutex::new(to)
        });
        let _ = to.lock().unwrap_or_else(|p| p.into_inner()).send((self.clone(), work));
    }
}

/// Waits until all that was handed over is written: at the end of a program that played.
pub fn finish() {
    while WAITING.load(Relaxed) > 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Games written to at a time: what each has written is remembered, so that nothing goes in twice.
const GAMES: usize = 4;

fn write(g: &Game, work: Work, games: &mut Vec<(PathBuf, Option<std::fs::File>, HashMap<Name, f32>)>) {
    let from = std::time::Instant::now();
    let i = games.iter().position(|o| o.0 == g.file).unwrap_or_else(|| {
        if games.len() >= GAMES {
            games.remove(0);
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&g.file).ok();
        if let Some(f) = f.as_mut().filter(|f| f.metadata().is_ok_and(|m| m.len() == 0)) {
            let _ = f.write_all(&g.head);
        }
        games.push((g.file.clone(), f, HashMap::new()));
        games.len() - 1
    });
    let (_, file, known) = &mut games[i];
    let mut out = Vec::new();
    let (mut new, mut old) = (0, 0);
    static WHOLE: OnceLock<u64> = OnceLock::new();
    let whole = *WHOLE.get_or_init(|| std::env::var("VICTRIS_WORKED_WHOLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
    let mut lines = String::new();
    work(&mut |r, s| {
        let was = known.entry(r.name()).or_insert(f32::INFINITY);
        // (a limit may be shown again, lower)
        if *was == f32::INFINITY || r.said != Said::Worth && r.v < *was {
            *was = r.v;
            r.put(&mut out);
            new += 1;
        } else {
            old += 1;
        }
        // (by the key, so that all the positions one record is for are there; the deeper ones are few)
        if whole > 0 && (r.key >> 64) as u64 % (whole / 8u64.pow(r.ticks.saturating_sub(2) as u32).min(whole)).max(1) == 0 {
            let mut one = Vec::new();
            r.put(&mut one);
            let hex: String = one.iter().map(|b| format!("{b:02x}")).collect();
            lines += &serde_json::json!({ "map": g.e.map.name, "state": crate::situation::to_json(g.e, s), "record": hex }).to_string();
            lines.push('\n');
        }
    });
    if let Some(f) = file {
        let _: io::Result<()> = f.write_all(&out);
    }
    if !lines.is_empty() {
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(g.file.with_extension("whole")).and_then(|mut f| f.write_all(lines.as_bytes()));
    }
    for (d, n) in DONE[1..].iter().zip([new, old, out.len() as u64, from.elapsed().as_micros() as u64]) {
        d.fetch_add(n, Relaxed);
    }
}

/// Puts the calling thread behind all others: on a Mac on the slow cores.
fn last_in_line() {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        // QOS_CLASS_BACKGROUND
        unsafe { pthread_set_qos_class_self_np(0x09, 0) };
    }
    #[cfg(target_os = "linux")]
    {
        extern "C" {
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        }
        // (0, 0: this thread alone)
        unsafe { setpriority(0, 0, 19) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_comes_back_as_it_was() {
        let r = Record {
            key: 0x1234_5678_9ABC_DEF0_0FED_CBA9_8765_4321,
            ticks: 5,
            said: Said::Second,
            v: -12.5,
            mix: [vec![], vec![(0x0ABC_DEF1, 1.0)]],
            tiles: [vec![spot(0, [-20, 20]), spot(6, [3, -1])], vec![]],
            other: (0, 0),
        };
        let w = Record { said: Said::Worth, other: (77, 88), ..r.clone() };
        // (what a move gives up, to the hundredth, and the ticks)
        let g = Record { said: Said::Gives, tiles: Default::default(), mix: [vec![(9, given(0.0, 0)), (10, given(3.27, 2))], vec![(11, given(12.0, 3))]], ..r.clone() };
        let mut b = Vec::new();
        g.put(&mut b);
        assert_eq!(Record::get(&b), Some((g.clone(), b.len())));
        assert_eq!([g.mix[0][1].1, g.mix[1][0].1].map(gives), [(3.27, 2), (12.0, 3)]);
        let mut b = head(&Engine::shipped("columns-21"), -5, 1);
        w.put(&mut b);
        r.put(&mut b);
        let whole = b.len();
        assert_eq!(read(&b).unwrap().1, vec![w.clone(), r]);
        // a file cut off in the middle of a record keeps the ones before
        assert_eq!(read(&b[..whole - 1]).unwrap().1, vec![w]);
        for k in 0..8 {
            for p in [[-20, 20], [0, 0], [31, -32]] {
                assert_eq!(unspot(spot(k, p)), (k, p));
            }
        }
    }
}

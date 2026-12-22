//! The store of solved positions: a fingerprint of a position pointing to its answer.
//!
//! The fingerprint is `Window::key`: what can still change the next `d` ticks, seen from the
//! fighter that is to move. It comes with the picture it was made in (`Sym`: the map mirrored
//! or turned about the fighter), and the answer's turns are kept in that picture (`pack` /
//! `unpack`), so one record serves the position wherever and whichever way round it comes.
//!
//! On disk: records sorted by fingerprint in a few files (`PATH`, `PATH.r1`, ...), read a
//! block at a time, never loaded whole; `PATH.log` holds new records in arrival order until
//! `flush` writes them as a sorted file of their own. A record is
//! `RECORD` bytes: fingerprint, ticks solved, worth (f32, so that worths read back can be
//! built on without rounding), and `MOVES` turns with their odds. Nearly
//! every answer is one turn; an answer of more than `MOVES` turns goes on in further records
//! under the fingerprint plus 1, plus 2, ... (up to `PARTS` records).
//!
//! An answer can also say which other turns are exactly as good (`Answer::sure`): they are kept
//! as turns with no odds, after the mix. Files made before that was known read as "not known".

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use victris_engine::geom::{DIR_VEC, P};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, ShoutIn, TargetIn};

/// Turns in one record, and the most records one answer takes.
pub const MOVES: usize = 2;
pub const PARTS: usize = 8;
pub const RECORD: usize = 36;
const MAGIC: &[u8; 8] = b"VSTORE01";
/// Changes whenever `Window::key` does, so an old file is never read with a new fingerprint.
pub const VERSION: u32 = 11;

/// A mirror or turn of the map about a fighter: the picture's x is `0 * x + 1 * y`, its y is
/// `2 * x + 3 * y`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sym(pub [i32; 4]);
/// As it is, mirrored, turned.
pub const SYMS: [Sym; 8] = [Sym([1, 0, 0, 1]), Sym([-1, 0, 0, 1]), Sym([1, 0, 0, -1]), Sym([-1, 0, 0, -1]), Sym([0, 1, 1, 0]), Sym([0, -1, 1, 0]), Sym([0, 1, -1, 0]), Sym([0, -1, -1, 0])];

impl Sym {
    #[inline]
    pub fn v(&self, p: P) -> P {
        let m = &self.0;
        [m[0] * p[0] + m[1] * p[1], m[2] * p[0] + m[3] * p[1]]
    }
    /// A number of its own for each.
    pub fn id(&self) -> u8 {
        self.0.iter().fold(0, |a, v| a * 3 + (v + 1) as u8)
    }
    /// From the picture back to the map.
    pub fn back(&self) -> Sym {
        let m = &self.0;
        Sym([m[0], m[2], m[1], m[3]])
    }
    pub fn dir(&self, d: u8) -> u8 {
        let w = self.v(DIR_VEC[d as usize]);
        DIR_VEC.iter().position(|q| *q == w).unwrap_or(d as usize) as u8
    }
}

/// A turn of the fighter standing at `o`, in the picture, in 28 bits. `None` for a
/// turn a search never builds (malformed, or with a shout).
pub fn pack(t: &RawTurn, o: P, sym: Sym) -> Option<u32> {
    let dir = |d: DirIn| match d {
        DirIn::None => Some(8u32),
        DirIn::Dir(i) => Some(sym.dir(i) as u32),
        DirIn::Bad => None,
    };
    if t.shout != ShoutIn::None {
        return None;
    }
    let (a, flag, dx, dy) = match t.attack {
        AttackIn::None => (0u32, 0u32, 0i32, 0i32),
        AttackIn::Named { attack, target: TargetIn::Missing } => (attack as u32 + 1, 0, 0, 0),
        AttackIn::Named { attack, target: TargetIn::Tile(p) } => {
            let r = sym.v([p[0] - o[0], p[1] - o[1]]);
            (attack as u32 + 1, 1, r[0], r[1])
        }
        _ => return None,
    };
    if a > 7 || dx.abs() > 127 || dy.abs() > 127 {
        return None;
    }
    Some(dir(t.mv)? | dir(t.dash)? << 4 | a << 8 | flag << 11 | ((dx as i8 as u8) as u32) << 12 | ((dy as i8 as u8) as u32) << 20)
}

/// The turn `pack` made, for the fighter standing at `o` under the mirror `sym`.
pub fn unpack(w: u32, o: P, sym: Sym) -> RawTurn {
    let sym = sym.back();
    let dir = |v: u32| if v >= 8 { DirIn::None } else { DirIn::Dir(sym.dir(v as u8)) };
    let a = (w >> 8) & 7;
    let attack = if a == 0 {
        AttackIn::None
    } else if (w >> 11) & 1 == 0 {
        AttackIn::Named { attack: (a - 1) as u8, target: TargetIn::Missing }
    } else {
        let r = sym.v([((w >> 12) & 0xFF) as u8 as i8 as i32, ((w >> 20) & 0xFF) as u8 as i8 as i32]);
        AttackIn::Named { attack: (a - 1) as u8, target: TargetIn::Tile([o[0] + r[0], o[1] + r[1]]) }
    };
    RawTurn { mv: dir(w & 15), dash: dir((w >> 4) & 15), attack, shout: ShoutIn::None }
}

/// Which turns make sure of a position's worth by themselves, whatever the other does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sure {
    /// nobody asked
    #[default]
    Unknown,
    /// those kept with no odds (none: only the mix is right)
    Listed,
    /// every one: nothing is at stake in these ticks
    All,
}

/// What the store holds for a position: the ticks it was solved for, what the position is
/// worth over them (hp lead gained), and the turns to play with their odds.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub depth: u8,
    pub worth: f32,
    /// packed turns (mirrored frame) and their odds, largest first
    pub moves: Vec<(u32, f32)>,
    /// the solved mix had more turns than an answer holds; the smallest were dropped
    pub cut: bool,
    /// what is known of turns as good as the mix (the listed ones come last in `moves`, odds 0)
    pub sure: Sure,
    /// solved with a kill counted as winning (else hp alone counted: no answer where one can die)
    pub kill: bool,
}

impl Answer {
    /// From a solved mix of turns for the fighter standing at `o`.
    pub fn of(depth: u32, worth: f64, mix: &[(RawTurn, f32)], o: P, sym: Sym) -> Option<Answer> {
        let mut moves: Vec<(u32, f32)> = Vec::new();
        for (t, p) in mix {
            moves.push((pack(t, o, sym)?, *p));
        }
        if moves.is_empty() {
            return None;
        }
        moves.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let cut = moves.len() > MOVES * PARTS;
        moves.truncate(MOVES * PARTS);
        let total: f32 = moves.iter().map(|m| m.1).sum();
        for m in moves.iter_mut() {
            m.1 /= total;
        }
        Some(Answer { depth: depth.min(255) as u8, worth: worth as f32, moves, cut, sure: Sure::Unknown, kill: false })
    }

    /// Adds which turns are as good as the mix: `None` for every turn.
    pub fn with_sure(mut self, sure: Option<&[RawTurn]>, o: P, sym: Sym) -> Answer {
        self.sure = if sure.is_none() { Sure::All } else { Sure::Listed };
        self.moves.retain(|m| m.1 > 0.0);
        let mut more: Vec<(u32, f32)> = sure.unwrap_or_default().iter().filter_map(|t| pack(t, o, sym)).map(|w| (w, 0.0)).collect();
        more.dedup();
        self.moves.extend(more);
        self
    }

    /// The turns listed as good as the mix (`Sure::Listed`).
    pub fn equals(&self, o: P, sym: Sym) -> Vec<RawTurn> {
        self.moves.iter().filter(|m| m.1 <= 0.0).map(|m| unpack(m.0, o, sym)).collect()
    }

    /// The turns to play at this position (fighter at `o`, mirror from `pattern`).
    pub fn mix(&self, o: P, sym: Sym) -> Vec<(RawTurn, f32)> {
        self.moves.iter().filter(|m| m.1 > 0.0).map(|m| (unpack(m.0, o, sym), m.1)).collect()
    }

    /// The answer's records: the first under `key`, the rest under the keys after it.
    fn records(&self, key: u128) -> Vec<(u128, [u8; RECORD])> {
        let parts = self.moves.len().div_ceil(MOVES).max(1);
        let mut all = Vec::with_capacity(parts);
        for j in 0..parts {
            let k = key.wrapping_add(j as u128);
            let mut out = [0u8; RECORD];
            let here = &self.moves[(j * MOVES).min(self.moves.len())..((j + 1) * MOVES).min(self.moves.len())];
            out[..16].copy_from_slice(&k.to_be_bytes());
            out[16] = self.depth;
            out[17] = here.len() as u8 | if j + 1 < parts { 0x80 } else { 0 } | if self.cut { 0x40 } else { 0 };
            out[18] = self.sure as u8;
            out[19] = self.kill as u8;
            out[20..24].copy_from_slice(&self.worth.to_le_bytes());
            for (i, (t, p)) in here.iter().enumerate() {
                let at = 24 + i * 6;
                out[at..at + 4].copy_from_slice(&t.to_le_bytes());
                out[at + 4..at + 6].copy_from_slice(&(if *p > 0.0 { ((p.min(1.0) * 65535.0).round() as u16).max(1) } else { 0 }).to_le_bytes());
            }
            all.push((k, out));
        }
        all
    }

    /// One record's part of an answer, and whether more records follow.
    pub fn read(rec: &[u8]) -> (Answer, bool) {
        let n = (rec[17] & 0x3F) as usize;
        let mut moves = Vec::with_capacity(n);
        for i in 0..n.min(MOVES) {
            let at = 24 + i * 6;
            moves.push((u32::from_le_bytes(rec[at..at + 4].try_into().unwrap()), u16::from_le_bytes(rec[at + 4..at + 6].try_into().unwrap()) as f32 / 65535.0));
        }
        (Answer { depth: rec[16], worth: f32::from_le_bytes(rec[20..24].try_into().unwrap()), moves, cut: rec[17] & 0x40 != 0, sure: [Sure::Unknown, Sure::Listed, Sure::All][rec[18].min(2) as usize], kill: rec[19] == 1 }, rec[17] & 0x80 != 0)
    }
}

fn header() -> [u8; 16] {
    let mut h = [0u8; 16];
    h[..8].copy_from_slice(MAGIC);
    h[8..12].copy_from_slice(&(RECORD as u32).to_le_bytes());
    h[12..16].copy_from_slice(&VERSION.to_le_bytes());
    h
}

fn bad(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a store of this version", path.display()))
}

/// The whole of a small file of records (the log), without its header.
fn load(path: &Path) -> io::Result<Vec<u8>> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut all = Vec::new();
    f.read_to_end(&mut all)?;
    if all.len() < 16 || all[..16] != header() {
        return Err(bad(path));
    }
    all.drain(..16);
    // a record cut short by a crash is dropped
    all.truncate(all.len() / RECORD * RECORD);
    Ok(all)
}

/// Records between two entries of the in-memory index: a lookup reads one such block.
const STRIDE: usize = 256;
/// A sorted file is merged with the one after it once it is no more than this many times its
/// size, so the files' sizes grow at least fourfold from the newest to the oldest: there are
/// few of them, and a record is rewritten only a few times however large the store grows.
const GROW: usize = 3;

/// One sorted file of records. It stays on disk; memory holds every `STRIDE`-th fingerprint, so
/// a lookup reads one block. (Whole fingerprints: the records of one answer differ only in the
/// last bytes, and one with many equal turns fills several blocks.)
struct Run {
    path: PathBuf,
    file: File,
    count: usize,
    index: Vec<u128>,
}

impl Run {
    fn attach(path: &Path) -> io::Result<Option<Run>> {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let len = file.metadata()?.len() as usize;
        let mut h = [0u8; 16];
        if len < 16 || file.read_at(&mut h, 0)? != 16 || h != header() {
            return Err(bad(path));
        }
        let count = (len - 16) / RECORD;
        let mut index = Vec::with_capacity(count / STRIDE + 1);
        let mut k = [0u8; 16];
        for i in (0..count).step_by(STRIDE) {
            file.read_exact_at(&mut k, (16 + i * RECORD) as u64)?;
            index.push(u128::from_be_bytes(k));
        }
        Ok(Some(Run { path: path.to_path_buf(), file, count, index }))
    }

    /// The record with this fingerprint in block `b`.
    fn in_block(&self, b: usize, want: &[u8; 16]) -> io::Result<Option<[u8; RECORD]>> {
        let first = b * STRIDE;
        let n = STRIDE.min(self.count - first);
        let mut buf = [0u8; STRIDE * RECORD];
        self.file.read_exact_at(&mut buf[..n * RECORD], (16 + first * RECORD) as u64)?;
        let (mut lo, mut hi) = (0usize, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match buf[mid * RECORD..mid * RECORD + 16].cmp(&want[..]) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(Some(buf[mid * RECORD..(mid + 1) * RECORD].try_into().unwrap())),
            }
        }
        Ok(None)
    }

    fn find(&self, want: &[u8; 16]) -> Option<[u8; RECORD]> {
        if self.count == 0 {
            return None;
        }
        // the last block whose first fingerprint does not come after this one
        let b = self.index.partition_point(|k| *k <= u128::from_be_bytes(*want)).checked_sub(1)?;
        // a read that fails is a miss: the situation is then solved, never answered wrongly
        self.in_block(b, want).ok().flatten()
    }

    /// Its records in order, read from the start.
    fn records(&self) -> io::Result<Feed> {
        let mut f = File::open(&self.path)?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h)?;
        Ok(Feed { from: io::BufReader::with_capacity(1 << 20, f), left: self.count })
    }
}

struct Feed {
    from: io::BufReader<File>,
    left: usize,
}

impl Feed {
    fn next(&mut self) -> io::Result<Option<[u8; RECORD]>> {
        if self.left == 0 {
            return Ok(None);
        }
        let mut rec = [0u8; RECORD];
        self.from.read_exact(&mut rec)?;
        self.left -= 1;
        Ok(Some(rec))
    }
}

/// Writes the records of `runs` and `add` (sorted), in order, as one sorted file at `to`
/// (written beside it, then moved into place). A fingerprint held twice is written once.
fn write_sorted(runs: &[&Run], add: &[&[u8; RECORD]], to: &Path) -> io::Result<()> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut out = io::BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    out.write_all(&header())?;
    let mut feeds = Vec::new();
    let mut heads: Vec<Option<[u8; RECORD]>> = Vec::new();
    for r in runs {
        let mut f = r.records()?;
        heads.push(f.next()?);
        feeds.push(f);
    }
    let mut at = 0usize;
    let mut last: Option<[u8; 16]> = None;
    loop {
        // the least fingerprint among the files' next records and the next new record
        let mut best: Option<(usize, [u8; 16])> = None;
        for (i, h) in heads.iter().enumerate() {
            if let Some(h) = h {
                let k: [u8; 16] = h[..16].try_into().unwrap();
                if best.map(|b| k < b.1).unwrap_or(true) {
                    best = Some((i, k));
                }
            }
        }
        if let Some(r) = add.get(at) {
            let k: [u8; 16] = r[..16].try_into().unwrap();
            if best.map(|b| k < b.1).unwrap_or(true) {
                best = Some((usize::MAX, k));
            }
        }
        let Some((i, k)) = best else { break };
        let rec = if i == usize::MAX {
            at += 1;
            *add[at - 1]
        } else {
            let rec = heads[i].take().unwrap();
            heads[i] = feeds[i].next()?;
            rec
        };
        if last != Some(k) {
            out.write_all(&rec)?;
            last = Some(k);
        }
    }
    let f = out.into_inner().map_err(|e| e.into_error())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, to)
}

/// The store. Its records are in a few sorted files that stay on disk (PATH, then PATH.r1,
/// PATH.r2 ..., each newer and smaller than the one before), so it can be far larger than
/// memory. New records wait in memory and in the log (PATH.log) until `flush` writes them as
/// a sorted file of their own, which `put` does by itself once `merge_at` of them have
/// gathered; a file that has grown close to the size of the one before it is merged with it.
pub struct Store {
    path: PathBuf,
    /// oldest first
    runs: Vec<Run>,
    /// the number of the next sorted file
    seq: u64,
    /// records added since the last flush
    new: HashMap<u128, [u8; RECORD]>,
    log: Option<File>,
    /// records for the log not written to it yet (see `gather`)
    held: Vec<u8>,
    /// `add` leaves the log to `log_out`, so that many records go into it in one write
    pub gather: bool,
    /// `put` flushes once this many new records wait (0: only when `flush` or `merge` is called)
    pub merge_at: usize,
    /// `put` adds nothing once the store holds this many records (0: no limit)
    pub cap: usize,
}

impl Store {
    fn beside(path: &Path, tail: &str) -> PathBuf {
        let mut p = path.as_os_str().to_owned();
        p.push(tail);
        PathBuf::from(p)
    }

    fn log_path(path: &Path) -> PathBuf {
        Store::beside(path, ".log")
    }

    /// Opens the store at `path` (made on the first `put` when there is none yet).
    pub fn open(path: &Path) -> io::Result<Store> {
        let mut runs: Vec<Run> = Run::attach(path)?.into_iter().collect();
        // the newer sorted files, by their numbers
        let mut later: Vec<u64> = Vec::new();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(num) = n.strip_prefix(&format!("{name}.r")).and_then(|t| t.parse::<u64>().ok()) {
                    later.push(num);
                }
            }
        }
        later.sort_unstable();
        for n in &later {
            runs.extend(Run::attach(&Store::beside(path, &format!(".r{n}")))?);
        }
        let mut new = HashMap::new();
        for rec in load(&Store::log_path(path))?.chunks_exact(RECORD) {
            let key = u128::from_be_bytes(rec[..16].try_into().unwrap());
            new.entry(key).or_insert_with(|| rec.try_into().unwrap());
        }
        Ok(Store { path: path.to_path_buf(), runs, seq: later.last().map(|n| n + 1).unwrap_or(1), new, log: None, held: Vec::new(), gather: false, merge_at: 0, cap: 0 })
    }

    /// A whole store of answers given in the order of their fingerprints, as one sorted file.
    pub fn write_all<'a>(path: &Path, answers: impl Iterator<Item = (u128, &'a Answer)>) -> io::Result<()> {
        let mut out = io::BufWriter::with_capacity(1 << 20, File::create(path)?);
        out.write_all(&header())?;
        // (the further records of an answer come right after its first)
        let mut last: Option<u128> = None;
        for (k, a) in answers {
            for (k, rec) in a.records(k) {
                if last.is_some_and(|l| l >= k) {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("two answers under {k:032x}")));
                }
                last = Some(k);
                out.write_all(&rec)?;
            }
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_all()
    }

    /// Records held (an answer of more than `MOVES` turns is several).
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| r.count).sum::<usize>() + self.new.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Records waiting in memory for the next flush.
    pub fn waiting(&self) -> usize {
        self.new.len()
    }

    /// Sorted files on disk.
    pub fn files(&self) -> usize {
        self.runs.len()
    }

    /// The store has reached its limit.
    pub fn full(&self) -> bool {
        self.cap > 0 && self.len() >= self.cap
    }

    fn find(&self, key: u128) -> Option<[u8; RECORD]> {
        if let Some(r) = self.new.get(&key) {
            return Some(*r);
        }
        let want = key.to_be_bytes();
        self.runs.iter().rev().find_map(|r| r.find(&want))
    }

    /// Where its answers are, for lookups that are nearly all misses. Reads all of the files, so
    /// that they are in the computer's memory (its page cache) when the first lookup comes.
    pub fn table(&self) -> io::Result<Table> {
        let mut at: Vec<(u128, u32)> = Vec::new();
        for r in &self.runs {
            let mut buf = vec![0u8; (1 << 20) / RECORD * RECORD];
            let mut more = false;
            let mut i = 0;
            while i < r.count {
                let n = (buf.len() / RECORD).min(r.count - i);
                r.file.read_exact_at(&mut buf[..n * RECORD], (16 + i * RECORD) as u64)?;
                for (j, rec) in buf[..n * RECORD].chunks_exact(RECORD).enumerate() {
                    // (the further records of an answer come right after its first)
                    if !more {
                        at.push((u128::from_be_bytes(rec[..16].try_into().unwrap()), (i + j) as u32));
                    }
                    more = rec[17] & 0x80 != 0;
                }
                i += n;
            }
        }
        at.extend(self.new.keys().map(|k| (*k, 0)));
        Ok(Table::of(&at, self.runs.len() == 1 && self.new.is_empty()))
    }

    /// `get` for a fingerprint that `table` says may be there.
    pub fn get_at(&self, table: &Table, key: u128) -> Option<Answer> {
        if !table.whole {
            return self.get(key);
        }
        let (run, want) = (&self.runs[0], key.to_be_bytes());
        let mut buf = [0u8; 8 * RECORD];
        for i in table.places(key) {
            let mut i = i as usize;
            let n = (run.count - i).min(8);
            // a read that fails is a miss: the situation is then solved, never answered wrongly
            run.file.read_exact_at(&mut buf[..n * RECORD], (16 + i * RECORD) as u64).ok()?;
            if buf[..16] != want {
                continue;
            }
            let (mut a, mut more) = Answer::read(&buf[..RECORD]);
            let mut long = Vec::new();
            let mut part = &buf[RECORD..n * RECORD];
            let mut j = 1u128;
            i += n;
            while more {
                if part.is_empty() {
                    let n = (run.count - i).min(256);
                    long.resize(n * RECORD, 0);
                    if n == 0 || run.file.read_exact_at(&mut long, (16 + i * RECORD) as u64).is_err() {
                        a.cut = true;
                        break;
                    }
                    i += n;
                    part = &long;
                }
                let (rec, rest) = part.split_at(RECORD);
                if rec[..16] != key.wrapping_add(j).to_be_bytes() {
                    a.cut = true;
                    break;
                }
                let (next, m) = Answer::read(rec);
                a.moves.extend(next.moves);
                more = m;
                part = rest;
                j += 1;
            }
            return Some(a);
        }
        None
    }

    /// Whether this fingerprint has an answer.
    pub fn has(&self, key: u128) -> bool {
        self.find(key).is_some()
    }

    pub fn get(&self, key: u128) -> Option<Answer> {
        let (mut a, mut more) = Answer::read(&self.find(key)?);
        let mut j = 1u128;
        while more {
            match self.find(key.wrapping_add(j)) {
                Some(r) => {
                    let (next, m) = Answer::read(&r);
                    a.moves.extend(next.moves);
                    more = m;
                }
                None => {
                    a.cut = true;
                    more = false;
                }
            }
            j += 1;
        }
        Some(a)
    }

    /// Adds an answer unless the fingerprint already has one (or the store is at its limit).
    /// `true` when it was added.
    pub fn put(&mut self, key: u128, a: &Answer) -> io::Result<bool> {
        if self.find(key).is_some() {
            return Ok(false);
        }
        self.add(key, a)
    }

    /// `put` for a fingerprint the caller has just seen is not in the store (`has`): only the
    /// records waiting in memory are looked at again, not the files.
    pub fn add(&mut self, key: u128, a: &Answer) -> io::Result<bool> {
        if self.full() || self.new.contains_key(&key) {
            return Ok(false);
        }
        if self.log.is_none() {
            let lp = Store::log_path(&self.path);
            let fresh = !lp.exists();
            let mut f = OpenOptions::new().create(true).append(true).open(&lp)?;
            if fresh {
                f.write_all(&header())?;
            }
            self.log = Some(f);
        }
        for (k, rec) in a.records(key) {
            self.held.extend_from_slice(&rec);
            self.new.insert(k, rec);
        }
        if !self.gather {
            self.log_out()?;
        }
        if self.merge_at > 0 && self.new.len() >= self.merge_at {
            self.flush()?;
        }
        Ok(true)
    }

    /// Writes the records `add` has gathered to the log.
    pub fn log_out(&mut self) -> io::Result<()> {
        if let (false, Some(f)) = (self.held.is_empty(), self.log.as_mut()) {
            f.write_all(&self.held)?;
        }
        self.held.clear();
        Ok(())
    }

    fn forget_new(&mut self) -> io::Result<()> {
        self.held.clear();
        self.log = None;
        let lp = Store::log_path(&self.path);
        if lp.exists() {
            std::fs::remove_file(&lp)?;
        }
        self.new.clear();
        self.new.shrink_to_fit();
        Ok(())
    }

    /// Writes the new records as a sorted file of their own and empties the log, then merges
    /// files that have grown close in size. Memory used: the new records only.
    pub fn flush(&mut self) -> io::Result<()> {
        if !self.new.is_empty() {
            let mut add: Vec<&[u8; RECORD]> = self.new.values().collect();
            add.sort_unstable_by(|a, b| a[..16].cmp(&b[..16]));
            let to = Store::beside(&self.path, &format!(".r{}", self.seq));
            write_sorted(&[], &add, &to)?;
            self.seq += 1;
            self.runs.extend(Run::attach(&to)?);
            self.forget_new()?;
        }
        while self.runs.len() >= 2 && self.runs[self.runs.len() - 2].count <= GROW * self.runs[self.runs.len() - 1].count {
            let n = self.runs.len();
            let to = Store::beside(&self.path, &format!(".r{}", self.seq));
            write_sorted(&[&self.runs[n - 2], &self.runs[n - 1]], &[], &to)?;
            self.seq += 1;
            for old in self.runs.drain(n - 2..) {
                std::fs::remove_file(&old.path)?;
            }
            self.runs.extend(Run::attach(&to)?);
        }
        Ok(())
    }

    /// Everything into the one sorted file at PATH (needs as much free disk as the store's
    /// own size while it runs).
    pub fn merge(&mut self) -> io::Result<()> {
        if self.new.is_empty() && self.runs.len() == 1 && self.runs[0].path == self.path {
            return Ok(());
        }
        let mut add: Vec<&[u8; RECORD]> = self.new.values().collect();
        add.sort_unstable_by(|a, b| a[..16].cmp(&b[..16]));
        let whole = Store::beside(&self.path, ".whole");
        write_sorted(&self.runs.iter().collect::<Vec<_>>(), &add, &whole)?;
        for old in self.runs.drain(..) {
            std::fs::remove_file(&old.path)?;
        }
        std::fs::rename(&whole, &self.path)?;
        self.runs.extend(Run::attach(&self.path)?);
        self.forget_new()
    }
}

/// Beside a store, PATH.gists: `Window::gist` of the positions whose answers it holds, as far as
/// they were known when they were put in (a solver's own file has only fingerprints).
pub fn gists_path(store: &Path) -> PathBuf {
    Store::beside(store, ".gists")
}

/// The numbers in the file at `path`, sorted; `None`: there is none.
pub fn gists(path: &Path) -> io::Result<Option<Vec<u64>>> {
    let all = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if all.len() < 16 || all.len() % 8 != 0 || all[..8] != *b"VGISTS01" || all[8..16] != (VERSION as u64).to_le_bytes() {
        return Err(bad(path));
    }
    Ok(Some(all[16..].chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect()))
}

/// Writes them, beside itself and then moved into place.
pub fn write_gists(path: &Path, mut all: Vec<u64>) -> io::Result<()> {
    all.sort_unstable();
    all.dedup();
    let mut out = b"VGISTS01".to_vec();
    out.extend((VERSION as u64).to_le_bytes());
    all.iter().for_each(|g| out.extend(g.to_le_bytes()));
    let new = Store::beside(path, ".new");
    std::fs::write(&new, out)?;
    std::fs::rename(&new, path)
}

/// Numbers of which it is known in a moment that they are not among these: a word by a number's
/// first bits, four bits of it by its last. True for about 1 in 100 that are not.
pub struct Bits {
    words: Vec<u64>,
    shift: u32,
}

impl Bits {
    pub fn of(all: impl ExactSizeIterator<Item = u64>) -> Bits {
        // (at least 16 bits for each)
        let n = (all.len() / 4).next_power_of_two().max(64);
        let mut b = Bits { words: vec![0; n], shift: 64 - n.trailing_zeros() };
        for h in all {
            let (w, m) = b.word(h);
            b.words[w] |= m;
        }
        b
    }

    #[inline]
    fn word(&self, h: u64) -> (usize, u64) {
        ((h >> self.shift) as usize & (self.words.len() - 1), 1 << (h & 63) | 1 << (h >> 6 & 63) | 1 << (h >> 12 & 63) | 1 << (h >> 18 & 63))
    }

    #[inline]
    pub fn may(&self, h: u64) -> bool {
        let (w, m) = self.word(h);
        self.words[w] & m == m
    }
}

/// Which fingerprints have an answer, kept in memory (`Store::table`).
pub struct Table {
    bits: Bits,
    /// part of the fingerprint << 32 | number of its record + 1; 0: free. One after another from
    /// the place the fingerprint says
    at: Vec<u64>,
    /// the numbers are those of the store's one file (else only `may` can be used)
    whole: bool,
}

impl Table {
    fn of(all: &[(u128, u32)], whole: bool) -> Table {
        let mut t = Table { bits: Bits::of(all.iter().map(|k| (k.0 >> 64) as u64)), at: vec![0; (all.len() * 2).next_power_of_two()], whole };
        for (k, i) in all {
            let mut p = *k as u64 as usize & (t.at.len() - 1);
            while t.at[p] != 0 {
                p = (p + 1) & (t.at.len() - 1);
            }
            t.at[p] = (*k as u64) & 0xFFFF_FFFF_0000_0000 | (*i as u64 + 1);
        }
        t
    }

    /// False: no answer under this fingerprint.
    #[inline]
    pub fn may(&self, key: u128) -> bool {
        self.bits.may((key >> 64) as u64)
    }

    /// The numbers of the records that can be the first under this fingerprint.
    fn places(&self, key: u128) -> impl Iterator<Item = u32> + '_ {
        let of = key as u64;
        (0..self.at.len()).map(move |i| self.at[(of as usize + i) & (self.at.len() - 1)]).take_while(|v| *v != 0).filter(move |v| (*v ^ of) >> 32 == 0).map(|v| v as u32 - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_survive_packing_under_every_mirror() {
        let o = [10, 7];
        for sym in SYMS {
            for d in 0..8u8 {
                for t in [RawTurn::step(d), RawTurn::dash(d), RawTurn::step(d).with_attack(0, [12, 3]), RawTurn::IDLE.with_burst(2), RawTurn::IDLE] {
                    let w = pack(&t, o, sym).unwrap();
                    assert_eq!(unpack(w, o, sym), t);
                }
            }
        }
    }

    #[test]
    fn a_mirrored_turn_is_the_mirror_of_the_turn() {
        // packed under one mirror and unpacked under none, a step east is a step west
        let w = pack(&RawTurn::step(2).with_attack(0, [13, 7]), [10, 7], Sym([-1, 0, 0, 1])).unwrap();
        assert_eq!(unpack(w, [10, 7], Sym([1, 0, 0, 1])), RawTurn::step(6).with_attack(0, [7, 7]));
    }

    /// An answer with more equal turns than a block of the index holds, among many others.
    #[test]
    fn a_long_answer_is_found_whole() {
        let path = std::env::temp_dir().join(format!("long-{}.store", std::process::id()));
        let long = Answer { depth: 5, worth: 0.0, moves: (0..1500u32).map(|i| (i, if i == 0 { 1.0 } else { 0.0 })).collect(), cut: false, sure: Sure::Listed, kill: false };
        let short = Answer { depth: 5, worth: 2.0, moves: vec![(7, 1.0)], cut: false, sure: Sure::Unknown, kill: true };
        let key = |i: u128| i << 116 | (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) as u128 * 77 << 20;
        let all: Vec<(u128, &Answer)> = (0..2000u128).map(|i| (key(i), if i % 700 == 300 { &long } else { &short })).collect();
        Store::write_all(&path, all.iter().copied()).unwrap();
        let s = Store::open(&path).unwrap();
        let t = s.table().unwrap();
        assert!((2000..4000u128).all(|i| s.get_at(&t, key(i)).is_none()));
        for (k, a) in &all {
            assert!(t.may(*k));
            assert_eq!(s.get_at(&t, *k).as_ref(), Some(*a), "answer {}", k >> 116);
            assert_eq!(s.get(*k).as_ref(), Some(*a), "answer {}", k >> 116);
        }
        assert!(s.get(key(5) + 1).is_none() && s.get(3).is_none() && s.get(u128::MAX).is_none());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn records_come_back_after_a_merge() {
        let dir = std::env::temp_dir().join(format!("vstore-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("s.store");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(Store::log_path(&path));
        let ans = |i: u32| Answer { depth: 3, worth: (i % 100) as f32 - 5.5, moves: vec![(i, 0.75), (i + 1, 0.25)], cut: false, sure: Sure::Unknown, kill: false };
        let key = |i: u32| (i as u128).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
        let mut s = Store::open(&path).unwrap();
        for i in 0..500 {
            assert!(s.put(key(i), &ans(i)).unwrap());
        }
        assert!(!s.put(key(7), &ans(9)).unwrap());
        drop(s);
        // from the log alone
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.len(), 500);
        s.merge().unwrap();
        for i in 500..600 {
            s.put(key(i), &ans(i)).unwrap();
        }
        drop(s);
        // from the sorted file and a new log
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.len(), 600);
        s.merge().unwrap();
        let s = Store::open(&path).unwrap();
        for i in 0..600 {
            let a = s.get(key(i)).unwrap();
            assert_eq!(a.depth, 3);
            assert!((a.worth - ((i % 100) as f32 - 5.5)).abs() < 0.006);
            assert_eq!(a.moves[0].0, i);
            assert!((a.moves[0].1 - 0.75).abs() < 1e-4);
        }
        assert!(s.get(key(601)).is_none());
        // an answer of five turns takes three records and comes back whole
        let mut s = s;
        let long = Answer { depth: 4, worth: 1.25, moves: vec![(11, 0.3), (12, 0.25), (13, 0.2), (14, 0.15), (15, 0.1)], cut: false, sure: Sure::Unknown, kill: false };
        assert!(s.put(key(700), &long).unwrap());
        assert_eq!(s.len(), 603);
        s.merge().unwrap();
        let back = Store::open(&path).unwrap().get(key(700)).unwrap();
        assert_eq!(back.moves.iter().map(|m| m.0).collect::<Vec<_>>(), vec![11, 12, 13, 14, 15]);
        assert!((back.moves[4].1 - 0.1).abs() < 1e-4 && !back.cut);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_store_that_merges_by_itself_finds_everything() {
        let dir = std::env::temp_dir().join(format!("vstore-test2-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("m.store");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(Store::log_path(&path));
        let key = |i: u32| (i as u128 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
        let ans = |i: u32| Answer { depth: 2, worth: i as f32 * 0.25, moves: (0..1 + i % 5).map(|j| (i * 8 + j, 1.0 / (1 + i % 5) as f32)).collect(), cut: false, sure: Sure::Unknown, kill: false };
        let mut s = Store::open(&path).unwrap();
        s.merge_at = 700;
        for i in 0..5000 {
            assert!(s.put(key(i), &ans(i)).unwrap());
        }
        assert!(s.waiting() < 700 + PARTS);
        // few files however many flushes there were
        assert!(s.files() >= 2 && s.files() <= 4, "{} files", s.files());
        drop(s);
        let mut s = Store::open(&path).unwrap();
        for i in 0..5000 {
            let a = s.get(key(i)).unwrap_or_else(|| panic!("record {i} lost"));
            let want = ans(i);
            assert_eq!((a.depth, a.worth, a.cut), (want.depth, want.worth, want.cut), "record {i}");
            assert_eq!(a.moves.iter().map(|m| m.0).collect::<Vec<_>>(), want.moves.iter().map(|m| m.0).collect::<Vec<_>>(), "record {i}");
            // odds are kept in 16 bits
            assert!(a.moves.iter().zip(&want.moves).all(|(x, y)| (x.1 - y.1).abs() < 1e-4), "record {i}");
            assert!(!s.put(key(i), &ans(i)).unwrap());
        }
        assert!(s.get(key(5000)).is_none());
        // at its limit nothing more goes in
        s.cap = s.len();
        assert!(s.full() && !s.put(key(6000), &ans(1)).unwrap());
        // and all of it in one file
        s.cap = 0;
        let n = s.len();
        s.merge().unwrap();
        assert_eq!((s.files(), s.len()), (1, n));
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!((s.files(), s.len()), (1, n));
        for i in (0..5000).step_by(7) {
            assert!(s.has(key(i)), "record {i} lost in the merge");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

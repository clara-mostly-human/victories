//! One solved position answers for all its relatives.
//!
//! THE RULE: more at hand never hurts, and that the other has less never hurts either. So where fighter `x` stands on the same tiles
//! with the same pads, zone and shots around it as in a solved position, and
//!   - waits no longer for its step or any of its weapons, and the other no shorter,
//!   - has the same frost in the air, or some where it had none there, and the other the same, or none where it had some,
//!   - has its power-up no shorter, and the other no longer,
//!   - lacks no less hp, and the other no more, where they cannot lose all they have (else the hp has to be the same; a pad is taken
//!     in any case, and gives the more the more is lacking),
//! `x` makes sure of at least that position's worth, with that position's turns: all of them can be made, and whatever the other can
//! still do it could do there too. The other way round the solved worth is the most `x` can get. (`Means::no_better`)
//! Checked Dec 22 2026: 909 pairs of random positions of 4 or 5 ticks, about 300 for each of frost, power-up and hp, both solved; and the
//! 288,000 answers of the store of 2 to 7 ticks against what their relatives say, a least for 95,000 and a most for 97,000 of them
//! (`familyadd --check`): no exception.
//!
//! What it does not say: where `x` has something at hand that it did not have in the solved position there can be a better turn, one
//! that uses it. Then `Relative::most` says how much better at most, where a relative on the other side is known.
//!
//! The file (`STORE.kin`, made by `familyadd`) lists what the two have at hand in the solved positions, and the worths, under the name
//! the positions have in common (`Window::family`). The answers themselves stay in the store: what they have at hand there is put into
//! the position (`Window::with`) and it is looked up.

use crate::solved::{window, Book, Found};
use crate::store::VERSION;
use crate::window::{Family, Means, Window, THINGS};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime};
use victris_engine::{Engine, State};

const MAGIC: &[u8; 8] = b"VFAMILY2";
/// Magic and version.
const HEAD: usize = 12;
/// Name, what the two have at hand (`pack`), worth.
const RECORD: usize = 16 + HAND + 4;
/// Ten waits of half a byte, frost, power-up in one byte, hp, the most that can be lost.
const HAND: usize = THINGS + 4 + 1 + 4;
/// A wait as long as this or longer is kept as this.
const LONGEST: u8 = 15;
/// Worths no farther apart than this many hp are the same.
const SAME: f32 = 0.05;
/// How many relatives are looked up in the store before giving up.
const TRIES: usize = 8;
/// Seconds between two looks at whether the file has been replaced.
const LOOK_AGAIN: u64 = 5;

/// The worths of solved positions by their family's name and what the two have at hand.
pub type Members = BTreeMap<(u128, Means), f32>;

/// The members that `s`, solved over `d` ticks with this worth for `x`, adds for the two fighters.
pub fn members(win: &Window, s: &State, x: usize, d: u32, worth: f32) -> Vec<((u128, Means), f32)> {
    [(x, worth), (1 - x, -worth)].into_iter().filter_map(|(x, v)| Some((family(win, s, x, d).map(|(f, m)| (f.name, m))?, v))).collect()
}

/// `Window::family` as the file can hold it.
fn family(win: &Window, s: &State, x: usize, d: u32) -> Option<(Family, Means)> {
    let (f, mut m) = win.family(s, x, d)?;
    m.waits.iter_mut().flatten().chain(&mut m.power).for_each(|w| *w = (*w).min(LONGEST));
    Some((f, m))
}

fn pack(m: &Means) -> [u8; HAND] {
    let w: [u8; 2 * THINGS] = std::array::from_fn(|i| m.waits[i / THINGS][i % THINGS]);
    let mut b = [0; HAND];
    (0..THINGS).for_each(|i| b[i] = w[2 * i] << 4 | w[2 * i + 1]);
    b[THINGS..THINGS + 2].copy_from_slice(&m.frost[0].to_le_bytes());
    b[THINGS + 2..THINGS + 4].copy_from_slice(&m.frost[1].to_le_bytes());
    b[THINGS + 4] = m.power[0] << 4 | m.power[1];
    b[THINGS + 5..THINGS + 7].copy_from_slice(&m.hp);
    b[THINGS + 7..].copy_from_slice(&m.most);
    b
}

fn unpack(b: &[u8]) -> Means {
    let w = |i: usize| if i % 2 == 0 { b[i / 2] >> 4 } else { b[i / 2] & 15 };
    let two = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    Means {
        waits: [0, 1].map(|k| std::array::from_fn(|i| w(k * THINGS + i))),
        frost: [two(THINGS), two(THINGS + 2)],
        power: [b[THINGS + 4] >> 4, b[THINGS + 4] & 15],
        hp: [b[THINGS + 5], b[THINGS + 6]],
        most: [b[THINGS + 7], b[THINGS + 8]],
    }
}

pub fn write(path: &Path, all: &Members) -> std::io::Result<()> {
    let mut b = Vec::with_capacity(HEAD + RECORD * all.len());
    b.extend(MAGIC);
    b.extend(VERSION.to_le_bytes());
    for ((name, m), v) in all {
        b.extend(name.to_be_bytes());
        b.extend(pack(m));
        b.extend(v.to_le_bytes());
    }
    std::fs::write(path, b)
}

pub fn read(path: &Path) -> std::io::Result<Members> {
    let o = load(path)?;
    Ok((0..o.names.len()).map(|i| ((o.names[i], o.members[i].0), o.members[i].1)).collect())
}

type Mark = Option<(SystemTime, u64)>;

fn mark(path: &Path) -> Mark {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

struct Open {
    /// sorted, one for each member
    names: Vec<u128>,
    members: Vec<(Means, f32)>,
    of: Mark,
}

fn load(path: &Path) -> std::io::Result<Open> {
    let of = mark(path);
    let b = std::fs::read(path)?;
    if b.len() < HEAD || &b[..8] != MAGIC || b[8..HEAD] != VERSION.to_le_bytes() || (b.len() - HEAD) % RECORD != 0 {
        return Err(std::io::Error::other(format!("{}: not a family file of version {VERSION}", path.display())));
    }
    let (mut names, mut members) = (Vec::new(), Vec::new());
    for r in b[HEAD..].chunks_exact(RECORD) {
        names.push(u128::from_be_bytes(r[..16].try_into().unwrap()));
        members.push((unpack(&r[16..16 + HAND]), f32::from_le_bytes(r[16 + HAND..].try_into().unwrap())));
    }
    Ok(Open { names, members, of })
}

/// A solved position whose answer holds in the one asked about.
#[derive(Clone, Debug)]
pub struct Relative {
    /// the position asked about with what the two have at hand in the solved one: what can be done there can be done here
    pub state: State,
    /// its answer; `found.worth` is the least the fighter gets
    pub found: Found,
    /// the fighter itself has more at hand than there (as far as that can matter in the ticks solved): there can be a better turn
    /// that uses it. Otherwise only the other has less.
    pub ours: bool,
    /// the most the fighter can get, where a relative says so
    pub most: Option<f32>,
}

impl Relative {
    /// Its turns are exactly as good as the best here.
    pub fn settled(&self) -> bool {
        self.most.is_some_and(|m| m - self.found.worth <= SAME)
    }
}

/// The family file, open for any number of threads. One that takes its place is taken up within seconds.
pub struct FamilyBook {
    path: PathBuf,
    open: Arc<RwLock<Arc<Open>>>,
    start: Instant,
    looked: AtomicU64,
}

impl FamilyBook {
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<FamilyBook> {
        let path = path.as_ref().to_path_buf();
        Ok(FamilyBook { open: Arc::new(RwLock::new(Arc::new(load(&path)?))), path, start: Instant::now(), looked: AtomicU64::new(0) })
    }

    /// Solved positions in the file, each counted for both fighters.
    pub fn len(&self) -> usize {
        self.open.read().unwrap_or_else(|p| p.into_inner()).names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn look_again(&self) {
        let (now, last) = (self.start.elapsed().as_secs(), self.looked.load(Relaxed));
        if now < last + LOOK_AGAIN || self.looked.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
            return;
        }
        let of = mark(&self.path);
        if of.is_none() || of == self.open.read().unwrap_or_else(|p| p.into_inner()).of {
            return;
        }
        let (path, open) = (self.path.clone(), self.open.clone());
        std::thread::spawn(move || {
            if let Ok(new) = load(&path) {
                *open.write().unwrap_or_else(|p| p.into_inner()) = Arc::new(new);
            }
        });
    }

    /// The relatives of `s` for `x` over `d` ticks: those that say the least it gets and those that say the most, each with its
    /// worth, how much of what is at hand is as it is here, and that. The tightest first, of the same worth the one most like `s`.
    /// `itself`: also a solved position just like this one (one that is asked for by its own name first need not be told twice).
    fn relatives(&self, e: &Engine, s: &State, x: usize, d: u32, itself: bool) -> [Vec<(f32, usize, Means)>; 2] {
        let open = self.open.read().unwrap_or_else(|p| p.into_inner()).clone();
        let mut out = [Vec::new(), Vec::new()];
        let Some((Family { name, full }, here)) = family(window(e), s, x, d) else { return out };
        let first = open.names.partition_point(|n| *n < name);
        for (_, (m, v)) in open.names[first..].iter().zip(&open.members[first..]).take_while(|m| *m.0 == name) {
            if !itself && *m == here {
                continue;
            }
            if m.no_better(&here, &full) {
                out[0].push((*v, m.alike(&here), *m));
            }
            if here.no_better(m, &full) {
                out[1].push((*v, m.alike(&here), *m));
            }
        }
        out[0].sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        out[1].sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        out
    }

    /// The least and the most that the relatives of `s` say `x` gets over `d` ticks.
    pub fn limits(&self, e: &Engine, s: &State, x: usize, d: u32, itself: bool) -> [Option<f32>; 2] {
        self.look_again();
        self.relatives(e, s, x, d, itself).map(|l| l.first().map(|r| r.0))
    }

    /// The relative whose turns to play for `x` in `s`: over the most ticks that `book` looks for, of those the one that makes sure of
    /// the most.
    pub fn find(&self, e: &Engine, s: &State, x: usize, book: &Book) -> Option<Relative> {
        self.find_of(e, s, x, book, false)
    }

    /// The same among those alone in which `x` has the very same at hand (`Relative::ours` false).
    pub fn find_theirs(&self, e: &Engine, s: &State, x: usize, book: &Book) -> Option<Relative> {
        self.find_of(e, s, x, book, true)
    }

    fn find_of(&self, e: &Engine, s: &State, x: usize, book: &Book, theirs: bool) -> Option<Relative> {
        self.look_again();
        let win = window(e);
        book.depths().rev().find_map(|d| {
            let [low, high] = self.relatives(e, s, x, d, false);
            let ours = |means: &Means| {
                let mut only_theirs = win.family(s, x, d)?.1;
                only_theirs.waits[0] = means.waits[0];
                (only_theirs.frost[0], only_theirs.power[0], only_theirs.hp[0]) = (means.frost[0], means.power[0], means.hp[0]);
                Some(win.key(&win.with(s, x, d, &only_theirs)?, x, d).0 != win.key(s, x, d).0)
            };
            // (what the store does not hold, or only over fewer ticks, is passed over)
            let (state, means, found) = low.iter().filter(|l| !theirs || ours(&l.2) == Some(false)).take(TRIES).find_map(|(_, _, m)| {
                let state = win.with(s, x, d, m)?;
                Some((state, m, book.find(e, &state, x).filter(|f| f.depth == d)?))
            })?;
            Some(Relative { state, found, ours: ours(means)?, most: high.first().map(|h| h.0) })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Answer, Store};
    use crate::window::Window;
    use victris_engine::rules::AttackKind;
    use victris_engine::state::{Area, NO_BUFF};
    use victris_engine::turn::RawTurn;

    #[test]
    fn an_answer_holds_for_those_no_worse_off() {
        let e = Engine::shipped("arena-21");
        let win = Window::new(&e);
        let mut s = e.new_match(3);
        let c = e.map.center;
        (s.fighters[0].pos, s.fighters[1].pos) = ([c[0] + 1, c[1]], [c[0] - 2, c[1] + 2]);
        let with = |w: [u8; 10]| {
            let mut m = win.family(&s, 0, 5).unwrap().1;
            m.waits = [0, 1].map(|k| std::array::from_fn(|i| w[k * THINGS + i]));
            win.with(&s, 0, 5, &m).unwrap()
        };
        // solved: we wait 3 ticks for the gun and they 1; and a second one where we have all and they wait for all
        let (low, high) = (with([0, 0, 3, 0, 0, 0, 0, 1, 0, 0]), with([0, 0, 0, 0, 0, 1, 5, 5, 5, 5]));
        assert_eq!(win.family(&low, 0, 5).unwrap().1.waits, [[0, 0, 3, 0, 0], [0, 0, 1, 0, 0]]);
        assert_eq!(win.family(&low, 1, 5).unwrap().1.waits, [[0, 0, 1, 0, 0], [0, 0, 3, 0, 0]]);
        let dir = std::env::temp_dir().join(format!("family-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut all = Members::new();
        let mut answers = BTreeMap::new();
        for (s, v) in [(&low, 1.0), (&high, 4.0)] {
            all.extend(members(&win, s, 0, 5, v));
            for (x, v) in [(0, v), (1, -v)] {
                let (k, sym) = win.key(s, x, 5);
                answers.insert(k, Answer::of(5, v as f64, &[(RawTurn::step(2), 1.0)], s.fighters[x].pos, sym).unwrap());
            }
        }
        write(&dir.join("f"), &all).unwrap();
        assert_eq!(read(&dir.join("f")).unwrap(), all);
        Store::write_all(&dir.join("s"), answers.iter().map(|(k, a)| (*k, a))).unwrap();
        let (book, kin) = (Book::open(dir.join("s"), 5, 7).unwrap(), FamilyBook::open(dir.join("f")).unwrap());
        let ask = |w: [u8; 10], x: usize| kin.find(&e, &with(w), x, &book);
        // they wait longer, we as long
        let r = ask([0, 0, 3, 0, 0, 0, 0, 4, 0, 0], 0).unwrap();
        assert_eq!((r.found.worth, r.ours, r.most, r.settled()), (1.0, false, Some(4.0), false));
        // our gun is ready sooner
        assert!(ask([0, 0, 1, 0, 0, 0, 0, 1, 0, 0], 0).unwrap().ours);
        // the same position seen by the other: it is worse off than in the first, and better off than in the second
        let r = ask([0, 0, 1, 0, 0, 0, 0, 1, 0, 0], 1).unwrap();
        assert_eq!((r.found.worth, r.most), (-4.0, Some(-1.0)));
        // we wait longer for the gun: nothing makes sure of anything
        assert!(ask([0, 0, 4, 0, 0, 0, 0, 1, 0, 0], 0).is_none());
        // the very same position is not its own relative
        assert!(ask([0, 0, 3, 0, 0, 0, 0, 1, 0, 0], 0).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Positions of random games, and the same with something else at hand: what one has at hand put into the other gives its key.
    #[test]
    fn what_is_at_hand_can_be_put_into_another() {
        let mut met = [0; 2];
        for map in ["columns-21", "pillars-21", "arena-21"] {
            let e = Engine::shipped(map);
            let win = Window::new(&e);
            let mut n = 0x9e37_79b9_7f4a_7c15u64;
            let mut roll = move |of: usize| {
                n ^= n << 13;
                n ^= n >> 7;
                n ^= n << 17;
                (n >> 20) as usize % of
            };
            let frost = e.rules.attack_index("frostburst").unwrap();
            let AttackKind::Area { fuse, radius, slow, .. } = e.rules.attacks[frost as usize].kind else { panic!("no frost") };
            for seed in 0..6 {
                let mut s = e.new_match(seed);
                let mut turns = [Vec::new(), Vec::new()];
                while s.result.is_none() && s.tick < 200 {
                    let mut t = s;
                    t.n_areas = 0;
                    for i in 0..2 {
                        let on = t.fighters[1 - i].pos;
                        let f = &mut t.fighters[i];
                        (f.cd_move, f.cd_dash) = (roll(3) as i32, roll(9) as i32);
                        f.cd_attack.iter_mut().for_each(|c| *c = roll(8) as i32);
                        (f.hp, f.power_until) = (1 + roll(130) as i32, if roll(2) == 0 { NO_BUFF } else { s.tick + roll(9) as i32 });
                        let pos = [on[0] + roll(5) as i32 - 2, on[1] + roll(5) as i32 - 2];
                        if roll(2) == 0 && !e.map.is_wall(pos) {
                            let off = s.tick + roll(fuse as usize) as i32;
                            let (origin, damage) = (f.pos, e.rules.attacks[frost as usize].damage);
                            t.areas[t.n_areas as usize] = Area { id: 900 + i as u32, owner: i as u8, attack: frost, pos, origin, launched_tick: off - fuse, explodes_tick: off, radius, damage, slow };
                            t.n_areas += 1;
                        }
                    }
                    for (x, d) in [(0, 3), (1, 5), (0, 7), (1, 7)] {
                        let (Some((a, _)), Some((b, m))) = (win.family(&s, x, d), win.family(&t, x, d)) else { continue };
                        met[(a == b) as usize] += 1;
                        if a == b {
                            let put = win.with(&s, x, d, &m).unwrap();
                            assert_eq!(win.family(&put, x, d), Some((b, m)));
                            assert_eq!(win.key(&put, x, d), win.key(&t, x, d));
                        }
                    }
                    for (i, l) in turns.iter_mut().enumerate() {
                        l.clear();
                        victris_engine::pvnet::turns(&e, &s, i, l);
                    }
                    let go = [0, 1].map(|i| turns[i].get(roll(turns[i].len().max(1))).copied().unwrap_or(RawTurn::IDLE));
                    e.step(&mut s, &go);
                }
            }
        }
        assert!(met[1] > 5000 && met[1] > 4 * met[0], "of one family {}, not {}", met[1], met[0]);
    }
}

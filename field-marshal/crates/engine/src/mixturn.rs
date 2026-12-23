//! The last choice of a move as the game it is: both fighters choose at the same moment, so where the right turn hangs on the other's, one turn sent every
//! time is a turn that can be read. The most searched turns of both sides are set against each other in a small table, the table is solved, and the turn is
//! drawn from the solution (`Playbook::tree_pv_mix`).
//!
//! What sets this apart from the forms that lost in November 2026 (`Search::weigh`, `Search::mixed`): those left the search's own turn wherever another one
//! came out ahead by a little, and a pair that few lines went through comes out ahead by a little as a rule, because the price of a spent dash or push shows
//! only further down. They changed a third of all turns and spent the dash and the push 1.7 times as often. Here
//!  - every pair has as many lines as it takes for that to pass (`How::floor`),
//!  - every other turn stands `How::handicap` lower than it came out,
//!  - and the search's own turn is sent as before unless an opponent that knew it could take `How::gain` or more. That is one position in ten to one in
//!    five, and nearly all there is to win lies in those (`mixdump`, December 2026).

use crate::pvsearch::outcome;
use crate::state::State;
use crate::turn::RawTurn;
use crate::Engine;

/// The numbers are results from -1 to 1, so .02 is one point of the chance to win.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// so many of each side's most searched turns are in the table
    pub most: usize,
    /// and for so many of our most searched ones the answer that did best against it
    pub answers: usize,
    /// ours with a smaller part of the most searched turn's lines are not
    pub least: f32,
    /// every pair of the table gets this many lines; where one has not even a quarter of them the search's own turn is sent. (With 25 lines a pair the mix
    /// lost to the same bot without it, 29% of 40 games on pillars; with up to 1,000 it was level.)
    pub floor: u32,
    pub handicap: f32,
    pub gain: f32,
    /// how far to count on being read, from 0 to 1. The rest of the time the opponent is taken to send what its own lines say, the most searched turn most
    /// of all (their squares): there a turn has to do well too, or the mix pays every opponent for what only a reader could take. 1: a reader always.
    pub read: f32,
}

impl Default for How {
    fn default() -> How {
        How { most: 6, answers: 3, least: 0.02, floor: 1000, handicap: 0.02, gain: 0.05, read: 1.0 }
    }
}

/// A turn that would be drawn less often than this is not drawn at all.
const RARE: f32 = 0.02;
/// An answer that fewer lines than this met our turn with is not known well enough to be one.
const MET: u32 = 40;

/// Turns of fighter `me` against turns of the other, by their places in the root's lists; ours in the order of their lines.
pub struct Table {
    me: usize,
    pub ours: Vec<usize>,
    pub theirs: Vec<usize>,
    /// how often the other sends each of them when it doesn't read us
    odds: Vec<f32>,
    /// pairs that end the game: their result for `me`
    known: Vec<Option<f32>>,
}

/// What the solved table says.
#[derive(Clone, Debug)]
pub struct Mixed {
    /// our turn's place in the root's list and how often to send it, the search's own turn first; that one alone where nothing is to be won
    pub shares: Vec<(usize, f32)>,
    /// what the mix is worth more than the search's own turn when the other knows what we do
    pub gain: f32,
}

/// `lists`: the root's turns with their lines and mean result. A cell: the mean result for fighter 0 of the lines that began with fighter 0's and fighter 1's
/// turn at these places, and how many it was.
type Lists = [Vec<(RawTurn, u32, f32)>; 2];
type Cell<'a> = &'a dyn Fn(usize, usize) -> (f32, u32);

impl Table {
    /// None: one of the two has nothing to choose, or nothing was searched.
    pub fn of(e: &Engine, root: &State, lists: &Lists, me: usize, how: &How, cell: Cell) -> Option<Table> {
        let top = |x: usize, k: usize| {
            let mut v: Vec<usize> = (0..lists[x].len()).filter(|i| lists[x][*i].1 > 0).collect();
            v.sort_by_key(|i| std::cmp::Reverse(lists[x][*i].1));
            v.truncate(k);
            v
        };
        if root.result.is_some() {
            return None;
        }
        let mut ours = top(me, how.most);
        let first = lists[me][*ours.first()?].1 as f32;
        ours.retain(|i| lists[me][*i].1 as f32 >= how.least * first);
        let mut theirs = top(1 - me, how.most);
        for &i in ours.iter().take(how.answers) {
            let best = (0..lists[1 - me].len()).map(|j| (j, seen_by(me, i, j, cell))).filter(|c| c.1 .1 >= MET).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
            if let Some((j, _)) = best {
                if !theirs.contains(&j) {
                    theirs.push(j);
                }
            }
        }
        if ours.len() < 2 || theirs.len() < 2 {
            return None;
        }
        let mut known = Vec::with_capacity(ours.len() * theirs.len());
        for &i in &ours {
            for &j in &theirs {
                let (a, b) = if me == 0 { (i, j) } else { (j, i) };
                let mut s = *root;
                e.step(&mut s, &[lists[0][a].0, lists[1][b].0]);
                known.push(outcome(&s).map(|v| if me == 0 { v } else { -v }));
            }
        }
        let square = |j: &usize| (lists[1 - me][*j].1 as f32).powi(2);
        let all: f32 = theirs.iter().map(square).sum();
        let odds = theirs.iter().map(|j| square(j) / all).collect();
        Some(Table { me, ours, theirs, odds, known })
    }

    /// The pairs that need lines, fighter 0's turn first.
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let all = self.ours.iter().flat_map(|i| self.theirs.iter().map(move |j| if self.me == 0 { (*i, *j) } else { (*j, *i) }));
        all.zip(&self.known).filter(|p| p.1.is_none()).map(|p| p.0).collect()
    }

    /// Solves it. None: a pair is not known well enough.
    pub fn solve(&self, how: &How, cell: Cell) -> Option<Mixed> {
        let (rows, cols) = (self.ours.len(), self.theirs.len());
        let mut m = Vec::with_capacity(rows * cols);
        for (r, &i) in self.ours.iter().enumerate() {
            for (c, &j) in self.theirs.iter().enumerate() {
                let v = match (self.known[r * cols + c], seen_by(self.me, i, j, cell)) {
                    (Some(v), _) => v,
                    (None, (_, n)) if n == 0 || n < how.floor / 4 => return None,
                    (None, (v, _)) => v,
                };
                m.push(if r == 0 { v } else { v - how.handicap });
            }
            let row = &mut m[r * cols..];
            let usual: f32 = row.iter().zip(&self.odds).map(|(v, o)| v * o).sum();
            row.iter_mut().for_each(|v| *v = how.read * *v + (1.0 - how.read) * usual);
        }
        // what a mix is sure of: the other answers it as well as it can
        let sure = |x: &[f32]| (0..cols).map(|c| (0..rows).map(|r| x[r] * m[r * cols + c]).sum::<f32>()).fold(f32::MAX, f32::min);
        let mut plain = vec![0.0; rows];
        plain[0] = 1.0;
        let mut x = solve(&m, rows, cols);
        let gain = sure(&x) - sure(&plain);
        if gain < how.gain {
            x = plain;
        }
        for v in x.iter_mut().filter(|v| **v < RARE) {
            *v = 0.0;
        }
        let all: f32 = x.iter().sum();
        Some(Mixed { shares: self.ours.iter().zip(&x).filter(|s| *s.1 > 0.0).map(|s| (*s.0, s.1 / all)).collect(), gain })
    }
}

/// A cell from the side of `me`: its turn `i` against the other's `j`.
fn seen_by(me: usize, i: usize, j: usize, cell: Cell) -> (f32, u32) {
    if me == 0 {
        cell(i, j)
    } else {
        let (v, n) = cell(j, i);
        (-v, n)
    }
}

impl Mixed {
    /// The turn drawn with `dice`, a number from 0 up to 1.
    pub fn draw(&self, dice: f32) -> Option<usize> {
        let mut left = dice;
        for s in &self.shares {
            left -= s.1;
            if left < 0.0 {
                return Some(s.0);
            }
        }
        self.shares.last().map(|s| s.0)
    }
}

/// How often to play each row of the table `m` (what the rows' side gets, row by row) so that the best answer to it takes the least: by regrets, which both
/// sides follow in turn, the later rounds counting more.
pub fn solve(m: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    let (mut ra, mut rb) = (vec![0.0f32; rows], vec![0.0f32; cols]);
    let mut sum = vec![0.0f32; rows];
    let play = |r: &[f32], to: &mut [f32]| {
        let all: f32 = r.iter().sum();
        for (t, v) in to.iter_mut().zip(r) {
            *t = if all > 0.0 { v / all } else { 1.0 / r.len() as f32 };
        }
    };
    let (mut x, mut y) = (vec![1.0 / rows as f32; rows], vec![0.0f32; cols]);
    let (mut u, mut w) = (vec![0.0f32; rows], vec![0.0f32; cols]);
    for round in 1..=1000 {
        play(&rb, &mut y);
        for (r, row) in m.chunks_exact(cols).enumerate() {
            u[r] = row.iter().zip(&y).map(|(a, b)| a * b).sum();
        }
        let worth: f32 = u.iter().zip(&x).map(|(a, b)| a * b).sum();
        for r in 0..rows {
            ra[r] = (ra[r] + u[r] - worth).max(0.0);
        }
        play(&ra, &mut x);
        w.fill(0.0);
        for (r, row) in m.chunks_exact(cols).enumerate() {
            w.iter_mut().zip(row).for_each(|(t, a)| *t += x[r] * a);
            sum[r] += round as f32 * x[r];
        }
        let worth: f32 = w.iter().zip(&y).map(|(a, b)| a * b).sum();
        for c in 0..cols {
            rb[c] = (rb[c] + worth - w[c]).max(0.0);
        }
    }
    let all: f32 = sum.iter().sum();
    sum.iter_mut().for_each(|v| *v /= all);
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solved_table_leaves_nothing_to_an_opponent_that_knows_it() {
        // stand or step off, slam or not: .25 / .75
        let x = solve(&[-0.6, 0.0, 0.2, -0.2], 2, 2);
        assert!((x[0] - 0.4).abs() < 0.01, "{x:?}");
        // rock, paper, scissors
        let x = solve(&[0.0, -1.0, 1.0, 1.0, 0.0, -1.0, -1.0, 1.0, 0.0], 3, 3);
        assert!(x.iter().all(|v| (v - 1.0 / 3.0).abs() < 0.01), "{x:?}");
    }

    #[test]
    fn neither_side_of_a_solved_table_can_do_better() {
        let mut rng = crate::pvsearch::Rng::new(1);
        for _ in 0..200 {
            let m: Vec<f32> = (0..54).map(|_| rng.unit() as f32 - 0.5).collect();
            let turned: Vec<f32> = (0..54).map(|k| -m[k % 6 * 9 + k / 6]).collect();
            let (x, y) = (solve(&m, 6, 9), solve(&turned, 9, 6));
            let sure = (0..9).map(|c| (0..6).map(|r| x[r] * m[r * 9 + c]).sum::<f32>()).fold(f32::MAX, f32::min);
            let most = (0..6).map(|r| (0..9).map(|c| y[c] * m[r * 9 + c]).sum::<f32>()).fold(f32::MIN, f32::max);
            assert!(sure <= most + 1e-5 && most - sure < 0.002, "{sure} {most}");
        }
    }

    fn table(rows: usize, cols: usize) -> Table {
        Table { me: 0, ours: (0..rows).collect(), theirs: (0..cols).collect(), odds: (0..cols).map(|c| if c == 0 { 1.0 } else { 0.0 }).collect(), known: vec![None; rows * cols] }
    }

    #[test]
    fn the_searchs_own_turn_stays_where_little_is_to_be_won() {
        let how = How::default();
        // the second turn is a little better against everything: noise, or the price of a spent dash that few lines have seen
        let m = [[0.10, 0.12], [0.115, 0.135]];
        let got = table(2, 2).solve(&how, &|i, j| (m[i][j], 1000)).unwrap();
        assert_eq!(got.shares, vec![(0, 1.0)]);
        // here one of the two is always read
        let m = [[-0.6, 0.1], [0.0, -0.3]];
        let got = table(2, 2).solve(&how, &|i, j| (m[i][j], 1000)).unwrap();
        assert!(got.shares.len() == 2 && got.gain > 0.2, "{got:?}");
        assert!((got.shares.iter().map(|s| s.1).sum::<f32>() - 1.0).abs() < 1e-5);
        // and a pair nobody has met, or hardly anybody, leaves the choice to the search
        assert!(table(2, 2).solve(&how, &|i, j| (m[i][j], (i + j) as u32)).is_none());
        assert!(table(2, 2).solve(&how, &|i, j| (m[i][j], if i + j == 2 { 100 } else { 1000 })).is_none());
    }

    #[test]
    fn it_sends_what_beats_the_usual_turn_once_it_hardly_counts_on_a_reader() {
        // (the opponent's usual turn is its first one: against that our second does better, against its other one our first)
        let m = [[-0.6, 0.1], [0.0, -0.3]];
        let share = |read: f32| {
            let got = table(2, 2).solve(&How { read, ..How::default() }, &|i, j| (m[i][j], 1000)).unwrap();
            got.shares.iter().filter(|s| s.0 == 1).map(|s| s.1).sum::<f32>()
        };
        // (what the reader takes from more of our second turn grows .42 as fast as what it brings against the usual turn grows .58)
        let got = [0.0, 0.5, 0.7, 1.0].map(share);
        assert!(got[0] == 1.0 && got[1] == 1.0 && got[2] < 0.75 && (got[2] - got[3]).abs() < 0.01, "{got:?}");
    }

    #[test]
    fn a_turn_is_drawn_as_often_as_its_share_says() {
        let m = Mixed { shares: vec![(4, 0.25), (1, 0.75)], gain: 1.0 };
        let got = (0..1000).filter(|k| m.draw(*k as f32 / 1000.0) == Some(4)).count();
        assert_eq!(got, 250);
        assert_eq!(m.draw(1.0), Some(1));
    }
}

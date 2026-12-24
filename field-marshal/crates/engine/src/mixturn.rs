//! The last choice of a move as the game it is: both fighters choose at the same moment, so where the right turn hangs on the other's, one turn sent every
//! time is a turn that can be read. The most searched turns of both sides are set against each other in a small table, the table is solved, and the turn is
//! drawn from the solution (`Playbook::tree_pv_mix`).
//!
//! What sets this apart from the two forms that lost in November 2026 and were deleted: those left the search's own turn wherever another one
//! came out ahead by a little, and a pair that few lines went through comes out ahead by a little as a rule, because the price of a spent dash or push shows
//! only further down. They changed a third of all turns and spent the dash and the push 1.7 times as often. Here
//!  - every pair has as many lines as it takes for that to pass (`How::floor`),
//!  - every other turn stands `How::handicap` lower than it came out,
//!  - and the search's own turn is sent as before unless an opponent that knew it could take `How::gain` or more. That is one position in ten to one in
//!    five, and nearly all there is to win lies in those (`mixdump`, December 2026).
//!
//! A table is only as good as the answers in it. In 5 of 37 turns of lost games the one that hurt the drawn turn most was none of the other's most searched
//! turns, nor the best answer to one of ours. So once a mix is found, every turn of the other gets lines against it, and one that takes more than any in the
//! table goes in (`choose`).

use crate::pvsearch::outcome;
use crate::state::State;
use crate::turn::RawTurn;
use crate::Engine;
use std::cell::RefCell;
use std::time::Instant;

/// The numbers are results from -1 to 1, so .02 is one point of the chance to win.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// so many of our most searched turns are in the table
    pub most: usize,
    /// and for so many of our most searched ones the answer that did best against it
    pub answers: usize,
    /// ours with a smaller part of the most searched turn's lines are not
    pub least: f32,
    /// every pair of the table gets this many lines; where one has not even a quarter of them (`How::known`) the search's own turn is sent. (With 25 lines a pair the mix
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

impl How {
    /// Lines that every pair needs at least.
    fn known(&self) -> u32 { self.floor / 4 }
}

/// A turn that would be drawn less often than this is not drawn at all.
const RARE: f32 = 0.02;
/// An answer that fewer lines than this met our turn with is not known well enough to be one.
const MET: u32 = 40;
/// The first table has so many of the other's most searched turns, beside the best answers to ours. Its others come in as answers to the mix, so the lines go
/// to turns that matter.
const START: usize = 3;
/// Lines that every turn of the other's which isn't in the table gets against the mix we would send.
const LOOK: u32 = 100;
/// It goes in if it takes so much more than the best one that is in there, and so many do at most.
const BETTER: f32 = 0.02;
const ROUNDS: usize = 8;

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
        let mut theirs = top(1 - me, START);
        for &i in ours.iter().take(how.answers) {
            let best = (0..lists[1 - me].len()).map(|j| (j, seen_by(me, i, j, cell))).filter(|c| c.1 .1 >= MET).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
            if let Some((j, _)) = best {
                if !theirs.contains(&j) {
                    theirs.push(j);
                }
            }
        }
        (ours.len() > 1 && theirs.len() > 1).then(|| Table::over(e, root, lists, me, ours, theirs))
    }
    fn over(e: &Engine, root: &State, lists: &Lists, me: usize, ours: Vec<usize>, theirs: Vec<usize>) -> Table {
        let known = ours.iter().flat_map(|&i| theirs.iter().map(move |&j| (i, j))).map(|(i, j)| ends(e, root, lists, me, i, j)).collect();
        let square = |j: &usize| (lists[1 - me][*j].1 as f32).powi(2);
        let all: f32 = theirs.iter().map(square).sum();
        let odds = theirs.iter().map(|j| square(j) / all).collect();
        Table { me, ours, theirs, odds, known }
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
                    (None, (_, n)) if n == 0 || n < how.known() => return None,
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

/// What the game ends with for `me` when it plays its turn `i` against the other's `j`. None: it goes on.
fn ends(e: &Engine, root: &State, lists: &Lists, me: usize, i: usize, j: usize) -> Option<f32> {
    let (a, b) = if me == 0 { (i, j) } else { (j, i) };
    let mut s = *root;
    e.step(&mut s, &[lists[0][a].0, lists[1][b].0]);
    outcome(&s).map(|v| if me == 0 { v } else { -v })
}

/// A search that takes more lines for pairs of the root's turns.
pub trait Pairs {
    type Lost;
    /// Lines that begin with these pairs (fighter 0's turn first), the one with the fewest first, until each has `floor`, `lines` are run or `until` has come.
    /// Returns how many it was.
    fn fill(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>) -> Result<u32, Self::Lost>;
    /// See `Cell`.
    fn pair(&mut self, i: usize, j: usize) -> (f32, u32);
}

/// The whole choice for fighter `me`, with `lines` more lines or until `until`: the table, its solution, and answers that the table had missed.
pub fn choose<P: Pairs>(e: &Engine, root: &State, lists: &Lists, me: usize, how: &How, tree: &mut P, lines: u32, until: Option<Instant>) -> Result<Option<Mixed>, P::Lost> {
    let tree = RefCell::new(tree);
    let cell = |i: usize, j: usize| tree.borrow_mut().pair(i, j);
    let mut left = lines;
    let mut fill = |pairs: &[(usize, usize)], floor: u32| -> Result<(), P::Lost> {
        left = left.saturating_sub(tree.borrow_mut().fill(pairs, floor, left, until)?);
        Ok(())
    };
    let Some(mut table) = Table::of(e, root, lists, me, how, &cell) else { return Ok(None) };
    let mut best: Option<Mixed> = None;
    for _ in 0..ROUNDS {
        fill(&table.pairs(), how.known())?;
        // (no time for the last answer: the mix without it is better than none)
        let Some(mix) = table.solve(how, &cell) else { break };
        let mix = &*best.insert(mix);
        let ended: Vec<Vec<Option<f32>>> = mix.shares.iter().map(|s| (0..lists[1 - me].len()).map(|j| ends(e, root, lists, me, s.0, j)).collect()).collect();
        let others: Vec<usize> = (0..lists[1 - me].len()).filter(|j| !table.theirs.contains(j)).collect();
        let ask: Vec<(usize, usize)> = others.iter().flat_map(|&j| mix.shares.iter().zip(&ended).filter(move |(_, l)| l[j].is_none()).map(move |(s, _)| if me == 0 { (s.0, j) } else { (j, s.0) })).collect();
        let look = LOOK.div_ceil(mix.shares.len() as u32);
        fill(&ask, look)?;
        // (what we get when the other plays `j`. None: too few lines to say)
        let worth = |j: usize| mix.shares.iter().zip(&ended).map(|(s, l)| l[j].or_else(|| Some(seen_by(me, s.0, j, &cell)).filter(|c| c.1 >= look / 4).map(|c| c.0)).map(|v| v * s.1)).sum::<Option<f32>>();
        let least = |of: &[usize]| of.iter().filter_map(|&j| worth(j).map(|v| (j, v))).min_by(|a, b| a.1.total_cmp(&b.1));
        let (Some(new), Some(old)) = (least(&others), least(&table.theirs)) else { break };
        if new.1 > old.1 - BETTER { break; }
        table.theirs.push(new.0);
        table = Table::over(e, root, lists, me, table.ours, table.theirs);
    }
    // (what is left makes the table surer)
    fill(&table.pairs(), how.floor)?;
    Ok(table.solve(how, &cell).or(best))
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

    /// A search whose pairs are worth what a table says, for fighter 0, whatever is searched. It counts the lines.
    struct Said<'a> {
        m: &'a [Vec<f32>],
        lines: Vec<Vec<u32>>,
        /// lines that it has left
        left: u32,
    }
    impl Pairs for Said<'_> {
        type Lost = std::convert::Infallible;
        fn fill(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, _: Option<Instant>) -> Result<u32, Self::Lost> {
            let (mut did, most) = (0, lines.min(self.left));
            while let Some(&(i, j)) = pairs.iter().filter(|p| self.lines[p.0][p.1] < floor && did < most).min_by_key(|p| self.lines[p.0][p.1]) {
                self.lines[i][j] += 1;
                did += 1;
            }
            self.left -= did;
            Ok(did)
        }
        fn pair(&mut self, i: usize, j: usize) -> (f32, u32) { (self.m[i][j], self.lines[i][j]) }
    }

    /// Our turn 0 loses to their 0 and our 1 to their 1, so they are mixed. Their 7th turn, which hardly a line went to, is the best answer to neither, but to the
    /// mix of both, and our third turn stands up to it. The mix, and what it is sure of.
    fn read(me: usize) -> (Mixed, f32) {
        use crate::turn::DirIn;
        let e = Engine::shipped("columns-21");
        let root = e.new_match(3);
        let turn = |k: usize| if k == 8 { RawTurn::IDLE } else { RawTurn { mv: DirIn::Dir(k as u8), ..RawTurn::IDLE } };
        let mut m = vec![vec![0.5; 9]; 3];
        m[0][0] = -0.6;
        (m[0][1], m[1][0]) = (0.1, 0.0);
        m[1][1] = -0.3;
        (m[0][6], m[1][6], m[2][6]) = (-0.28, -0.28, -0.1);
        (m[2][0], m[2][1]) = (-0.19, -0.19);
        let ours = vec![(turn(0), 5000, 0.0), (turn(1), 4000, 0.0), (turn(2), 1000, 0.0)];
        let theirs = (0..9).map(|j| (turn(j), if j < 6 { 1000 } else { 20 }, 0.0)).collect();
        // (from the other side the table is turned round, and every result the opposite)
        let turned: Vec<Vec<f32>> = (0..9).map(|j| (0..3).map(|i| -m[i][j]).collect()).collect();
        let (lists, said) = if me == 0 { ([ours, theirs], &m) } else { ([theirs, ours], &turned) };
        let mut tree = Said { m: said, lines: said.iter().map(|r| vec![50; r.len()]).collect(), left: u32::MAX };
        let Ok(got) = choose(&e, &root, &lists, me, &How { floor: 400, handicap: 0.0, ..How::default() }, &mut tree, u32::MAX, None);
        let got = got.unwrap();
        let sure = (0..9).map(|j| got.shares.iter().map(|s| s.1 * m[s.0][j]).sum::<f32>()).fold(f32::MAX, f32::min);
        (got, sure)
    }

    #[test]
    fn an_answer_to_the_mix_that_is_none_to_our_turns_is_found() {
        let best = {
            let m = [-0.6, 0.1, -0.28, 0.0, -0.3, -0.28, -0.19, -0.19, -0.1];
            let x = solve(&m, 3, 3);
            (0..3).map(|c| (0..3).map(|r| x[r] * m[r * 3 + c]).sum::<f32>()).fold(f32::MAX, f32::min)
        };
        // (without it the third turn has no use, and the mix of the first two is sure of .1 less)
        let x = solve(&[-0.6, 0.1, 0.0, -0.3, -0.19, -0.19], 3, 2);
        assert!((x[0] + x[1]) * -0.28 + x[2] * -0.1 < best - 0.05, "{x:?} does as well, the best mix is sure of {best}");
        for me in 0..2 {
            let (got, sure) = read(me);
            assert!(sure > best - 0.01, "{got:?} is sure of {sure}, the best mix of {best}");
        }
    }

    /// The turn that lost a real game (columns, tick 221), as a search of 214,000 lines sees it: the lines of our 8 most searched turns, and for each of the
    /// other's turns its lines and what each of ours is worth against it.
    const TURN: ([u32; 8], [(u32, [f32; 8]); 32]) = (
        [51173, 39888, 20386, 17989, 12857, 12800, 11402, 10844],
        [
            (3239, [0.33, -0.98, 1.00, 0.61, -0.96, -0.96, 1.00, 1.00]),
            (1635, [1.00, -0.96, 1.00, -0.98, -0.98, 0.31, 1.00, 0.66]),
            (5002, [1.00, -0.96, 1.00, 0.83, 0.67, 0.41, 0.67, 0.82]),
            (365, [1.00, 0.94, 0.86, 0.82, -0.99, 0.76, -0.99, 0.84]),
            (1184, [0.45, 0.72, 0.76, 0.93, -0.97, -0.96, 1.00, 0.93]),
            (46839, [0.88, 0.91, 0.84, 0.82, 0.88, 0.84, 0.80, 0.83]),
            (13824, [0.81, 0.97, 0.97, 0.78, 0.79, 1.00, 0.74, 0.76]),
            (102711, [0.83, 0.89, 0.82, 0.82, 0.84, 0.90, 0.82, 0.80]),
            (525, [1.00, 0.96, 0.88, 0.86, 0.97, -0.99, 0.96, 0.87]),
            (1643, [0.80, 1.00, 1.00, 0.70, 1.00, 0.84, 1.00, -0.99]),
            (619, [0.67, 1.00, 1.00, 0.99, 1.00, 0.78, 1.00, 1.00]),
            (346, [0.69, 0.88, 0.84, -0.99, 0.95, 0.97, 1.00, 0.96]),
            (156, [0.80, 0.96, 0.86, 0.84, 0.98, 0.97, 0.98, 0.84]),
            (189, [1.00, 0.80, 1.00, 0.77, 0.71, 0.52, 0.73, -0.99]),
            (9457, [1.00, 0.97, 0.93, 0.85, 0.94, 0.71, 0.99, 0.82]),
            (171, [0.79, 0.97, 0.94, 0.93, -0.96, 0.96, 1.00, 0.93]),
            (8768, [0.75, 0.98, 0.93, 0.88, 0.96, -0.98, 0.95, 0.83]),
            (106, [0.81, 0.92, 0.89, 0.93, 0.96, 0.95, 1.00, 0.93]),
            (187, [1.00, 0.97, 0.92, 0.86, 0.94, 0.94, 0.93, 0.88]),
            (299, [0.53, 0.95, 1.00, 0.68, 0.97, 0.96, 1.00, 1.00]),
            (218, [1.00, 0.95, 1.00, 0.96, 0.98, 0.34, 1.00, 0.76]),
            (159, [0.01, 0.01, 0.01, 1.00, 1.00, 1.00, 1.00, 1.00]),
            (21, [1.00, 1.00, 0.99, 0.98, 1.00, 0.99, 1.00, 0.98]),
            (15, [1.00, 1.00, 1.00, 1.00, 1.00, 0.99, 1.00, 1.00]),
            (64, [0.80, 0.97, 0.97, 0.79, 0.81, 1.00, 0.76, 0.77]),
            (12, [1.00, 1.00, 1.00, 0.98, 1.00, 1.00, 1.00, 0.97]),
            (50, [0.89, 0.91, 0.86, 0.83, 0.85, 0.85, 0.80, 0.83]),
            (10, [1.00, 1.00, 1.00, 1.00, 1.00, 0.99, 1.00, 1.00]),
            (88, [0.85, 0.86, 0.84, 0.82, 0.84, 0.91, 0.81, 0.81]),
            (602, [-1.00, 1.00, 1.00, 0.99, 1.00, 0.98, 1.00, 0.99]),
            (444, [-0.99, 1.00, 1.00, 0.98, 1.00, 1.00, 1.00, 0.97]),
            (72, [0.01, 0.01, 0.01, 1.00, 1.00, 1.00, 1.00, 1.00]),
        ],
    );

    #[test]
    fn in_a_lost_game_the_draw_was_open_to_an_answer_nobody_had_looked_at() {
        use crate::turn::{AttackIn, DirIn, TargetIn};
        let e = Engine::shipped("columns-21");
        let root = e.new_match(3);
        // (any turns will do that are all different: what they are worth is said)
        let step = |k: usize, slams: usize| RawTurn {
            mv: if k < 8 { DirIn::Dir(k as u8) } else { DirIn::None },
            dash: if k > 8 { DirIn::Dir(k as u8 - 9) } else { DirIn::None },
            attack: if slams == 1 { AttackIn::Named { attack: 2, target: TargetIn::Missing } } else { AttackIn::None },
            ..RawTurn::IDLE
        };
        let turn = |k: usize| step(k / 2, k % 2);
        let (ours, theirs) = TURN;
        let lists = [ours.iter().enumerate().map(|(k, n)| (turn(k), *n, 0.0)).collect(), theirs.iter().enumerate().map(|(k, t)| (turn(k), t.0, 0.0)).collect()];
        let m: Vec<Vec<f32>> = (0..8).map(|i| theirs.iter().map(|t| t.1[i]).collect()).collect();
        let sure = |x: &Mixed| (0..32).map(|j| x.shares.iter().map(|s| s.1 * m[s.0][j]).sum::<f32>()).fold(f32::MAX, f32::min);
        // (7 lines in 100, as in the bots)
        let (how, lines) = (How { read: 0.7, ..How::default() }, 15_000);
        let tree = || Said { m: &m, lines: vec![vec![20; 32]; 8], left: u32::MAX };

        // (the table the bots had until then: the other's 6 most searched turns and the best answers to our first 3)
        let mut six: Vec<usize> = (0..32).collect();
        six.sort_by_key(|j| std::cmp::Reverse(theirs[*j].0));
        six.truncate(6);
        six.extend((0..3).map(|i| (0..32).min_by(|a, b| m[i][*a].total_cmp(&m[i][*b])).unwrap()));
        let table = Table::over(&e, &root, &lists, 0, (0..6).collect(), six);
        let mut before = tree();
        let _ = before.fill(&table.pairs(), how.floor, lines, None);
        let alone = table.solve(&how, &|i, j| (m[i][j], before.lines[i][j])).unwrap();
        let Ok(got) = choose(&e, &root, &lists, 0, &how, &mut tree(), lines, None);
        let got = got.unwrap();
        println!("the table alone {alone:?}, sure of {}; now {got:?}, sure of {}", sure(&alone), sure(&got));
        assert!(sure(&alone) < 0.0 && sure(&got) > 0.4, "the table alone {alone:?}, sure of {}; now {got:?}, sure of {}", sure(&alone), sure(&got));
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

//! A game for timings: the same positions for every way that is tried on them.

use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng, Search};
use victris_engine::{Engine, RawTurn, State};

/// Ticks of a match that are played before the first one that counts: nobody shoots at once.
const EARLIER: usize = 20;

/// The positions of `ticks` ticks of the network against itself at 2,000 lines a move, with the turns that were
/// played there. (One move in eight is drawn from the lines, so that a match is not like the next.) A match that
/// ends is followed by another one.
pub fn game(e: &Engine, net: &PvNet, cfg: PvConfig, ticks: usize) -> Vec<(State, [RawTurn; 2])> {
    let mut rng = Rng::new(9);
    let mut search = Search::new(e, net, cfg);
    let (mut s, mut line) = (e.new_match(3), Vec::new());
    for t in 0..EARLIER + ticks {
        search.iterate(&s, 2000);
        let pair = search.root().map(|l| {
            let at = rng.below(l.iter().map(|a| a.1 as usize).sum::<usize>().max(1));
            let mut past = 0;
            let drawn = l.iter().find(|a| { past += a.1 as usize; past > at });
            let best = l.iter().max_by_key(|a| a.1);
            if t % 8 == 7 { drawn } else { best }.map_or(RawTurn::IDLE, |a| a.0)
        });
        if t >= EARLIER {
            line.push((s, pair));
        }
        let old = s;
        e.step(&mut s, &pair);
        if s.result.is_some() {
            s = e.new_match(t as i64);
            search.clear();
        } else if !search.advance_to(&old, &s) {
            search.clear();
        }
    }
    line
}

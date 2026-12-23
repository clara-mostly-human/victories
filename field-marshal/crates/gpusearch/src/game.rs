//! For timings: a game with the same positions for every way that is tried on them, and today's networks in a larger size.

use victris_engine::pvnet::{layout, PvNet, CLASSES};
use victris_engine::pvsearch::{PvConfig, Rng, Search};
use victris_engine::state::Since;
use victris_engine::{Engine, RawTurn, State};

/// Ticks of a match that are played before the first one that counts: nobody shoots at once.
const EARLIER: usize = 20;

/// The positions of `ticks` ticks of the network against itself at 2,000 lines a move, with the turns that were
/// played there. (One move in eight is drawn from the lines, so that a match is not like the next.) A match that
/// ends is followed by another one. For a network that has learned from it they are fighter 0's knowledge (`State::since`).
pub fn game(e: &Engine, net: &PvNet, cfg: PvConfig, ticks: usize) -> Vec<(State, [RawTurn; 2])> {
    let mut rng = Rng::new(9);
    let mut search = Search::new(e, net, cfg);
    let start = |seed: i64| State { since: if net.reads_since() { Since::new(0) } else { Since::NOBODY }, ..e.new_match(seed) };
    let (mut s, mut line) = (start(3), Vec::new());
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
            s = start(t as i64);
            search.clear();
        } else if !search.advance_to(&old, &s) {
            search.clear();
        }
    }
    line
}

/// The same network with more neurons, whose weights are all zero: it says the same of every position and leads the search the
/// same way, at the cost of one of that size.
pub fn padded(net: &PvNet, h1: usize, h2: usize) -> PvNet {
    assert!(h1 >= net.h1 && h2 >= net.h2, "{}x{} is smaller than the network", h1, h2);
    let (l, to) = (net.layout(), layout(net.n_in, h1, h2));
    let mut w = vec![0.0; to.len];
    let mut rows = |from: usize, a: usize, at: usize, b: usize, n: usize| {
        for i in 0..n {
            w[at + i * b..][..a].copy_from_slice(&net.w[from + i * a..][..a]);
        }
    };
    rows(l.t1, net.h1, to.t1, h1, net.n_in);
    rows(l.b1, net.h1, to.b1, h1, 1);
    rows(l.t2, net.h2, to.t2, h2, net.h1);
    rows(l.b2, net.h2, to.b2, h2, 1);
    rows(l.vw, net.h2, to.vw, h2, 1);
    rows(l.vb, 1, to.vb, 1, 1);
    rows(l.tp, CLASSES, to.tp, CLASSES, net.h2);
    rows(l.pb, CLASSES, to.pb, CLASSES, 1);
    PvNet { map: net.map.clone(), n_in: net.n_in, h1, h2, w }
}

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::pvnet::{encode, Inputs, Pass};

    #[test]
    fn a_padded_network_says_the_same() {
        let e = Engine::shipped("columns-21");
        let net = PvNet::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/pv/columns-21.json"))).unwrap().widened();
        let large = padded(&net, 512, 256);
        let (mut x, mut a, mut b) = (Inputs::default(), Pass::default(), Pass::default());
        for (s, _) in game(&e, &net, PvConfig::default(), 30) {
            for f in 0..2 {
                encode(&e, &s, f, &mut x);
                net.forward(&x, &mut a);
                large.forward(&x, &mut b);
                assert!((a.g - b.g).abs() < 1e-4 && a.logits.iter().zip(&b.logits).all(|(a, b)| (a - b).abs() < 1e-4));
            }
        }
    }
}

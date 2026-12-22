//! A solver's word on the root (`Search::guide`): what a turn gives up is taken off its results.
use std::sync::Arc;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{Guide, Keep, PvConfig, Search, Told};
use victris_engine::Engine;

const PER_HP: f32 = 0.012;

/// Runs the search for `lines`, then tells it that fighter `x`'s turn in front gives up `hp`, then runs it for as long again: the
/// lines and the mean of that turn before and after.
fn told(x: usize, hp: f32, lines: u32) -> [(u32, f32); 2] {
    let e = Engine::shipped("columns-21");
    let net = PvNet::blank("columns-21", 64, 32, 3);
    let s = e.new_match(4);
    let mut q = Search::new(&e, &net, PvConfig::default());
    let mut guide = Guide::new(1 << 30, 0, None);
    guide.per_hp = PER_HP;
    let guide = Arc::new(guide);
    q.guide(guide.clone());
    q.iterate_threads(&s, lines, 1, None);
    let front = |q: &Search| q.root()[x].iter().enumerate().max_by_key(|a| a.1 .1).map(|a| (a.0, a.1 .1, a.1 .2)).unwrap();
    let (i, n, mean) = front(&q);
    let root = q.root();
    let mut cost = [vec![0.0; root[0].len()], vec![0.0; root[1].len()]];
    cost[x][i] = hp;
    guide.tell(Told { node: 0, ticks: 5, keep: [Keep::All, Keep::All], further: Vec::new(), cost });
    q.iterate_threads(&s, lines, 1, None);
    let after = q.root()[x][i];
    [(n, mean), (after.1, after.2)]
}

#[test]
fn a_turn_that_gives_up_hp_gets_fewer_lines_and_a_lower_mean() {
    for x in 0..2 {
        let [_, free] = told(x, 0.0, 3000);
        let [before, dear] = told(x, 20.0, 3000);
        assert!(free.0 - before.0 > 2 * (dear.0 - before.0), "fighter {x}: {free:?} with nothing taken off, {dear:?} with 20 hp");
        // near an even position an hp counts in full, and every line so far counts for it
        assert!((free.1 - dear.1 - 20.0 * PER_HP).abs() < 0.08, "fighter {x}: {free:?}, {dear:?}");
    }
}

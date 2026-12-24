//! victris-forest: many learned searches at once, each with a tree of its own, on a Mac's GPU. For training games.
//!
//! The live search (`victris_gpusearch::lines`) has one big tree on a processor core and thousands of lines of it under way. Training has hundreds of small
//! trees, where so many at once choose badly. So here all trees lie in memory that both chips see, the GPU plays the lines of all of them, a few at a time in
//! each, and the network reads what they end at in one batch (`forest.h`). The processor plays the games and does the rest of every decision.
//!
//! The game step, the network's inputs, its kernels and the lists of turns are the live search's own files (`gs.h`, `net.metal`, `lists.metal`), and so are the
//! tables they read (`Tables`). What is here is the loop: `forest.h` as Metal (`metal`) and as C++ (any machine, for the tests), and the store and the
//! scheduler in `forest`. The tests hold it against `lines`: the same position, the same lines.

pub mod forest;
#[cfg(forest_metal)]
pub mod metal;

/// A forest on this machine (`Forest::mind` gives it a network): on its GPU where there is one that this was built for, else on the processor (which is for
/// tests: a search there is faster without it). `c`, `fpu` and `even` are the search's own (`PvConfig`).
pub fn open(how: forest::How, e: &victris_engine::Engine, c: f32, fpu: f32, even: f32) -> Result<std::sync::Arc<forest::Forest>, String> {
    let t = victris_gpusearch::Tables::new(e, true)?;
    #[cfg(forest_metal)]
    return metal::open(how, t, c, fpu, even);
    #[cfg(not(forest_metal))]
    Ok(forest::alone(how, t, c, fpu, even))
}

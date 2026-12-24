//! What a search works positions out on, and the networks it reads.

use super::Tree;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::shipped::MAP_NAMES;
use victris_engine::Engine;
use victris_gpusearch::cores::{self, Cores, Nets};
use victris_gpusearch::flow::{self, Chip, FlowHow};
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::{rank, Tables};

/// The part of the machine that does the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Gpu,
    /// the Neural Engine, whose models lie beside the networks, and the slow cores
    Engine,
    /// so many threads
    Processor(usize),
}

/// Lines waiting for an answer at once, at most.
const WAITING: u32 = 2048;
/// Boards whose numbers from the network are kept.
const KNOWN: u32 = 1 << 19;
/// Most positions of a batch: on the GPU, and on a processor alone.
const BATCH: usize = 1024;
const SMALL: usize = 128;
/// For the Neural Engine: threads that make its batches, and how far they leave the fast cores to others.
const HANDS: usize = 5;
const LEAVES: rank::Leaves = 2;

/// Nothing of ours silences a chip.
static SILENT: AtomicBool = AtomicBool::new(false);

/// A tree with nothing in it yet, the maps it can be planted on, and how many batches it has out at once.
pub struct Opened {
    pub(super) maps: Vec<String>,
    pub(super) tree: Tree,
    pub(super) out: usize,
    pub(super) leaves: rank::Leaves,
}

/// `networks`: a folder with a network `MAP.json` for each map to be played. `positions`: room in the tree. Err, in words: this can't be had here.
pub fn open(networks: &Path, on: On, positions: u32) -> Result<Opened, String> { opened(networks, on, positions, &SILENT) }

/// `silent`: while it is set nothing comes back.
pub(super) fn opened(networks: &Path, on: On, positions: u32, silent: &'static AtomicBool) -> Result<Opened, String> {
    let mut nets: Vec<PvNet> = Vec::new();
    for map in MAP_NAMES {
        let path = networks.join(format!("{map}.json"));
        if path.exists() {
            nets.push(PvNet::load(&path).filter(|n| n.map == map).ok_or(format!("{} is no network of {map}", path.display()))?.widened());
        }
    }
    if nets.is_empty() { return Err(format!("no network in {}", networks.display())); }
    let parts = nets.iter().map(|n| Ok((n, Tables::new(&Engine::shipped(&n.map), true)?))).collect::<Result<Vec<_>, String>>()?;
    let (known, out) = match on { On::Gpu => (KNOWN, 2), On::Engine => (KNOWN, 4), On::Processor(_) => (0, 2) };
    let how = FlowHow { most: WAITING, known, ..FlowHow::with_room(positions) };
    let chip: Box<dyn Chip + Send> = match on {
        On::Gpu => flow::open(parts, &how, BATCH, false, silent)?,
        On::Engine => Box::new(cores::open(parts, &how, networks, HANDS, LEAVES, silent)?),
        On::Processor(threads) => {
            let read = Nets::new(&nets, SMALL);
            Box::new(Cores::new(parts, &how, SMALL, Box::new(read), threads, 0)?.silent_while(silent))
        }
    };
    let tree = Lines::new(chip, &Rules::new(&PvConfig::default(), WAITING, how.max_nodes, how.max_acts));
    Ok(Opened { maps: nets.iter().map(|n| n.map.clone()).collect(), tree, out, leaves: if on == On::Engine { LEAVES } else { 0 } })
}

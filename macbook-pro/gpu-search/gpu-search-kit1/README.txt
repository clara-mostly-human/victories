GPU search, kit 1: the work at the end of a line, all on the GPU.

A search line ends with one turn of each fighter played, the new position turned into the network's inputs, the network,
and the two lists of turns with their shares. This kit does all of that in Metal and compares every result with the Rust
engine: same positions in, same results out. It also times each part at 256 to 2,048 positions at once.

Needs macOS 26 (Metal 4), Rust and the command line tools. Run:
  ./run.sh
It builds (about a minute), then takes about 20 seconds a map. Run it with nothing else on the GPU if possible; the checks do not
care, the times do. Send back out/ and, if it stops early, everything it printed (the kernels are compiled when it
starts, so an error there comes with a line number).

What a good result looks like: "Wrong: 0 turns played, 0 views' inputs, 0 views through the network, 0 lists of turns".

metal/src/gs.h      the game step, inputs and turn lists, one source for Metal and C++ (already equal to the engine as C++)
metal/src/net.metal the network (the live bot's kernels)
metal/src/leaf.metal, metal/examples/leafcheck.rs   this check
engine/             the live bots' engine, unchanged but for ways of picking lines that this kit does not use

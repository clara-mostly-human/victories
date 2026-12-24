GPU search, kit 2: the whole search on the GPU, tree included.

The processor puts the first position in and starts the GPU; from there every step of every line runs in Metal: down the tree,
the new positions, the network, their lists of turns, the results back up. Lines run in waves (256 to 2,048 at once) with the
limit on how many lines of a wave may enter one position.

Needs macOS 26 (Metal 4), Rust and the command line tools. Run:
  ./run.sh            (or ./run.sh arena-21 for one map)
Up to 1.1 GB of memory. Part 1 does not care what else runs; part 2 is a speed test and does.

Part 1, the check. The GPU and the C++ copy of the same steps search the same positions; the C++ copy has the GPU read its
positions, so both see the same numbers. "a/b/c" after 1, 2, 4... 256 waves: a positions in the tree, b of them with another
count of lines, c the largest gap in a value. A good result is b = 0 to the end, or b = 0 for many waves and then a few (one
exact tie between two turns decided the other way). b above 0 from the first waves on is a fault; so is any line in CAPITALS.
Part 2, the speed. Lines in a 450 ms move from an empty tree, how busy the GPU was, how much processor time it took, and the
time of each part of a wave.

Send back out/ and, if it stops early, everything it printed.

metal/src/tree.h      the tree and the steps of a wave, one source for Metal and C++; `picks` is the picking rule
metal/src/waves.rs    the buffers, the list of steps, and the loop that keeps two hand-overs out
metal/src/gs.h        game step, inputs, turn lists (kit 1, 0 wrong on the M1 Max)
metal/examples/gpusearch.rs   this check
engine/               the live bots' engine

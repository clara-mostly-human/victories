GPU search, kit 4: the tree on one processor core, everything else on the GPU. As kit 3, and:
- a walk down the tree costs about half (on a cloud core 2.45 -> 1.15 us at 100,000 lines): the lists' places stand in the table of
  children, eight children of a position in one line of memory, and six lines are on their way at once, so that one goes on while
  the others wait for memory;
- both fixes from the Macs: the library's headers before gs.h, and a hand-over that was waited for is not asked for again;
- a full store of turns ends the search (before, positions that found no room would have kept an old list);
- the game step, the inputs and layers 2 and 3 can be split finer, so that a small batch is done sooner. The kit times every way
  and takes the quickest for most of the last table;
- batches of up to 1,024, up to four out at once.

Needs macOS 26 (Metal 4), Rust and the command line tools. Run:
  ./run.sh            (or ./run.sh arena-21 for one map)
About 50 seconds a map after the build, up to 1.6 GB of memory. The timings want an idle GPU and one idle fast core.
If the kernels do not compile, the new parts are the three LAYERS lines at the end of metal/src/net.metal.

What it prints:
- leafcheck: the end of a line against the Rust engine, as in kit 1. New: the lists of turns use a thread for every way of
  moving, and the network reads about 31 inputs a view and not 62 to 70. "Wrong" should be 0 everywhere; "lists", "inputs" and
  "network 1" should be much shorter than in kit 1 (210, 45 and 75 us at 512).
- flowrun 1: positions of real trees against the C++ steps, "Wrong" should be 0. Lines in CAPITALS are faults.
- flowrun 2: microseconds from handing a batch over to seeing its answers, at 16 to 512 positions.
- flowrun 2b: the steps with fewer positions a SIMD group, then whole batches with 1, 2 and 3 out at once.
- flowrun 3: lines in a 450 ms move, with 0, 1 or 3 likely next positions worked out ahead and one or two batches out at once;
  walks a line, nanoseconds a walk, how long the core waits, how busy the GPU is.
- walkcost: what a walk costs the core (network on the processor, so ignore "their own cost").

Send back out/ and, if it stops early, everything it printed.

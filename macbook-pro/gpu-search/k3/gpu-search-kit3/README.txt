GPU search, kit 3: the tree on one processor core, everything else on the GPU.

The core goes down the tree and counts results; the GPU gets small batches of new positions and does all the rest for them: the
turns played, the network's inputs, the network, the lists of turns. At most 1 + a quarter of its lines so far wait below a
position (the rule that scored 54.7% against one line at a time at equal lines). The GPU also works out the likely next
position of everything a line waited for, so that the next line through it has its answer at once.

Needs macOS 26 (Metal 4), Rust and the command line tools. Run:
  ./run.sh            (or ./run.sh arena-21 for one map)
Up to 1.3 GB of memory. The timings want an idle GPU and one idle fast core.

What it prints:
- leafcheck: the end of a line against the Rust engine, as in kit 1. New: the lists of turns use a thread for every way of
  moving, and the network reads about 31 inputs a view and not 62 to 70. "Wrong" should be 0 everywhere; "lists", "inputs" and
  "network 1" should be much shorter than in kit 1 (210, 45 and 75 us at 512).
- flowrun 1: positions of real trees against the C++ steps, "Wrong" should be 0. Lines in CAPITALS are faults.
- flowrun 2: microseconds from handing a batch over to seeing its answers, at 16 to 512 positions.
- flowrun 3: lines in a 450 ms move, with 0, 1 or 3 likely next positions worked out ahead and one or two batches out at once;
  walks a line, nanoseconds a walk, how long the core waits, how busy the GPU is.
- walkcost: what a walk costs the core (network on the processor, so ignore "their own cost").

Send back out/ and, if it stops early, everything it printed.

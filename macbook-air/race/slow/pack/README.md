# Slow turns: lines that have to walk again

18 positions of two ladder games of foot-soldier v36 (6945e4ea7, networks isolation-c220-p200-a70), searched again on the M5 Air on
Dec 23, 6:44 PM, 250 ms each, every one from an empty tree, one core, one search open at a time (2 GB each with 2 million positions; the
program asks for 1 million).

- g6379860 (columns-21, seat 0): ticks 479 484 489 491 494 495 496 501 505 508
- g6379464 (arena-21, seat 1): ticks 93 168 169 170 171 172 175 176

Put slow.rs into crates/gpusearch/examples, build with `cargo build --release -p victris-gpusearch --example slow`, and run
`SLOW_MAP=columns-21 slow NETS g6379860_7b332c1e.jsonl 0 484,501,505 250 f512t8 f0t8 f512t1` (run.sh is what I ran).
A way is f (positions a batch waits for), t (lines as one group), w (lines under way at most, 2048 without it).
The output is in slow-positions-air.txt. "walks a line" is the number to look at: 2.1 at tick 484, 7.0 at tick 505.

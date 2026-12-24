# The solver that runs on the GPU, third version (Dec 22, 4 AM New York)

Commit 4df4ea978 on the Air's branch claude/air-whole-chip (not pushed). It gives exact worths of close fights when
both choose each tick without seeing the other's turn. The GPU does everything up to 2 ticks from the end; one CPU
core leads the longer games and feeds it, two helper threads make lists of turns for it.

**New since the second version**
- Groups of shots: 8 neighbouring shots of a move are put in the air as one; if that is worth no more than the limit,
  all 8 are ruled out (--mill-group 8, --mill-trust 1000).
- Games of 2 ticks stop as soon as the bound that was asked for is proved (--mill-caps 1).
- Helper threads make the lists of turns ahead of time (--mill-listers 2).
- The GPU programs hold 2 shots in working memory instead of 16 where that is enough.
- A run could stop with every 2-tick game waiting for room: they give pages back now.

**Checked:** 3 ticks, all 108 positions: 0 worths differ from the CPU solver's. A second run looked at every single
shot a group had ruled out: none beat its group. 4 ticks: 94 of the 108 were done on the Air when this was packed, 0
differ from the second version's worths (set/gpu-108.jsonl, all 108), and 0 of the 87 that the CPU solver also has.
**Not checked:** the other 14 at 4 ticks, and every worth at 5 ticks. The unit tests were still running.

**Speed on the MacBook Air, with other programs filling all ten cores:** all 108 at 3 ticks in 13.4 s, against 22 s
(292 a minute) with the second version. At 4 ticks 94 of 108 in 251 s; the second version took 946 s for all 108.

**On a busy machine** add --mill-qos 25: the feeding thread otherwise waits for a core.

## Memory

One feeding thread takes about 2.2 to 2.7 GB of working room on the GPU and 0.1 to 0.5 GB for positions, with the
settings in run.sh. --mill-mem (MB, default 3000) covers both, for all threads together: when it is reached,
positions that sleep are dropped and worked out again if they are needed. The room on the GPU is set by
--mill-trips, --mill-misses, --mill-most and --mill-duos and is not cut by the limit, so with --mills 3 it is about
7 GB whatever the limit says. The shared tables come on top: 32 bytes << --one-bits, and twice 32 bytes << --near-bits.

## Build

    cd field-marshal
    cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3

Needs Rust and the command line tools (clang). The GPU programs are compiled when it starts: 4 to 17 s.

## Run

    cd set
    ./run.sh four                         # 108 positions to 4 ticks, against cpu-108.jsonl and gpu-108.jsonl
    MAX=3 ./run.sh three --mill-solves 64 # to 3 ticks
    ./hard.sh h 1 8                       # 5 ticks: the first 8 of 323 columns positions the Air's fill gave up on
    ./cpu.sh cpu 10                       # the CPU solver of the same program with 10 threads, to 4 ticks

Every ten seconds a line goes to runs/NAME.err: how busy the GPU and the feeding core were, how many 2-tick games
were there at a time, and the memory in use. "differ" has to be 0.

## What to vary for a wider GPU (add to run.sh or hard.sh)

| Option | Now | What it is |
|---|---|---|
| --mill-solves | 32 (hard.sh: 8) | positions at once for each feeding thread. Try 32, 64 |
| --mill-listers | 2 | helper threads for lists of turns. Try 4 when the feeding core is at 100% |
| --mill-qos | 0 | 25: before other programs; 9: slow cores only |
| --mills | 1 | feeding threads. Try 2 to 4: each has its own room on the GPU, about 2.5 GB |
| --mill-duos | 8192 | 2-tick games the GPU works on at once; each takes about 48 KB |
| --mill-misses | 32768 | new positions one batch has room for, about 2 KB each, for each of the 5 batches |
| --near-bits | 21 (hard.sh: 23) | the table of worths at 2 and more ticks. Try 24 |

VLAST_PROF=1 in front of run.sh prints the time of each GPU program at the end (the run is much slower then).

## Where things are

crates/gpu/src: step.metal (one tick of the game rules), chain.metal (what one batch does, in order),
sides.metal and ones.metal (lists of turns and last ticks), last.metal, mixed.metal (small mixed games),
cells.metal, duo.metal (whole games of two ticks). Rust side: last.rs, lines.rs, duo.rs; shim.m talks
to Metal. crates/bot/src/mill.rs: the thread that feeds it; mill/deep.rs: games of 3 ticks and more, with
bounds. crates/bot/src/bin/grow3.rs: the program.

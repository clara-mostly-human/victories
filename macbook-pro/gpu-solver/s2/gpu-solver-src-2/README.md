# The solver that runs on the GPU, second version (Dec 22, 1:45 AM New York)

Commit 4e7b16fbc on the Air's branch claude/air-whole-chip, with c4fbdf637 (every frost throw that can matter)
merged. It gives exact worths of close fights when both choose each tick without seeing the other's turn.
The GPU does everything up to 2 ticks from the end; one CPU core leads the longer games and feeds it.

**New:** 4 and 5 ticks work. A left-out turn is now only worked out as far as it takes to show that it cannot
matter (bounds), and a limit on memory (--mill-mem).

**Checked against c4fbdf637** (cpu-108.jsonl: 108 positions to 4 ticks, 60 s for each, --slabs 0): 1, 2 and 3 ticks,
0 of 108 worths differ. 4 ticks: 96 positions done on the Air so far. The CPU finished 88 of those in its 60 s,
0 differ; it did not finish the other 8. 12 positions were still running when this was packed.
**Not checked:** worths at 5 ticks. One position is done at 5 ticks and there is no CPU worth for it.

**Speed on the MacBook Air (M5), other jobs running:** at 3 ticks 292 positions a minute (first version: 193). At
4 ticks the CPU is still faster on ordinary positions; the GPU is ahead only on hard ones. In the first 90 s of the
4-tick run the GPU was 58 to 92% busy; with only hard positions left it falls to 20 to 35%, since the feeding core
is at 100% then. That is what I am working on next.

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
    ./run.sh four                         # 108 positions to 4 ticks, against cpu-108.jsonl
    MAX=3 ./run.sh three --mill-solves 64 # to 3 ticks
    ./hard.sh h 1 8                       # 5 ticks: the first 8 of 323 columns positions the Air's fill gave up on
    ./cpu.sh cpu 10                       # the CPU solver of the same program with 10 threads, to 4 ticks

Every ten seconds a line goes to runs/NAME.err: how busy the GPU and the feeding core were, how many 2-tick games
were there at a time, and the memory in use. "differ" has to be 0.

## What to vary for a wider GPU (add to run.sh or hard.sh)

| Option | Now | What it is |
|---|---|---|
| --mill-solves | 16 (hard.sh: 8) | positions at once for each feeding thread. Try 32, 64 |
| --mills | 1 | feeding threads. Try 2 to 4: each has its own room on the GPU, about 2.5 GB |
| --mill-qos | 0 | 0: any core. 9: slow cores only |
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

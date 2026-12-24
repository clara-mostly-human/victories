# The solver that runs on the GPU, fifth version (Dec 22, 5:35 AM New York)

Commit 1fb7427d9 on the Air's branch claude/air-whole-chip (not pushed). It gives exact worths of close fights when
both choose each tick without seeing the other's turn. The GPU does everything up to 2 ticks from the end; one CPU
core leads the longer games and feeds it, two helper threads make lists of turns for it.

**New since the fourth version**
- A round of 2-tick games takes the GPU about half the time: positions are kept in registers, shots are listed 32
  aims at a time, last ticks are played body by body and only the pairs that really meet in full.
- Opening a 2-tick game copies the position fewer times (feeding core).
- **set/*.sh allow 6 GB** (--mill-mem 6000). With 3 GB the GPU's buffers left almost no room for positions, and the
  last 10 to 15 positions of a run got the GPU 40 to 200 games at a time instead of 1,500 to 2,000. The fourth
  version has this too: give it --mill-mem 6000.

**Checked:** all 108 positions: 0 worths differ at 3 ticks from the CPU solver, 0 of 108 at 4 ticks from the earlier
GPU runs (set/gpu-108.jsonl) and 0 of 88 from the CPU solver. All built-in tests pass.
**Not checked:** every worth at 5 ticks.

**Speed on the MacBook Air, always with other programs on its cores and GPU:** all 108 at 4 ticks 403.7 s (GPU time
219 s, before 389 s) and, on a busier machine, 479.6 s (GPU time 223 s); fourth version 639.5 s.

**On a busy machine** add --mill-qos 25: the feeding thread otherwise waits for a core.

## Memory

One feeding thread takes about 2.2 to 2.7 GB of working room on the GPU and 0.1 to 0.5 GB for positions, with the
settings in run.sh. --mill-mem (MB, default 3000, 6000 in the scripts) covers both, for all threads together: when it is reached,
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

VLAST_PROF=16 in front of run.sh times each GPU program in one batch of 16 (a PROF line every 200 of those).

## Where things are

crates/gpu/src: step.metal (one tick of the game rules), chain.metal (what one batch does, in order),
sides.metal and ones.metal (lists of turns and last ticks), last.metal, mixed.metal (small mixed games),
cells.metal, duo.metal (whole games of two ticks). Rust side: last.rs, lines.rs, duo.rs; shim.m talks
to Metal. crates/bot/src/mill.rs: the thread that feeds it; mill/deep.rs: games of 3 ticks and more, with
bounds. crates/bot/src/bin/grow3.rs: the program.

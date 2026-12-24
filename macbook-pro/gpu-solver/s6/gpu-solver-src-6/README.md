# The solver that runs on the GPU, sixth version (Dec 22, 6:25 AM New York)

Commit e3b6fa1e0 on the Air's branch claude/air-whole-chip (not pushed). It gives exact worths of close fights when
both choose each tick without seeing the other's turn. The GPU does everything up to 2 ticks from the end; feeding
threads on the CPU lead the longer games, helper threads make lists of turns for them.

**New since the fifth version**
- **Two feeding threads on slow cores** are now what the scripts use (--mills 2 --mill-qos 9): all 108 positions at
  4 ticks in 217.2 s on the MacBook Air, against 271.3 s with one thread and 403.7 s for the fifth version on a busier
  Air. Each feeding thread worked 0.4 of a core.
- **CPU solvers beside the GPU** (--beside N) take positions from the easy end of the list, on the same tables, and
  hand one to the GPU after --beside-budget seconds.
- Positions can be read from files (--positions MAP=FILE,...).
- Shots aimed about 1,000 tiles away (some bots do that) stay on the GPU. Before, every pair of turns in such a
  position went to the feeding core.
- Larger shared tables in the scripts: 1 GB for last ticks (--one-bits 25), 2 x 512 MB for longer games (--near-bits 24).

**Checked:** 0 of 108 worths differ at 1, 2 and 3 ticks (CPU solver and earlier GPU runs), 0 of 108 at 4 ticks from the
earlier GPU runs, 0 of 88 from the CPU solver. 5 ticks: 0 of 34 positions differ from the CPU solver's shared answers so
far. All built-in tests pass.

## Build

    cd field-marshal
    cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3

Needs Rust and the command line tools (clang). The GPU programs are compiled when it starts: 4 to 17 s.

## Run

    cd set
    ./run.sh four                         # 108 positions to 4 ticks, two feeding threads on slow cores
    MILLS=1 QOS=25 ./run.sh one           # one feeding thread on any core
    ./split.sh                            # the CPU solver alone on 10 threads, then the GPU with 0, 4, 6 and 8 CPU
                                          # solvers beside it: which split is best on this machine
    ./known.sh five 5                     # 5 ticks: 148 of 741 positions with the CPU solver's worths (1: all of them)
    ./hard.sh h 1 8                       # 5 ticks: the first 8 of 323 columns positions the Air's fill gave up on

Every ten seconds a line goes to runs/NAME.err: how busy the GPU and the feeding core were, how many 2-tick games
were there at a time, and the memory in use. "differ" has to be 0.

## Memory

A feeding thread's working room on the GPU is about 2.2 to 2.7 GB with the full --mill-duos, --mill-misses and
--mill-most; the scripts divide those by the number of threads. --mill-mem covers that room and the positions held, for
all threads together (2.7 GB for each thread and 3 GB more in run.sh). When it is reached, positions that sleep are
dropped and worked out again if they are needed. The shared tables come on top (2 GB as set here).

## What to vary for a wider GPU (add to run.sh)

| Option | Now | What it is |
|---|---|---|
| MILLS=2 | 2 | feeding threads. An M1 Max has only 2 slow cores: try QOS=25 with 2 to 4 |
| SOLVES=32 | 32 (known.sh: 64) | positions at once for each feeding thread |
| --mill-duos | 8192 / threads | 2-tick games the GPU works on at once; each takes about 48 KB |
| --mill-misses | 32768 / threads | new positions one batch has room for, about 2 KB each, for each of the 5 batches |
| --mill-most | 262144 / threads | pairs of turns in one round |
| --mill-listers | 2 | helper threads for lists of turns, for each feeding thread |

**What limits it now:** the last few hard positions of a run give the GPU only 230 to 625 games at a time, so more GPU
cores do not shorten that part. At 5 ticks the feeding threads are the limit: the CPU leads every game of 3 ticks. Those
go to the GPU in the next version.

VLAST_PROF=16 in front of run.sh times each GPU program in one batch of 16 (a PROF line every 200 of those).

## Where things are

crates/gpu/src: step.metal (one tick of the game rules), chain.metal (what one batch does, in order),
sides.metal and ones.metal (lists of turns and last ticks), last.metal, mixed.metal (small mixed games),
cells.metal, duo.metal (whole games of two ticks). Rust side: last.rs, lines.rs, duo.rs; shim.m talks
to Metal. crates/bot/src/mill.rs: the thread that feeds it; mill/deep.rs: games of 3 ticks and more, with
bounds. crates/bot/src/bin/grow3.rs: the program.

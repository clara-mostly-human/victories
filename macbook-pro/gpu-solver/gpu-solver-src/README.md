# The solver that runs on the GPU (as of Dec 22, 12:55 AM New York)

Commit f9e3321ff on the Air's branch claude/air-whole-chip, based on c0df7260e. It gives exact worths of
close fights when both choose each tick without seeing the other's turn. The GPU does everything
up to 2 ticks from the end; one CPU core leads the games above that and feeds it.

**Checked:** 108 positions at 1, 2 and 3 ticks, every worth the same as the CPU solver's (c0df7260e).
**Not ready:** 4 ticks. The first 6 positions gave the CPU's worths, then the run stopped for lack of
room, and it was not faster than the CPU solver, which leaves out most turns by bounds. This version
also has c0df7260e's frost list, which misses throws that count from 4 ticks up, so do not fill
stores with it and do not use it for the 5-tick lists yet.

## Build

    cd field-marshal
    cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3

Needs Rust and the command line tools (clang). The GPU programs are compiled when it starts: 4 to 17 s,
not counted in the figures below.

## Run

    cd set
    ./run.sh first            # GPU solver, 108 positions, 1 slow core feeding, 32 positions at once
    ./cpu.sh cpu 10           # the CPU solver of the same program with 10 threads
    STEP=20 ./run.sh small    # 55 of the positions

run.sh prints positions a minute, how busy the GPU was, how long the core worked, then the worths
against cpu-108.jsonl ("differ" has to be 0; "other mix" is another equally good mix).

**On the MacBook Air (M5), other jobs running, the solver store fill frozen:** 108 positions, 1 slow core
193 a minute, GPU 59% busy; 2 slow cores 189, 59%; 1 core of any kind 197, 62%. On 55 of them, the CPU
solver with 10 threads did 62 a minute.

## What to vary for a wider GPU (add to run.sh)

| Option | Now | What it is |
|---|---|---|
| --mill-solves | 32 | positions at once for each feeding thread. Try 64, 128 |
| --mill-duos | 8192 | 2-tick games the GPU works on at once. Try 16384, 32768; each takes about 48 KB, so 8192 is 393 MB |
| --mill-trips | 5 | batches on their way to the GPU at once (at most 8) |
| --mill-rounds | 4 | rounds of the 2-tick games in one batch. Try 6, 8 |
| --mills | 1 | feeding threads (each has its own room on the GPU) |
| --mill-qos | 9 | 9: slow cores only. 0: any core. The M1 Max has only two slow cores, so try both |

With few positions the end of a run is thin (the last positions alone cannot fill a wide GPU). With
more positions at once, use STEP=5 for about twice as many; those have no CPU worths in the folder, so
make them with STEP=5 ./cpu.sh and compare the two files with compare.py.

VLAST_PROF=1 in front of run.sh prints the time of each GPU program at the end (the run is slower then).

## Where things are

crates/gpu/src: step.metal (one tick of the game rules), chain.metal (what one batch does, in order),
sides.metal and ones.metal (lists of turns and last ticks), last.metal, mixed.metal (small mixed games),
cells.metal, duo.metal (whole games of two ticks). Rust side: last.rs, lines.rs, duo.rs; shim.m talks
to Metal. crates/bot/src/mill.rs: the thread that feeds it. crates/bot/src/bin/grow3.rs: the program.

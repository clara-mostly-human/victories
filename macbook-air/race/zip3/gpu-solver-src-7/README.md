# The solver that runs on the GPU in waves, seventh version (Dec 23)

Sources only: `set/build.sh` builds it (Rust and Xcode's command line tools). It takes the place of version 6, which was found to be
faulty. Branch claude/air-whole-chip, commit 4d5cfc1f8.

It gives a floor and a ceiling for the worth of a position when both choose each tick without seeing the other's turn, and calls it
settled when the two are 0.07 hp apart or less (5 ticks).

    cd set
    ./build.sh
    ./cpu.sh ordinary1000.jsonl c1 10          # the CPU solver alone, 10 threads
    SCALE=3 ./run.sh ordinary1000.jsonl g1     # the GPU alone

**Never give it more memory than the Mac has.** SCALE=1 takes 7.9 GB, SCALE=2 12.6 GB, SCALE=3 should take about 18 GB (reckoned, not
tried). On the 16 GB Air SCALE=3 hung so that the memory did not come back when the program was killed. It now refuses more than 58% of
the Mac's memory in GPU buffers (VLAST_MOST_GB: less than that; the limit was tried on its own with small buffers, not in a whole run). Look at `memory_pressure` before a run: what other programs hold comes on top.

## Measured on the MacBook Air (M5, 16 GB), 5 ticks, all answers compared, 0 wrong

| List | CPU alone, 10 threads | GPU alone |
|---|---|---|
| ordinary1000 (random setups of the check5 list, columns) | 206 s, all solved | 162 s, 873 solved, SCALE=1 |

The 873 cost the CPU 435 thread-seconds, so the GPU is worth 2.7 CPU threads there. The Air runs setups on the CPU.

## Why a bigger GPU may do better

A round costs about 11 ms before any real work. With 1,000 positions in a round each costs 16 µs, with 5,000 6.6 µs. Fuller rounds need
more setups at once, about 30 MB each. That is what SCALE is for: 100 setups at once for each step.

What to look at: how many are solved in how many seconds, against `cpu.sh` on the same Mac. `runs/NAME.err` has a line for every solve
(`5 ticks: Went ...`: waves, gpu_ms, worked).

## Lists

- `ordinary1000`, `easy200`: random and easier setups on columns. `hard48`: the hardest; the CPU needs 51 s each on average.
- `*.known.jsonl`: answers to compare with; `run.sh` does it by itself. For ordinary1000 and hard48 they are the CPU solver's.

Not checked: SCALE above 2, other maps than columns with this version, more than 5 ticks (6 ticks ran, but filled the room of SCALE=1 after
5 to 7 of 24 setups).

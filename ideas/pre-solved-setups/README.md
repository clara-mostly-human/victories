# Pre-solved setups: one position, up to 12 ticks

The idea is in the [main README](../../README.md#pre-solved-setups-not-finished): find the pairs of placements that are worth hp with perfect play, and save the moves.
This folder has the first position solved deeply for it, and the solver changes that made it possible.

**The position** (`position.jsonl`): the columns map, fighters at (9,7) and (8,9), taken from tick 107 of a ladder game but with every cooldown ready, both at
130 hp, nothing in the air and no pads. All weapons are in, and only the hp difference counts.

## Result

The question is: the first side moves, the other sees it and answers perfectly, every tick. What is the least the first side can lose?

| Ticks deep | Least hp lost by the side that moves first | Seconds for this depth, 4 cores |
|---|---|---|
| 2 to 8 | 12 | under 1 at 6 ticks, 7 at 7, 50 at 8 |
| 9 | 12 | 20 |
| 10 | 17 | 64 |
| 11 | 17 | 370 |
| 12 | 17 | 2,541 (1,065 with a later, faster build) |
| 13 | not finished | stopped after about 4.5 hours; 17 had held against 296 of 14,917 answers |

So this placement is a setup worth 17 hp for the side that answers. The best first move is a step north, from 7 ticks on with a shot.
At 9 ticks and more only the "loses no more than this" half was solved.

When both sides choose at the same moment, as they do in the real game, the same position is worth about nothing at 5 ticks (0.15 hp). Deeper is not
known. A bot that plays from such a catalog has to allow for that.

36 other starts were solved to 6 ticks. With the fighters 5 or more tiles apart nothing is lost; closer ones cost the side that moves first 5 to 17 hp. None of
the 37 gives the side that moves first a sure gain.

## Shorter setups, already cataloged

Before this, setups were collected over 3 ticks: patterns of both fighters' tiles and cooldowns, taken from played games, in which one side makes sure of some hp
even with both choosing at once. That gave about 1 million patterns a map worth 12 hp or more, and 2 to 3 million worth 5 or more. In turns of new ladder
games where such a gain was there, the lists found it about 98% of the time. The programs are in `field-marshal/tools/setups` on the branch
`claude/project-thread-2jycam`, with a README; the lists are too large for this repository.

## What the whole catalog would cost

The columns map has about 41,900 pairs of placements once mirror images are taken out, 8,444 of them within 5 tiles. Going by the samples at 6 ticks, all of them
are about 23,000 times the work of this one. On 100 machines like the one used (4 cores) that is roughly 8 hours for 10 ticks, 4 days for 12 and
most of a year for 14. These are estimates.

## Files

- `solver.patch`: the changes to `grow3`, on top of commit `64ee1e7b1` (in the branch `claude/project-thread-2jycam`).
- `first-move-seen-2-to-12-ticks.jsonl`: a line for each depth. `d` is the depth, `sure_of` the hp the first side is sure of, `turn` its move.
- `first-move-seen-12-ticks-faster-build.jsonl`: 12 ticks again.
- `first-move-seen-both-bounds-2-to-8-ticks.jsonl`: the same with both halves solved, on one core: no first move loses less.
- `both-choose-at-once-5-ticks.jsonl`: both choosing at the same moment.
- `count-aims.rs`: a small program that counts how many different aims matter in this position.

## Running it

    cp -r ideas/pre-solved-setups /tmp/setups    # the older commit doesn't have this folder
    git checkout 64ee1e7b1
    git apply /tmp/setups/solver.patch
    cd field-marshal && cargo build --release -p marshal --bin grow3
    target/release/grow3 --situations /tmp/setups/position.jsonl --out /tmp/setups/out.jsonl --max 7 \
        --bound 1 --floors 1 --half 1 --helpers 4 --apart 5 --budget 600

That was checked again on 24 December: 7 ticks take about 14 seconds on 4 cores and give the 12 hp above. `--floors 1` asks the question above, `--half 1` solves only the "loses no more than this" half, and `--helpers` is the number of threads. From 10 ticks on it
is much faster to start from a value that holds: `KRAKEN="10:-17"` in the environment tries 17 first from 10 ticks on. A value that is slightly too good
costs half an hour or more. 12 ticks needs most of a 16 GB machine.

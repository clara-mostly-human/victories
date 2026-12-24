# Goal map and slam-threat material (evidence-review thread, 2026-11-19 evening ET)

Read-only analysis of replays. Nothing here touches bots, releases or experiments.
Data: the latest 700 games of our five search bots against bots rated 2480+, and 350 top-vs-top games, from replays/corpus.
All scripts read the repo through VICTRIS_ROOT (or $HOME/mnt/victris) and write to the current directory.

## What is solid

**Slam-threat rule** (`expo.mjs`, functions `reach`, `slamDir`, `expo`). A victim is under live threat at a tick when:
1. the attacker's repulsor cooldown is 0 and the attacker is not stunned;
2. the attacker can end this tick on a tile adjacent to the victim, using a move (if move cooldown is 0), a dash of up to 3 tiles (if dash cooldown is 0), or both;
3. from that tile, pushing the victim away hits a wall or blocked corner within 3 steps.

This flags 94 to 98% of all slams one tick ahead. Threat ticks: top bots hold it over us on 11.9% of all ticks, we over them on 6.1%. In two thirds of threat ticks one step by the victim removes it. Slam taken per threat tick: us 5.7%, top bots 8.0%.

**Stun accounting** (`combo.mjs`, `combo.py`, `combo2.py`). Per game against 2480+: outside stun windows we deal 118 and take 112; inside (5 ticks after a stun) we deal 36 and take 50. Stuns 1.77 on us, 1.34 on them. Win rate by stun difference: -2 12%, -1 24%, 0 42%, +1 57%, +2 81%.

**Dash use** (`dash.py`, needs combo.json and goal.json). We dash 10.6 times a game, 45% away from the opponent, 5% end in a slam. Top bots 7.4 times, 15% end in a slam. Near us they have dash and repulsor both ready on 56% of ticks, we on 38%.

## What does NOT work as a position forecast

`labels.csv.gz` has one row per fighter per third tick: file, tick, fighter, bot, cls (T top, U ours), map, position, opponent position, hp, flags (f_pad, f_behind, f_loaded, f_buffed, f_oppbuffed, f_ahead), a single situation, a rule-based goal tile (gx, gy; blank when none), and the true tile 5, 10, 20 and 40 ticks later.

`labels_eval.py` tests "walk toward the goal tile" against "stays put". Result for top bots (`labels_eval_top.txt`): the goal forecast does not beat stays-put at 5, 10, 20 or 40 ticks in any situation, except a small edge for "ahead" (2.82 against 3.00 at 10 ticks, straight-line) and "pad already up" at 40 ticks (4.22 against 4.85). Stays-put is off by 1.62 / 2.55 tiles (chebyshev) at 5 / 10 ticks, which matches the search thread's own baseline.

So the goal map describes events (for example 71% of top bots take a health pad within 80 ticks of first falling 25 behind, and 88% are within 2 tiles of a centre power pad at tick 21), but these state labels are too coarse to predict a tile. Top bots move 2+ tiles within 10 ticks two thirds of the time, mostly sideways. Note also the base rate: a leading top bot takes a health pad within 60 ticks 31 to 40% of the time, so "behind" only about doubles it.

## Files
- `labels.mjs`, `labels_eval.py`, `labels.csv.gz`, `labels_eval_top.txt`: labels and their check.
- `expo.mjs`: slam-threat rule and exposure counts.
- `combo.mjs`, `combo.py`, `combo2.py`: hits, stuns, where slams come from.
- `goal.mjs`, `goal.py`, `goal2.py`: event-level goal map (pads, trailing, leading, buff windows).
- `dash.py`: what dashes are used for.
- `phase2.mjs`, `phase3.py`, `phase4.py`: phases, buff windows, lead conversion.

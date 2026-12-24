Two and three GPU searches at once, each a process of its own (Dec 22 2026)

  bash run.sh REPO/field-marshal NETS_FOLDER OUT_FOLDER

on the branch claude/project-thread-xg7ap1 from commit 883a0bd1e on. Three parts (PARTS="same-0 turns" for some of them):
  same-0, same-12  every move of 450 ms and every wait of 100 ms begins at the same moment in all searches, the worst case.
                   14 cases, 20 moves each on three maps; hand-overs one by one, then 12 written down ahead. 9 minutes each.
  turns            450 ms on the clock, 450 ms waiting for the next tick, the searches 300 ms apart, so that the moves of one fall
                   into the waits of another as in play. 7 cases with and without the rule (below). 8 minutes.
Up to 5 GB, the GPU, 3 to 6 cores; the searches run at the live bots' priority (user interactive). NETS_FOLDER holds
arena-21.json, columns-21.json, pillars-21.json (the 512x256 ones). For less: `... OUT 10` (10 moves), a fifth number for the
room (600000).

table.txt has a line a case and map: new lines a move of A, B and C, in brackets the fewest a move got (so whether one
starves), the share of what the first case got alone, + the lines kept from before, + the lines while waiting, batches, how long the
core waits, how long the GPU was at work on its batches, the longest that a move went over its time.

THE RULE (crates/gpusearch/src/turns.rs; `s1` in a way here, `tree_pv_flow_turns` in the bot): the GPU takes batches in the
order they are handed over, so a search gets as much of it as it has lines waiting there. All searches have one small file in
memory. Each says there until when its move runs and how much hangs on it, and looks there with every batch:
  - while it only waits for its next tick and another is on the clock: 1 batch out, 512 lines waiting (else 2 and 2,048)
  - while it is on the clock and 40 more hangs on another's move: 2 batches out, 1,024 lines waiting
  - what hangs on a move: 100 for an opponent within 3 tiles, 60 within 6, 40 in sight, 25 for 5 ticks after; plus 50 for even or
    behind on hp, falling to 0 at 20 ahead (the first rules of the router for the cores)
An entry counts until the time it names, a second at most: a bot that dies or hangs holds nobody back after its move.

model.py is what is expected: one GPU that takes the batches one after the other in the order they were handed over.

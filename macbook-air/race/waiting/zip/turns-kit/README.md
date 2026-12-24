# 97 turns from foot-soldier's five lost games of v36, as a yardstick for the search

Air (M5), Dec 23 2026, 7:57 to 7:59 PM, the fifth game (g6382621) at 8:09 PM, one search a turn, 450 ms from an empty tree, foot-soldier's settings and lists (see the head of `turns.rs`), network isolation-c220-p200-a70.

- `turns-list.txt`: map, replay, our seat, tick. The position is the one before that tick's turns, played by the engine from the seed.
- `turns.rs`: goes into crates/gpusearch/examples. `gunzip -k games/*.gz`, then `turns NETS turns-list.txt OUT.jsonl 450 300`. It goes on where OUT ends. `TURNS_TABLE=1` prints the lists and tables.
- `turns/today.jsonl`: today's search (6945e4ea7). `turns/waiting.jsonl`: 65a12d4e1. `turns-read.py` sets them side by side.

Fields, all from our side: `said` the search's value; `solved` the table of the root's turns, solved (the 14 most searched turns of each side, all our own pushes and the turns really played; at least 300 lines a pair asked for, `few` counts pairs with under 75; pairs that end the game come from the engine); `free` the same table with each side's own shares of lines, independent of each other; `first_sure` what the most searched turn is sure of against the worst answer in the table; `played` / `answered` the turns really played and their share of the lines.

`met` (fifth game only): what the two turns really played are worth together, for us, by the same search. `null`: one of them wasn't on the list.

`mixways.rs`, `turns/mixways.txt`: four ways to choose the answers in the mix's table (`mixturn`), on the first 60 turns; what each mix is sure of against every answer. In that file `in the table` is not to be trusted (it is worked out after all pairs have lines), the numbers are.

What `solved` is not: the truth. The pairs are filled by the same search, so a fault further down is in it too, and the two searches give different `solved` values for the same turn. `said` minus `solved` only shows whether the root's value fits its own pairs.

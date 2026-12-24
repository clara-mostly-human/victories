# spy-master: shock-trooper v18 with the exact solver while the opponent is out of sight

Commit eb19079c (1f4a78bcf and one line in crates/gpu, so that the whole workspace builds): 40cca7a3a (v18's build, claude/project-thread-xrd2ll) with the solver merged in. The Air can't push, so it comes as one
patch against 40cca7a3a and your commit will have another number; the tree has to be 46974cd7f45faed0ae6345824558431164711c1b.

What it does: as v18 while the opponent is in sight. Out of sight one more core solves the next ticks exactly (up to 5) at the likeliest tiles
the opponent may be on, beside the GPU search and within the same 450 ms, and refuses those of our own turns that cost 1.5 hp or more, added
up over the tiles by their weights. The search goes on with the rest. On columns and pillars; not on arena.

New against the package of Dec 22, 7:48 PM (which is not to go in any more): the limit is 1.5 hp, it was 3; costs are known in steps of 0.5 hp;
an answer over 4 ticks counts by itself, where it needed 3 and 4 to agree, and over 3 the loss is often not in view yet. On 1,091 hidden turns
of 12 ladder games against songbird that changes 50 moves in place of 17.

## Build
    git fetch origin claude/project-thread-xrd2ll
    git checkout -b spy-solver 40cca7a3a
    gunzip -c solver-on-v18.patch.gz | git apply --index
    git write-tree                                         # 46974cd7f45faed0ae6345824558431164711c1b
    cd field-marshal && cargo build --release -p marshal --bin marshal

## Playbook
Shock-trooper v18's as it is, plus the 19 keys of `rule-settings.json`, all `store_...`, inside `default`. Outside `default`, or in an older
program, they are ignored without a word. The settings under `maps` stay as they are. Nothing else differs from shock-trooper v18, which has
to have `track_healing`, `tree_pv_fog_timers`, `track_shot_origin` and `track_unseen` on: the solver relies on all four.

    store_play true          store_miss "guide"       store_path ""       store_least 7      store_depth 7      store_bits 22
    store_guide 1            store_guide_hidden true  store_guide_seen false
    store_guide_own true     store_guide_twice true   store_guide_alone 4
    store_guide_hp 1.5       store_guide_fine 0.5     store_guide_ticks 5
    store_guide_lines 32     store_guide_line 0
    store_worked "/Volumes/Projects/victris/data/solved/spy-master"             store_worked_gb 5

## Networks
v18's own, nothing new: isolation-c100-p90 (columns 412e6ec9, pillars 22cb9b26, arena 6ace76b8) and wide for the processor.

## Checked
On the Air, with other jobs beside it, v18 with the solver against v18 without:
- Solver off (without the 19 keys): v18's own build and this one play the same games turn for turn at a fixed number of lines, 6 of 6 whole games on
  the three maps.
- Real program, ladder messages, 4 whole games on columns and pillars, 1,739 ticks, both thinking at once: 2 won, 1 lost, 1 drawn. (There the
  opponent was v18 before its second mend; the solver's side was exactly this package.) No lost move on either side after the first seconds.
  Over 520 ms: 19 moves with the solver, 16 without, the longest 605 and 595 ms.
- First seconds: a match that begins the moment the program starts, while it reads its networks, lost 1 or 2 moves in 2 of 3 starts with the
  solver and in 1 of 3 without. After 30 seconds of rest, as on the ladder: 4 starts, 20 seconds of match each, no move over 520 ms on either
  side. So please leave it half a minute between start and first match.
- Turns with the opponent out of sight, one game at a time: columns 521,000 lines a move with the solver and 529,000 without (175 and 172
  turns), pillars 131,000 and 138,000 (171 and 174 turns; another job had part of the GPU). Longest 469.7 and 466.4 ms.
- Memory in the 4 games: 1.36 GB at most, v18 0.82 GB.
- Tests: 119 of 119 passed before the merge with v18; the merged build's are running, the result comes by message.

How good the solver's changes are, measured on v12 with the older networks: in 32 games it changed 72 moves, all solved exactly afterwards: each
saved 4.1 +-2.1 hp over 5 ticks, 36 were better, 4 worse. Those games: 18 won, 13 lost, 1 drawn. Against v18 there is no score yet.

## Saving what it solves (on)
`store_worked` names the folder, `store_worked_gb` the size it may have; then nothing more is written until files are taken away. **Please check
that this is the mini's own disk and that the bot's user may write there; else put a local folder in.** The bot makes the folder itself; if it
can't, it plays on and saves nothing. One file a game, 3 to 9 MB, so 5 GB are some 900 games. It writes from a thread of background priority. "Find how to beat songbird"
owns the merging. A file is finished once the bot has begun a newer one.

## In the log
A turn on which the solver ran has `solver` in the session log: `ticks` solved, `ms`, `worth` in hp, `turns` asked about, `left` standing,
`changed` (the search's favourite was refused).

## Way back
v18's playbook on this program, or `"store_play": false` plays as v18 does (turn for turn, see above). Or spy-master's own release from before.

## Not tested
The mini itself: please time lines a move and moves that end late against shock-trooper v18 there, on turns with the opponent out of sight above
all, since these networks search on every one of them. The ladder. Games against v18 are under way on the Air, beside this.

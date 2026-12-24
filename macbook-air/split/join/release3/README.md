# spy-master: shock-trooper v18 with the exact solver while the opponent is out of sight

One commit, 899aa1dd, on 40cca7a3a (v18's build, claude/project-thread-xrd2ll). The Air can't push, so it comes as a patch against 40cca7a3a, and
your commit will have another number; the tree has to be b4d20ea66295475ad527f577d5e329172eaf2c7f. For a branch that already has v14's
solver (tree 46974cd7f45faed0ae6345824558431164711c1b) there is the small patch v14-to-this.patch. **For a branch that is
pushed to the public repository take the big patch on 40cca7a3a:** v14's tree and the small patch still hold two pieces of real games (tests/pad40.jsonl
and tests/tick32.json), which this commit no longer has.

What it does: as v18 while the opponent is in sight. Out of sight one more core solves the next ticks exactly (up to 5) at the likeliest tiles
the opponent may be on, beside the GPU search and within the same 450 ms, and refuses those of our own turns that cost 1.5 hp or more, added
up over the tiles by their weights. The search goes on with the rest. On columns and pillars; not on arena.

New against v14:
- **The solver stops 10 ticks after the opponent was last seen** (setting `store_guide_fog` 10; without it, or 0, as v14). In 12 ladder games
  gone through with v14's networks and settings, 1,301 hidden turns, it changed 5 moves up to 10 ticks, all 5 better, 7.3 +-4.8 hp each over 5
  ticks, and 2 later ones, both worse, one of them lost the fighter. The true tile is among the three guesses on 82% of the turns up to 3 ticks
  after losing sight, 57% up to 10, 40% up to 20, 22% later.
- **The log is right.** v14 left out `changed` wherever `ticks` was 0, so counts of changed moves from its log are too low.
- The tests hold made-up positions only, no pieces of real games.
- Off, and to stay off: `store_guide_alone_on` (a loss that only the 5th tick shows counts by itself): with v18's networks up to 10 ticks 21
  changes in place of 5, but over 6 ticks 12 hp in place of 13.

## Build
    git fetch origin claude/project-thread-xrd2ll
    git checkout -b spy-solver 40cca7a3a
    gunzip -c solver-on-v18.patch.gz | git apply --index
    git write-tree                                         # b4d20ea66295475ad527f577d5e329172eaf2c7f
    cd field-marshal && cargo build --release -p marshal --bin marshal

## Playbook
Shock-trooper v18's as it is, plus the 20 keys of `rule-settings.json`, all `store_...`, inside `default`. Outside `default`, or in an older
program, they are ignored without a word. The settings under `maps` stay as they are. Nothing else differs from shock-trooper v18, which has
to have `track_healing`, `tree_pv_fog_timers`, `track_shot_origin` and `track_unseen` on: the solver relies on all four.

    store_play true          store_miss "guide"       store_path ""       store_least 7      store_depth 7      store_bits 22
    store_guide 1            store_guide_hidden true  store_guide_seen false
    store_guide_own true     store_guide_twice true   store_guide_alone 4
    store_guide_hp 1.5       store_guide_fine 0.5     store_guide_ticks 5
    store_guide_lines 32     store_guide_line 0       store_guide_fog 10
    store_worked "/Volumes/Projects/victris/data/solved/spy-master"             store_worked_gb 5

## Networks
v18's own, nothing new: isolation-c100-p90 (columns 412e6ec9, pillars 22cb9b26, arena 6ace76b8) and wide for the processor.

## Checked
v14 (the times and games were not measured again: only the limit and the log are new), on the Air, with other jobs beside it, against v18:
- Solver off (without the keys): v18's own build and this one play the same games turn for turn at a fixed number of lines, 6 of 6 whole games on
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
- Tests: the whole workspace, 145 passed, 0 failed. The whole workspace builds.
- The limit and the log in the real program: one game of 513 ticks on columns against v18, a draw. The solver ran on 172 turns up to 10 ticks after
  losing sight and on none of the 114 later ones; every one of the 172 log lines says whether the move was changed (none was). No lost move on
  either side, longest hidden turn with the solver 475 ms.

How good the solver's changes are, measured on v12 with the older networks: in 32 games it changed 72 moves, all solved exactly afterwards: each
saved 4.1 +-2.1 hp over 5 ticks, 36 were better, 4 worse. Those games: 18 won, 13 lost, 1 drawn. Against v18 there is no score yet.

## Saving what it solves (on)
`store_worked` names the folder, `store_worked_gb` the size it may have; then nothing more is written until files are taken away. **Please check
that this is the mini's own disk and that the bot's user may write there; else put a local folder in.** The bot makes the folder itself; if it
can't, it plays on and saves nothing. One file a game, 3 to 9 MB, so 5 GB are some 900 games. It writes from a thread of background priority. "Find how to beat songbird"
owns the merging. A file is finished once the bot has begun a newer one.

## In the log
A turn on which the solver ran has `solver` in the session log: `changed` (the search's favourite was refused), `gives` (then: hp that one gives up
more than the best, over the guesses by their weights, at least), `depths` (ticks solved for each guess), `ticks` (the least of them; 0 often only
means that the last guess was not searched in time), `ms`, `turns` asked about, `left` standing. `worth` is what the position is worth in hp with
best play by both, not what the change saves. Turns more than 10 ticks after losing sight have no `solver`.

## Way back
v18's playbook on this program, or `"store_play": false` plays as v18 does (turn for turn, see above). Or spy-master's own release from before.

## Not tested
The mini itself: please time lines a move and moves that end late against shock-trooper v18 there, on turns with the opponent out of sight above
all, since these networks search on every one of them. The ladder.

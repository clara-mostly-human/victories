# spy-master: v12 with the exact solver while the opponent is out of sight

Commit deff0674: 4d29c1064 and the 95 commits of COMMITS.txt. The Air can't push, so it comes as one patch and your commit will have another
number; the tree has to be 0a64f835984ffd6ddd01191bf430bb05a75fadd5.

What it does: as v12 while the opponent is in sight. Out of sight one more core solves the next ticks exactly (up to 5) at the likeliest
tiles the opponent may be on, beside the GPU search and within the same 450 ms, and refuses those of our own turns that cost 3 hp or more,
added up over the tiles by their weights. The search goes on with the rest. Two picture switches go with it: the hidden opponent's weapon
waits and power-up come from the tracker (`tree_pv_fog_timers`), and a shot's origin tells where it stood (`track_shot_origin`).

## Games
Against the live v12 (its playbook and networks on both sides, 450 ms each, on the Air), under way since 7:48 PM, Dec 22: 1 won, 1 lost at 8:01 PM.
The score comes from the thread every ten minutes; 30 games are the aim.

All tests of this commit pass on the Air: 118 of 118 (gpusearch, engine, marshal).

What was played before and does not count as a comparison with v12: 32 games on the Air at equal time, 19 won, 12 lost, 1 drawn, both sides on
older networks (big-gpu-night) and settings (tree_pv_flow_out 3, 500,000 positions, no tree_pv_flow_waiting or _known).

Of the program, after the build that played those (b5c79399) came:
- 01079986: a rule of the solver's last tick put right (a repulsor that kills may push over a power pad too; 7 of 77,000 made-up games).
- 4bab437b and deff0674: the saver of solved positions, with a size cap. It writes in a thread of background priority.
- a628a8a6: `store_bits`, the size of the solver's tables as a setting (the games had 22 by an environment variable).

## Build
    git fetch origin claude/project-thread-xg7ap1          # has the base commit
    git checkout -b spy-solver-hidden 4d29c1064
    gunzip -c solver-hidden.patch.gz | git apply --index
    git write-tree                                         # 0a64f835984ffd6ddd01191bf430bb05a75fadd5
    cd field-marshal && cargo build --release -p marshal --bin marshal

4d29c1064 is eb086eb (v11's release), the search thread's test mends, and settings that are off. The patch holds 26,000 lines, most of them
the solver, its tools and the store of solved positions; what a bot runs with these settings is `guide.rs`, `storeplay.rs`, `window.rs`,
`onetick.rs`, and small parts of `policy.rs`, `tracker.rs`, `flow.rs` and `pvsearch.rs`. 

## Playbook
`spy-master.solver-hidden.json`: the live playbook as Infrastructure sent it (spy-master.v12-live.json) with the keys below and nothing else
changed; the folders are the mini's. An unknown key is ignored without a word, so take it with this program only.

    tree_pv_fog_timers true         track_shot_origin true
    store_play true                 store_miss "guide"        store_path ""  (no store of solved positions is opened)
    store_guide 1                   cores for the solver
    store_guide_hidden true         store_guide_seen false    (only while the opponent is out of sight)
    store_guide_own true            store_guide_twice true    (only our own turns; refused where two depths in a row refuse them)
    store_guide_hp 3.0              store_guide_ticks 5       store_depth 7      store_least 7
    store_guide_lines 32            store_guide_line 0        store_bits 22
    store_worked FOLDER             store_worked_gb 5

New settings that stay at their defaults, all off: tree_pv_fog_fire, tree_pv_unseen_frost, tree_pv_unseen_lead, tree_pv_flow_together 1,
tree_pv_flow_heavy 128, tree_pv_flow_armed 0, tree_pv_flow_turns "", store_own/misses/found/busy/searched "",
store_check_ticks 0, store_live_ticks 3, store_guide_further 0, store_guide_ahead/busy false, store_guide_end 0.

## Networks
v12's, unchanged: big-gpu-v11d (6ace76b8 arena, 17eaeed7 columns, 3abe1281 pillars; the Air's copies have the same sums) and, for the processor,
wide. The Air's wide, please compare: arena-21 72dbd02c426449767ac8..., columns-21 b42094e70fc4598ca6bd..., pillars-21 c28f47ee07c3ae1199b8...

## Cost
- Cores: one more fast core on turns with the opponent out of sight, none in sight. `store_guide` is the number of cores.
- Search: on the same turns the solver beside it took 1 to 2% of the search's lines on the Air.
- Memory of the real program with the live settings, one whole game on columns-21 (277 ticks), rising to its end: **1.84 GB, v12 as it is 1.41 GB
  in the same game: 0.43 GB more**. (With 500,000 positions in place of 1,200,000 it was 1.23 against 0.69 GB.) `store_bits` 21 takes 0.13 GB
  off that; the games are played with 22.
- Time a move in that game, both sides at once on the Air while it compiled: 307 ms on average, v12's side 311. At tick 18, while both programs
  still opened the GPU search, one move of each took 1.0 and 0.84 s and the first came too late; after that none took over 520 ms. A bot on the
  ladder has opened it before a match.
- An earlier build of the solver beside this search came through a rough connection (messages held back, 10 turns lost, 2 new hellos in the
  middle of a match). This one was not put through it again; nothing of it touches the connection.

## In the log
A turn on which the solver ran has `solver` in the session log: `ticks` solved, `ms`, `worth` in hp, `turns` asked about, `left` standing,
`changed` (the search's favourite was refused), `unasked`. In our games about 2 turns a game were changed. `"ticks": 0`: it had no answer in time
for all likely tiles; on the Air that was so on 48% of the turns with a hidden opponent. Clearly more than that: the machine is too busy for it.

## Saving what it solves (on)
`store_worked` names the folder, `store_worked_gb` 5 the size it may have: then nothing more is written until files are taken away. The playbook
has `/Volumes/Projects/victris/data/solved/spy-master`, beside the networks. **Please check that this is the mini's own disk and that the bot's
user may write there; else put a local folder in.** The bot makes the folder itself; if it can't, it plays on and saves nothing.

One file a game, about 6 MB, so 5 GB are some 800 games. One whole game gave 112,314 positions; 1,360 of them and 3,205 cases with other shots
in their place were solved anew, none was wrong. The time a move above is with the saving on. "Find how to beat
songbird" owns the merging; the format is in solved-one-game.md. A file is finished once the bot has begun a newer one. The cap was tried with 0.8 MB in a game of the real
program: the file stopped at 798,951 bytes and the game went on.

## Way back
spy-master v12's playbook on its own release. Saved files can stay. With this program `"store_play": false`, `"tree_pv_fog_timers": false` and
`"track_shot_origin": false` play as v12's settings do, but for one thing: under
`track_unseen` this program also takes from the zone damage shown how long a hidden opponent has been outside (11 lines in tracker.rs that v12's
release doesn't have). In the games both sides had it.

## Not tested
The mini itself: please time lines a move and moves that end late against eb086eb there, with the other bots running. The ladder.

# foot-soldier with a small network of the isolation self-play on columns

For a bot that searches on the processor alone. The program is the scout's of `isolation.md` with one mend, `09d62aa83` (no long first moves, see
below); with this playbook nothing of it runs on the GPU. Only columns changes: a 128x64 network, the size of the one it replaces, taught from lesson games in which each side saw only its own
view, and the settings it was taught under. The search decides every tick there, before the first sight (`tree_pv_open`) and however long the
opponent stays hidden (`tree_pv_fog_ticks` 1000), its guesses go on through our own dashes (`tree_pv_carry`), and hp, timers and pads of a hidden
opponent are worked out from what is shown (`track_unseen`), and what the pads it walks onto give it (`track_healing`), its guns' reload times and the tile it fired from (`tree_pv_fog_timers`, `track_shot_origin`), and a shot heard but covered by a pillar flies on in our picture (`track_heard_shot`). Pillars and the open map play as before.

**Network**, in a folder of its own on the mini, `/Volumes/Projects/victris/data/scout-nets/blind-small-a/`:

- `columns-21.json`: `isolation/small/small-a.json` of the shared folder, sha256
  `15730b4e21f5dcd0ca64c63cbea7b68f0f933c1b57697b9af53a2c5c6b013ef1`

`scout-nets/wide` stays the folder for the other two maps.

**Build** (on the Mac): `fleet release build --ref 09d62aa83`. Not the release the scout runs: it lacks the mend.
**Install**: the network, then `foot-soldier-blind.json` in place of foot-soldier's playbook, then `fleet deploy foot-soldier <release>`.
**Way back**: `fleet deploy foot-soldier r60-560bb83` with the playbook it had before. Nothing else is touched.

**Checked in the cloud:**

- With the new keys off, 6 whole games at 2,500 lines (two on each map) are turn for turn those of `cad296c2e`, the program quarter-master's branch
  has, which itself is `560bb8380` with switches that are off here.
- At 10,000 lines a move against foot-soldier as it is, each side from its own view: 135 won, 3 drawn, 62 lost, 68.3% +-6.7.
- At live size, 450 ms a move on one core of a cloud machine, against foot-soldier as it is: 37 won, 6 drawn, 21 lost, 62.5% +-10.1. That was with
  the program before the mend, whose first moves ran long; no game was lost on the clock, since the clock was only measured there.
- The clock, with the mend: a start whose longest hidden move took 1,316 ms before (seed 961003, two games, on a busy machine) now has none over 466 ms
  out of sight and 456 ms in sight; the 99% marks are 462 and 454 ms, as today's bot beside it (461 and 453). At 1,500 lines a move the program plays
  the same games with the mend as without.
- A match that begins within the first seconds after the bot starts can still have a few long moves (up to 0.8 s on the busy cloud machine): the aims
  are worked out on threads of their own from the start on, about 8 ms a tile and kind here, 7 s a map on one core. So start it a minute before it queues, or
  accept the first moves of that one match.

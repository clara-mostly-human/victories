# quarter-master: what a hidden opponent did, worked out from what is shown

r60-560bb83, the build quarter-master runs, plus one switch, `track_unseen`, off by default. With it the opponent's hp, its timers
and the pads it took while out of sight are worked out from what is told and shown afterwards (`Tracker::work_out`), in place of
the tracker's own guess. With the switch off the build chooses the same turns as r60-560bb83: three whole games of the bot against
itself at 1,200 lines a move, one a map, came out the same to the last turn.

**Second switch, `tree_pv_fog_timers`** (off by default): out of sight the search plays from up to three guesses at where the opponent
stands. Those came from its last search with the opponent's attacks taken out, so in all of them its guns were ready, though its shot
was in the air. Counted over 298 ticks out of sight in games against the build without the switch, the gun's reload time was right on
70% of the ticks; with it on 93% (the rest: it fired where we saw neither it nor the shot). The switch gives every guess the timers and
the power-up `track_unseen` has worked out. With it off nothing changes.

**Third switch, `track_shot_origin`** (in the code since December, off by default): a shot of the hidden opponent's that comes into view
carries the tile it was fired from. The opponent is held to the tiles it can have stepped to since. One tick after such a shot it stood
on that very tile in 8 of 8 cases, while the guesses gave it 33%.

`quarter-master.json` is quarter-master's playbook as it was, plus `"track_unseen": true`, `"tree_pv_fog_timers": true`, `"track_shot_origin": true` and the name `learned/wide+unseen+picture`.
Networks as they are (`data/scout-nets/wide`; sha256 72dbd02c.. arena, b42094e7.. columns, c28f47ee.. pillars). One core, 450 ms,
memory as before. No data file, no environment variable.

**Build** (on the Mac): `fleet release build --ref <commit>`, which runs the workspace's tests.
**Install**: this playbook in place of quarter-master's, then `fleet deploy quarter-master <release>`.
**Way back**: `fleet deploy quarter-master r72-da53bdf` with that commit's playbook, or take `tree_pv_fog_timers` and `track_shot_origin` out of the playbook.

# quarter-master: what a hidden opponent did, worked out from what is shown

r60-560bb83, the build quarter-master runs, plus one switch, `track_unseen`, off by default. With it the opponent's hp, its timers
and the pads it took while out of sight are worked out from what is told and shown afterwards (`Tracker::work_out`), in place of
the tracker's own guess. With the switch off the build chooses the same turns as r60-560bb83: three whole games of the bot against
itself at 1,200 lines a move, one a map, came out the same to the last turn.

`quarter-master.json` is quarter-master's playbook as it was, plus `"track_unseen": true` and the name `learned/wide+unseen`.
Networks as they are (`data/scout-nets/wide`; sha256 72dbd02c.. arena, b42094e7.. columns, c28f47ee.. pillars). One core, 450 ms,
memory as before. No data file, no environment variable.

**Build** (on the Mac): `fleet release build --ref <commit>`, which runs the workspace's tests.
**Install**: this playbook in place of quarter-master's, then `fleet deploy quarter-master <release>`.
**Way back**: `fleet deploy quarter-master r60-560bb83` with the old playbook, or take `track_unseen` out of the playbook.

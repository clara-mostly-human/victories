# 7 ticks before a hit, on the MacBook Air

What it answers: how much of the hp we lost at real hits was certain to be avoidable 7 ticks earlier. These are the
moments that ran out of 10 minutes on a cloud core.

Solver: d1d11015a, checked against the answers of 73ca0a30f at 2 to 7 ticks, inside e6b2ca5 of claude/project-thread-xrd2ll, plus `bin/rangeat.rs` (one moment, one answer).
Please don't swap in another one that has not been checked.

1. `sh run.sh try.list 1`  builds it (a few minutes), then one known moment. The line must have `"got_to":[7,0.0]`
   and `"why":"done"`.
2. `sh run.sh late.list 4 2500 3600`  the real run, in the background: 4 processes, 2,500 MB each at most, an hour each
   at most, from the top of the list. More processes are fine if JOBS x 2,500 MB stays under the free memory.
3. Answers: `air-7.jsonl`, a line a moment. Please copy it to the shared folder as
   `/mnt/project-files/solver-check/seven/air-7.jsonl` about every 10 minutes: the cloud takes the same list from the
   bottom and stops where the two meet. Stop with `touch stop`. Run step 2 again to carry on; finished ones are skipped.

`ended.log` names moments that passed the memory limit, `peak-kB.log` the highest memory of each.

Coming from the first package (range160-air): `touch stop` there, copy its `air-7.jsonl` into this folder, then steps 1
and 2 here. What is finished is skipped, and the worths are the same with either solver.

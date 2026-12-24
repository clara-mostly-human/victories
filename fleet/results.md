# What each release scored

One line for a change to how the bot searches or chooses a turn: `fleet duel` against the release that was live, and
`fleet speed` for both, on the Mac the release is for (see [README.md](README.md#the-speed-test-and-the-play-test)).

The made-up games that `fleet speed` takes its 180 positions from changed with the one search (their turns came from a program that is gone). Lines a move
from before and after do not compare: run both releases again.

| Date | Commit | What changed | Mac | Score against the live one | New lines a move, before and after |
|---|---|---|---|---|---|
| 2026-12-23 | 3b25137ab | quarter-master v15: open map network 90 on the Neural Engine, frost reach, whole list and dodge on columns and pillars, against v13 (9a7ccb570) | Mac mini M4, four live bots beside it | 8-3-1 in 12 | 215k (v13) to 214k (v15), -0.4% in the duel |

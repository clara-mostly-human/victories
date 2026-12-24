# Victris Arena bots

One directory per bot, named after the bot. Tokens live in `bots/<bot-name>` (gitignored, never commit).

- `foot-soldier/` — the first, exploratory bot (TypeScript, from the official starter). `strategy.ts` is the
  decision code, `bot.ts` the connection. It exists to learn the game and the ladder; the main bot will be
  written in a fast compiled language, because search depth inside the 1 s turn deadline is what wins.
- `field-marshal/` — the bots' program: a Rust workspace around an exact native port of the game engine, proven
  against ladder replay hashes and the official simulator. See `field-marshal/README.md`.
- `sim/` — the official simulator (0.82.2); `eval.ts` plays the current strategy against an earlier one
  (`sim/opponents/`) on both seats: `foot-soldier/node_modules/.bin/tsx sim/eval.ts 100`; `trace.ts` prints one
  game tick by tick; `ladder_stats.py <bot>` summarises recent ladder games. Note the simulator has only two
  spawn layouts per map, so against a deterministic opponent there are only about a dozen distinct games.
- `fleet/` — the tooling around the bots: shared results store, experiment plan, supervisor, release pipeline,
  replay collector and offline watchdog. See `fleet/README.md`; the tool is `fleet` (`field-marshal/crates/fleet`).
- `design-check/` — a Claude Code plugin that keeps a session on Mike's design. Every 15 steps the session has to name,
  in Mike's own words, what asked for each piece of its work; anything else locks its tools until Mike approves. Mike's
  words are not in this repository but in the project's folder, `design-check/mike.md`; without that file the plugin does
  nothing. Tests: `python3 design-check/tests/test_check.py`.
- `run.sh <bot-name>` and `deploy/` — how the TypeScript foot-soldier used to run. Retired on 2026-11-18: the
  name foot-soldier now runs the Rust bot as the fleet's canary (`fleet/README.md`). Do not run `run.sh foot-soldier`
  or `deploy/install.sh` again; they would start a second connection on the same token.

Every strategy change gets a new version number (`v2`, `v3`, …) so its rating is tracked separately.

## How a change gets in

`main` is what the bots are built from. Every change is a small pull request against it, one thing each, with a test
that fails without it.

- GitHub builds everything and runs the tests on each pull request (`.github/workflows/tests.yml`); `green` has to
  pass before it is merged. Merge with a merge commit: other work is built on the commits.
- A release is built from `main` only. What needs a real chip is one command on the Mac it is for:
  `field-marshal/tools/check-mac.sh NETS [MODELS]`.
- A change to how the bot searches or chooses a turn is judged by whole games against the release that is live, and its
  speed is measured: `fleet duel` and `fleet speed` ([fleet/README.md](fleet/README.md#the-speed-test-and-the-play-test)).
  The numbers go into [fleet/results.md](fleet/results.md).
- No new settings. An idea under test may have one temporary switch, off by default; when its games are in, it is
  built in or deleted, in a change of its own.
- The repository is public: no tokens, no networks but the small ones that the tests read, no games.

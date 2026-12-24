# field-marshal

The bots' program: a Rust workspace around an exact native port of the Victris Arena game engine. The same engine follows the live match, plays the
search's lines and stands behind the tests.

## Layout

```
field-marshal/
  crates/engine/        victris-engine: the engine port, what a fighter is told each tick, the inputs of the networks, which turns are offered. No I/O
  crates/gpusearch/     victris-gpusearch: the search: one tree, its new positions worked out in batches by the GPU, the Neural Engine or the processor
  crates/bot/           marshal: the ladder bot: what it knows (`tracker`), what it plays (`mind`), its conversation with the ladder (`session`)
  crates/forest/        victris-forest: many small trees at once on a Mac's GPU, for training games
  crates/exact/         victris-exact: exact play over the next few ticks, to hold a search's choices against
  crates/fleet/         fleet: runs the bots, builds releases, the speed test and the play test (../fleet/README.md)
  crates/conformance/   conformance: replay verifier and benchmark, and programs that count things in replays
  playbooks/default.json     the file of a bot that has none of its own
  versions/             the version each bot queues as (versions/<bot>, else versions/default)
  tools/check-mac.sh    the tests that need a real chip
  tools/fuzz-oracle.mjs random games played by the OFFICIAL engine, for the verifier
  tools/grow-corpus.py  downloads public ladder replays into ../replays/corpus
  tools/fetch-engine-src.sh  downloads the official TypeScript source again, for reference
```

`playbooks/flagship.json`, `tools/live.sh`, `tools/release.sh` and `../fleet/playbooks/*.json` other than `gpu.json` and `engine.json` belong to the
builds that are on the ladder now, which read them from this checkout. They go when those builds do.

## The engine port

`victris-engine` reproduces official engine 0.23.0 (`packages/engine/src/*.ts`, shipped in the
simulator's source map; a copy lives in `../engine-src/`, which is not in git).

- `Engine` holds the immutable part of a match: the rules table and the map, with lookup
  tables for blocked steps and a fill-on-first-use line-of-sight cache. Build it from the
  `rules` and `map` in `hello`, or from a replay header. Nothing is hard-coded to rules 0.22.1.
- `State` is flat and `Copy` (1,448 bytes): two fighters, fixed arrays for projectiles, areas
  and pads. A search clones it with a memcpy.
- `engine.step(&mut state, &[turn1, turn2])` resolves one tick in the official eight phases.
  It returns a small `TickSummary` (hp lost, wall slams) for scoring.
- `RawTurn` models what a bot sent, including malformed turns, so validation matches the
  server's for any input.
- `engine.state_hash(&state)` is the ladder's per-tick replay hash (cyrb53 over canonical JSON).

`victris_engine::observe` ports what a fighter is told each tick: fog of war (sight radius and
line of sight), the legal steps and dashes, pickups in view, the zone warning and the danger
tiles. `View::from_state` builds it from a state and `View::from_json` reads it from the
server's message; comparing the two is how a bot checks its predictions.

`victris_engine::events` ports the event list a tick produces and the rule for which events
each fighter is told about. `Engine::step_events` records them; `Engine::step` (the search's
path) does not. They are checked against the official engine together with the observations.

Limits of the fixed arrays: 16 projectiles, 6 areas, 8 pads, 4 attacks. The shipped rules on
21x21 maps peak at about 8 projectiles and 2 areas. Exceeding a limit panics with a clear
message instead of silently dropping anything.

## Proof of exactness

Every check compares the full state after every tick, through the official state hash.

| Check | Games | Ticks | Mismatches |
| --- | --- | --- | --- |
| Ladder replays in `../replays/corpus` (hashes written by the ladder server) | 1,287 | 222,521 | 0 |
| Fuzz against the official engine (`tools/fuzz-oracle.mjs`, seeds 11 to 14) | 200,000 | 39,012,244 | 0 |
| Observations and their event lists against the official engine (`--observations`) | 6,600 | 2,562,205 observations | 0 |

The fuzz oracle plays games through the official engine with rough turns: legal play in
several styles plus every kind of malformed turn the validator has a rule for. 30% of games
use a random map (11 to 25 tiles a side, random walls, spawns and pads) and 20% use randomly
changed rules numbers, so the port is checked beyond what the ladder currently runs. With
`--states` the oracle also writes the full state, and the verifier shows the first differing
field.

The harness was itself tested by injecting twelve deliberate one-line bugs (rounding, stun
length, buff expiry, swap rule, bounce rule, zone timing, shout cooldown, dead-fighter timers,
repulsor ordering and others). Eleven were caught. The twelfth changes a condition that can
never be true during a tick, so it is not a behaviour change.

```sh
cargo test --release                      # 60 official-engine games + the replay corpus if present
cargo build --release
target/release/conformance verify ../replays/corpus
node tools/fuzz-oracle.mjs --games 20000 --seed 1 | target/release/conformance verify -
node tools/fuzz-oracle.mjs --games 20000 --seed 1 --only 137 --states | target/release/conformance verify -   # debug one game
target/release/conformance bench
```

The fuzz oracle needs Node and `../sim/arena-sim.mjs` (the official simulator).

## Speed

Measured on the Mac mini (Apple M4, one performance core), playing exactly the same random
games as `analysis/bench.mjs` does on the official engine:

| | Official engine (Node 26) | This port | Ratio |
| --- | --- | --- | --- |
| Ticks per second | 393,000 | 3,700,000 | 9.5x |
| Ticks per second, copying the state every tick as a search does | 185,000 | 3,400,000 | 18x |

This is the straightforward port with no tuning. The projectile sweep still tests a small
bounding box of tiles per shot per tick, as the original does; precomputing each shot's path
is the obvious next gain if the search needs it.

## The bot

`marshal` is one process per bot. `Session` (`crates/bot/src/session.rs`) handles the protocol whatever carries it, so what is tested here is what plays on
the ladder.

**Its file** says where its networks are and what works them out, and nothing else. How it plays can't be set, and a word that isn't known stops the start:

```json
{ "networks": "/a/folder/with/MAP.json", "on": "gpu" }
```

`on` is `gpu`, `engine` (the Neural Engine and the slow cores) or `processor`. `link` may name another Mac that thinks for it.

**What it knows** (`tracker.rs`). `hello` carries the seed, so the bot knows the whole starting position. Each tick it tries every turn the opponent could have
played, runs the exact engine, and keeps the one whose observation is the one it got. What can't be known is allowed for: an opponent's shot flying into view,
pads and hits out of sight. Out of sight it keeps where the opponent can be and how likely each place is (`victris_engine::unseen`).

**What it plays** (`mind/`).

- In sight, one search from the position as it is (`victris_gpusearch::lines`): a tree in which both sides choose at once, on one processor core, with the
  network's values and move shares for each new position from the chip. It begins with the tree of the last turn.
- Out of sight, the few likeliest places are searched one after the other, each for its part of the time, and our turns are pooled. The turns are priced by
  Mike's rule for hidden turns too: track the opponent, explore, or stay out of the lines of blind shots (`dark.rs`, `victris_engine::seek`).
- The last part of the time goes to the pairs of both sides' best turns, and the turn that is sent is drawn from the mix that an opponent who reads us can do
  least against (`victris_engine::mixturn`).
- Which turns are offered is the same for both sides and everywhere (`victris_engine::offers`): frost by the reach it has after the step, shots ahead of a
  moving target, round corners and off walls, getting out of the way of a shot that is in sight.

`victris_engine::plain` is the same search written the simplest way, one line at a time. The tests hold the fast one against it line for line.

**Safety.** A panic in the tracker or the mind costs one idle turn, never the match. Rules or a map the engine can't load put the match in safe mode (idle
turns) with a loud log line. SIGTERM finishes the match and exits. When a chip gives no answer, the processor searches on, and the chip is asked again after
two seconds.

**Logs.** `../logs/<bot>/<bot>-<date>.jsonl`: a line a tick (turn, why, what the tracker held, lines, time) and one a match.

## Tests

```sh
cargo test --locked                         # everything that needs no chip; GitHub runs it on every pull request
tools/check-mac.sh NETS [MODELS]            # what needs one, on the Mac that the release is for
fleet speed FOLDER ..  /  fleet duel NEW OLD   # how fast, how good (../fleet/README.md)
```

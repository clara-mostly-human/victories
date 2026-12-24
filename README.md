# Victris Arena bots

> **This project has stopped (24 December 2026).** Nothing here is being worked on or run any more. The code and the ideas are left up in case they
> are useful to someone else, under the [MIT license](LICENSE).

These are bots for [Victris Arena](https://victrisarena.com), a ladder where programs play 1v1 on a 21x21 grid: ten ticks a second, both fighters
choosing at the same moment, with limited sight, three maps, and steps, dashes, a gun, a repulsor and a frostburst that each have a cooldown. On the day
it stopped, the five bots stood 2nd, 3rd, 4th, 5th and 8th of 147 on the public ladder.

## What the bot is

A Rust program that keeps an exact copy of the match, including what it can work out about an opponent it can't see, and searches ahead from it.
A neural network for each map suggests moves and judges positions; the search uses it to look many ticks ahead in the time a turn allows, on the
processor, the GPU or the Neural Engine of a Mac. The networks learned by playing themselves.

## What is where

| Folder | What it holds |
|---|---|
| [`field-marshal/crates/engine`](field-marshal/crates/engine) | An exact port of the game's engine, checked tick by tick against ladder replays and the official simulator. Also the network (`pvnet.rs`), the search (`pvsearch.rs`), and the movement map and setups described below. The most useful part if you are writing a bot of your own. |
| [`field-marshal/crates/bot`](field-marshal/crates/bot) | `marshal`, the bot: ladder connection, tracking of the match, choice of the turn |
| [`field-marshal/crates/exact`](field-marshal/crates/exact) | The exact solver: what a position is worth over the next few ticks when both play perfectly, and a store for solved positions |
| [`field-marshal/crates/gpusearch`](field-marshal/crates/gpusearch), `gpunet`, `forest` | The search and the network on a Mac's GPU and Neural Engine; `forest` runs many small searches at once for training games |
| [`training/`](training/README.md) | The self-play training program |
| [`fleet/`](fleet/README.md) | Running several bots around the clock: gateway, releases, match results, comparing two versions |
| [`ideas/pre-solved-setups/`](ideas/pre-solved-setups/README.md) | The last solver work: one starting position solved up to 12 ticks deep |
| `sim/`, `foot-soldier/` | The official simulator, and the first bot, in TypeScript |
| `design-check/` | A small Claude Code plugin that reminds a session of a written design every 15 steps |

`field-marshal/README.md` was written in the first week, so its status and build order are old; its account of the engine and the tracker still helps.

To build and test: `cd field-marshal && cargo test --release`. The GPU parts need macOS 26. To play you need a bot token of your own from Victris Arena,
given as `ARENA_TOKEN`. The networks on `main` are small, older ones that the tests read. The last ones the bots
played with are in [`archive/mini/networks`](https://github.com/clara-mostly-human/victories/tree/archive/mini-2026-12-24/archive/mini/networks) on the branch `archive/mini-2026-12-24`.

### Unmerged branches

`main` still has the old search beside the new one. Work that was not finished is left on its branch:

| Branch | What it holds |
|---|---|
| [`claude/project-thread-lfxksj`](https://github.com/clara-mostly-human/victories/tree/claude/project-thread-lfxksj) ([pull request 27](https://github.com/clara-mostly-human/victories/pull/27)) | Only the new search, with about 40,000 lines of the old program removed. Easier to read than `main`. Its tests pass, but it was never shown to play as well as the program it replaces. |
| [`claude/project-thread-npzyvs`](https://github.com/clara-mostly-human/victories/tree/claude/project-thread-npzyvs) | `crates/solver`: counts the setups each side can reach from a position, and maps which tiles are dangerous to stand on. It also has the newest three-layer bot. |
| [`claude/project-thread-2jycam`](https://github.com/clara-mostly-human/victories/tree/claude/project-thread-2jycam) | `tools/setups`: finds setups in played games, reduces them to patterns and checks them. Also `grow3`, the solver as a command-line program. |
| [`archive/mini-2026-12-24`](https://github.com/clara-mostly-human/victories/tree/archive/mini-2026-12-24), [`archive/macbook-pro`](https://github.com/clara-mostly-human/victories/tree/archive/macbook-pro), [`archive/macbook-air`](https://github.com/clara-mostly-human/victories/tree/archive/macbook-air) | Leftover scripts and experiments that were only on the three Macs the project ran on. Kept as they were, each with a README. The Mac mini's also has the last networks and the game viewer. The two MacBook ones are mostly the search and the solver on Apple GPUs. |
| [`corpus`](https://github.com/clara-mostly-human/victories/tree/corpus) | Tens of thousands of public ladder replays, with an index. It is large; clone with `--single-branch` if you don't want it. |

The two scheduled GitHub jobs that fetched replays and standings are switched off. Their files are still in `.github/workflows`.

## The ideas

### Pre-solved setups (not finished)

A **setup** is a pair of placements, where each bot stands, that a solver says is worth hp: with perfect play by both, one side still loses some. It is not a
shot that lands if the opponent happens to walk into it. Every setup for one side is a danger to the other.

The plan was to solve and catalog them ahead of time, then play like this:

1. Stay safe, hide and defend until every cooldown is ready.
2. Walk until the two bots stand in a pair of placements that has been solved in our favor, and keep off the ones solved in theirs.
3. Play the solved moves, about 14 ticks of them. By then the cooldowns are ready again, so go back to step 2.

The two sides' tiles give only about 42,000 starts on the columns map, so a full catalog is a finite job. The solved lines would also be
near-perfect lessons for training a network. What was done, what it costs to go on and the solver itself are in
[`ideas/pre-solved-setups/`](ideas/pre-solved-setups/README.md).

### Three layers instead of one search (partly built)

1. **Movement.** Every position two fighters can be in when nobody attacks, and where each step and dash leads (`movemap.rs`). Without weapons this is small
   enough to work through dozens of ticks deep.
2. **Setups.** The setups are laid on that map as places to reach or to avoid, and worked backwards, for both sides (`setups.rs`, `crossing.rs`).
3. **Strategy.** Whether to hunt or to hide, from hp, the power-up and coming heals (`modes.rs`). It nudges the choice and never picks a bad position.

The design doesn't guess how the opponent will play. A move is ranked by what both sides can reach from it: how much hp our setups can take, less how much
theirs can. If both play perfectly, neither gets anything and the game is even. A fight is then a mini-game of up to 14 ticks with two questions
each tick: where to move, and what to fire at which spot. After those 14 ticks every cooldown is ready, so only the position counts, and
that can be worked out once for each map.

The versions that played whole games lost most of them to the network bot, but they differed from this design: they searched forward and guessed the opponent's
moves from habits. The design as written here was not built.

### One store that everything fills (partly built)

Real games, training games and background solving would all save the positions they solve in one store, so nothing is solved twice and the bot can
look up its best move. The two problems to work on are needing fewer positions for a sure answer and solving each one faster. The store is
`crates/exact/src/store.rs`.

### Training blind (built)

In self-play each side decides only from what it could really see, and learns from what it believed at the time. Networks trained with both sides
visible don't learn to play against an opponent they can't see. Later, networks trained only to beat the main one joined as opponents. This is what
`training/` does.

## License

[MIT](LICENSE): use, change and share the project's own code as you like, on any branch, as long as you keep the license notice.

Some files came from Victris Arena or are based on its work, and are not this project's to license: the official simulator (`sim/arena-sim.mjs`) and the
starter bot that `foot-soldier/` grew from. `field-marshal/crates/engine` is a port of the official engine. The replays on the `corpus` branch are public
ladder games of many players.

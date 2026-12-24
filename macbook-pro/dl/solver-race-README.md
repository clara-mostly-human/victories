# MacBook Air's 5-tick costly runs: exact commands (Dec 22, 12:10 AM New York)

**Build:** `c4fbdf637`, plain CPU build (`cargo build --release -p marshal --bin grow3`), store VERSION 11, `--slabs 0`. Run under `nice -n 19`.

**1. costly/columns** (running since Dec 21, 11:52 PM New York; 36 positions from an earlier start at 11:45 PM are in the same store). Run in the columns folder (`columns.txt` + `games/`):
`grow3 --list columns.txt --ticks costly/columns.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads 6 --budget 60 --one-bits 24 --near-bits 24 --store columns5.store --store-min 4 --store-merge 3000000 --pairs 0 --out costly-columns5.jsonl`

**2. costly/arena, from the FRONT** (line 1 of `costly/arena.txt` onward; 5,737 lines, first line `g5704747_4bc77aca 268 60`). A cloud machine runs the same list from the END backwards into its own store. Run in the open-map folder (`arena-oldest-first.txt` + `games/`):
`grow3 --list arena-oldest-first.txt --ticks costly/arena.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads 6 --budget 60 --one-bits 24 --near-bits 24 --store arena5.store --store-min 4 --store-merge 3000000 --pairs 0 --out costly-arena5.jsonl`
- `--list` only says where to find the games: any list that holds all 434 open-map games does the same, and does not change the store. The order comes from `--ticks` with `--ticks-order 1`.
- Meeting point: the cloud machine posts how far it has got (the line of `costly/arena.txt` it has reached). The Air stops when its next line is one the cloud has done. A position solved by both costs time and nothing else: the merge keeps one record.

**3. Then every close position of columns:** the "5-tick fill of columns" command below (`--budget 20 --entries 3000000 --all-ticks 1`), on the same `columns5.store`.

**Merging the Air's and the cloud's stores:** the same build and the same flags (`--slabs 0`, `--max 5`, `--bound 1`, `--one-bits 24`, `--near-bits 24`) on both sides. Stop each solver at the end of a run so `X.store.log` is empty, then copy one store's files next to the other's under the next free numbers (`X.store.rN`, `.rN+1`, ...). "other worth" above 0 after that is a fault.

---

# 5 ticks, the positions just before our hits first (Dec 22, 12:10 AM New York): START HERE

**Solver: branch `claude/project-thread-zyoe7q`, commit `c4fbdf637`, store VERSION 11, with `--slabs 0`.** Checked at 4 and 5 ticks by the thread "Check solver against game rules", 0 different. It reads the 3-tick stores made by `c0df7260e` (same version, same answers up to 3 ticks), so nothing filled so far is lost.

**Lists: `costly/columns.txt` (4,600 positions), `costly/pillars.txt` (5,085), `costly/arena.txt` (5,737).** One line a position: game, tick, hp we lost in the five ticks from there. Each is exactly five ticks before a hit on us in one of our 1,317 games against songbird, so a 5-tick answer just sees that hit. Most costly first.

**Who:** MacBook Air: columns, then the open map. Store-bot thread's cloud machine: pillars.

`grow3 --list columns.txt --ticks costly/columns.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads N --budget 60 --one-bits 24 --near-bits 24 --store COLUMNS5.store --store-min 4 --store-merge 3000000 --pairs 0 --out costly-columns5.jsonl`

(`--list` = the full list of that map's games, `--ticks` = the costly list.) A position over 60 s keeps its 4-tick answer and is marked `stopped`. "other worth" above 0 is a fault: tell the thread at once. After that list: every close position of columns with the command below.

**Slow positions, good tests for the GPU solver at 5 ticks** (columns, our seat as in the game, cloud core seconds): g6244041_aea68a17 tick 120 (124 s, mostly mixed games two ticks from the end), g5843242_25129ad5 tick 120 (17 s, mostly yes/no bounds: 265,000 of them), g5651363_0066b350 tick 120 and g6214558_e33cf44d tick 280 (both over 170 s, not finished).

---

# 5-tick fill of columns (Dec 21, 11:55 PM New York): after the costly list

**Solver: branch `claude/project-thread-zyoe7q`, commit `c4fbdf637`, store VERSION 11, with `--slabs 0`.** It has every frost throw that can matter (needed from 4 ticks up). Checked by the thread "Check solver against game rules": 82 real and 315 made-up positions at 4 ticks, 0 different.

**MacBook Air: `columns.txt` at 5 ticks, all cores, a store of its own:**
`grow3 --list columns.txt --all-ticks 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 3000000 --threads N --budget 20 --one-bits 24 --near-bits 24 --store COLUMNS5.store --store-min 4 --store-merge 3000000 --pairs 0 --out columns5.jsonl`

- `--budget 20`: a position that needs more than 20 s keeps its 4-tick answer and is marked `stopped`; in a random sample that was 8 of 45. They are done later with a faster build.
- Do not finish it at any price: a faster build is coming within hours. Then: stop, keep the store and the jsonl, leave out the games already done, start again with the new build on the same store.
- "other worth" above 0 is a fault: tell the thread at once.

---

# Growth measurements at 4 and 5 ticks (Dec 21, 11:05 PM New York)

**Games:** `growth/columns.txt`, `growth/pillars.txt`, `growth/arena.txt` (4 games each, every 8th tick within 6 tiles): `--all-ticks 8 --maxdist 6`. The game files are in the `fill/` tars.

**What the ice list depends on** (`throws` in grow3.rs, on the branch soon; ice is listed from 4 ticks left on):
- the same things as the list of shots (`Aim`): the tile the thrower starts on, the tile its move ends on, whether that move is a dash, the other's tile, the ticks until the other can step and dash (a fighter that is recovering or stunned: until it is free again), whether the thrower's and the other's repulsor is ready (the thrower's: when), the ticks left;
- the map's walls: sight lines and range (7) from each tile the move can end on, and walls inside the ice;
- the thrower's own ice timer: ready or not.
- NOT the zone, NOT pads, NOT shots in the air, NOT ice already lying there, NOT hp.
(The list of shots does look at pads, power and hp in one place: `sooner_is_better` decides whether a shot that covers less than another is left out. The ice list has no such condition.)

---

# Every-shot fill (Dec 21, 10:15 PM New York): READ THIS FIRST

**Solver: branch `claude/project-thread-zyoe7q`, commit `c0df7260e`, store VERSION 11.** It tries every shot the rules allow. Every build before it left out shots, so its stores and `ref-24games.txt` / `ref-547.txt` are wrong and only good for comparison. Build: `cargo build --release -p marshal --bin grow3` in `field-marshal/`. No GPU build for this fill.

**Who does what (3 ticks, every position within 6 tiles):**
- cloud (thread "Find how to beat songbird"): `columns.txt`, then the open map games 301 to 434
- MacBook Air: `pillars.txt`, then `fill/arena-air.txt` (open map games 1 to 260)
- Mac mini: `fill/arena-mini.txt` (open map games 261 to 300)

**Command**, in the folder that holds `games/` (one new store file per list, never two solvers on one store):
`grow3 --list LIST.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --entries 1500000 --threads N --budget 90 --one-bits 23 --near-bits 22 --grade 7 --store NEW11.store --store-min 2 --store-merge 3000000 --pairs 0 --out LIST11.jsonl`

`--grade 7` also grades the real moves of both bots, one tick in 7; a line GRADE ALARM on stderr is a fault: tell the thread at once. When a list is done: `python3 compact.py LIST11.jsonl | gzip > LIST11.tsv.gz` and put that in `solver-race/fill11/`. A faster build with the same fingerprint may come while this runs: stop, keep the store, start again with it.

A line with a number below -0.05 in column 4 or 5 of the tsv is a fault (a real move that beats the "best" one): tell the thread at once. So is "other worth" above 0.

---

(older notes, for builds before the every-shot one)

# Solver race and sharing the fill (Dec 21, 9 PM New York)

**Use the newest solver**: branch `claude/project-thread-zyoe7q`, commit `a0bf36f5e` (Dec 21, 9:27 PM New York). Same answers as every build before it, about 30% less CPU time at 3 ticks and half at 4. It has the NEW FINGERPRINT: store VERSION 7. Stores made by older commits (VERSION 6 and before) are refused; start a new file.

Build: `cargo build --release -p marshal --bin grow3` in `field-marshal/` (plain CPU build).

## The race
- 24 open-map games, 547 positions (`g24.txt`, coming from the mini together with `cpu.txt` = the worth of every position at 1, 2 and 3 ticks).
- Arguments: `--list g24.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --store NEW.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --threads N --out OUT.jsonl` (the mini's exact line follows with the files).
- The game files must be plain text (`gunzip` them), one path a line in the list.
- The mini's numbers on 4 slow cores: 60 positions a minute with this morning's solver, 497 with 1a4e046a4 (CPU only), 538 with its GPU build. 865056079 is being raced now.
- Any worth that differs from `cpu.txt` by more than 0.001 is a fault: do not fill with that build.

## Sharing the fill
- Split by map: the mini goes on with the open map (407 games, newest first, 39 done at 8:48 PM). The Air takes columns, then pillars (`columns.txt`, `pillars.txt` in the mini's `data/az/store-fill/`). The two lists share no positions, so no work is done twice.
- If the Air is much faster it can also take the open-map list from the far end (oldest game first); the two meet in the middle. A position solved by both costs a little time and nothing else.
- Each machine fills its own store file. Never let two running solvers write one store.

## The game files (`fill/`)
Our bots' games against songbird up to Dec 21, 8:40 PM New York, taken from the `corpus` branch: `columns-games.tar` (443 games), `pillars-games.tar` (440), `arena-games.tar` (434 open-map games). The lists `columns.txt`, `pillars.txt`, `arena.txt` name them newest first; `arena-oldest-first.txt` is the open map from the far end, for the Air.

In an empty folder: `tar xf columns-games.tar && gunzip games/*.gz`, then run the solver from that folder with `--list columns.txt` (the lists hold paths relative to it).

## Merging two stores: yes
Both must have the same VERSION and come from the same commit's fingerprint. A store is a few sorted files (`X.store`, `X.store.r1`, `X.store.r2` ...) and `X.store.log`.
1. Stop the solver on the Air at the end of a run, so `X.store.log` is empty.
2. Copy each of its files next to the mini's store under the next free number: `songbird6.store.rN`, `.rN+1` ...
3. The next solver run on the mini finds them by itself; a record in both is kept once when files are merged. `other_worth` above 0 in the output means a fault in the fingerprint: stop and tell the thread "Find how to beat songbird".

The new fingerprint that was announced here is in `a0bf36f5e`: long fills can start now. It keeps about 90 records a position (before: 176).

Check before a fill: `ref-24games.txt` holds the known worths of all 24 games ('game tick seat worth1 worth2 worth3', 6,259 lines). Any that differs by more than 0.001 is a fault.

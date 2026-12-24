# Leftover work from the MacBook Air (December 21 to 24, 2026)

Experiments that never reached `main`: the exact solver and the search on an M5 GPU, the Neural Engine beside them,
movement on the GPU, and the scripts that built, timed and checked them. Nothing here is finished or kept up.

- The folders beside this file are scripts, patches and changed sources that were in no commit, under the paths they had.
  Paths and addresses are replaced (`/Users/me`, `192.168.1.X`), so scripts need editing before they run. A file whose
  content is already in a commit is left out.
- The commits below are parents of this branch's last commit: `git log HASH`, or `git switch -c NAME HASH`.
  Their hashes changed when build output was taken out; hashes named in their messages are the old ones.
- Recorded games, solved positions and trained networks are not here.

| Commit | What |
|---|---|
| c8a83e9a37 | accel-gpu-last-many-games: Last ticks: the chances of where their plans stand (wave_rest); the count of all shots at once by chances |
| 4d6188ae56 | accel-live-main: GPU: rest 2 seconds after a silence instead of 10, and never off for good |
| a38242ed4e | air-gpu-air-whole-chip: GPU buffers: never more than 58% of the Mac's memory together (not built or tested yet) |
| c02531913a | air-gpu-air-whole-chip-73e: gpu: whole lines of a table played, fingerprinted and looked up; a solver built on them (--mills) |
| 3e9e20b26b | air-gpu-air-whole-chip-a0b: grow3: the 1-tick answer from the last tick's table, not every pair played by the engine |
| 02145bd10c | air-gpu-air-whole-chip-bb8: grow3: last ticks worked out on the GPU for many solves that step aside while they wait |
| 86e330ba65 | air-gpu-air-whole-chip-old: WIP, not built: the last tick's key and lookup on the GPU |
| 3365b6fbd4 | movement-air-movement-gpu: movegpu onepass: end tables out to any distance, the ticks that keep a straight line closest, held against real games; --gone, --own-dash; how often a push is used, ready or not |
| 91eab7d328 | split-gpu-new-repo-core: gpusearch: lines may go down together, those at one position picking there one after another (FlowHow::together, 0 as before) |
| 3d49affec7 | split-gpu-new-repo-keep: gpusearch: moving the store together goes through only the positions that stay, and reads further ahead; the same result to the byte |
| 3bb6573564 | split-gpu-new-repo-keep-join: gpusearch: moving the store together goes through only the positions that stay, reads further ahead and counts without guesses; the same result to the byte |
| 2a33906f97 | split-gpu-new-repo-keep-new: gpusearch: moving the store together goes through only the positions that stay, and reads further ahead; the same result to the byte |
| 04ce3804ce | split-gpu-new-repo-layers: gpusearch: other ways to do the network's first two layers and the lists of turns, and an example that times them (nothing in use changes) |
| d571e931e4 | split-gpu-new-repo-lean: Search on the GPU: a second thread writes hand-overs down ahead of time, and the core only gives the word |
| cf828f833f | split-gpu-new-repo-match: gpusearch: matchgpu, whole games between two searches on the GPU with a fixed number of lines a move |
| f1ebb6a463 | split-gpu-new-repo-net: Merge commit 'e99f1b0e6' into claude/net |
| 885282b9d1 | split-gpu-new-repo-net-release: gpusearch: small batches have their own cut of layers 2 and 3, for measuring (GPUSEARCH_CUT=FEW1,FEW2,FEW3) |
| 034e2945ea | split-gpu-new-repo-neural-engine: gpusearch: a batch's network can go to the Neural Engine, with the GPU before and after it (off unless set up) |
| f89e1a1e6f | split-gpu-new-repo-neural-engine-2: gpusearch: a batch's network can go to the Neural Engine, with the GPU before and after it (off unless set up) |
| 66986a87ee | split-gpu-new-repo-onward: gpusearch: a stopped line may go on from where it was stopped when answers have come (FlowHow::again, 0 as before) |
| 544927ca9d | split-gpu-new-repo-reach-join: gpusearch: with the joined tree, what stays is found by going through the store in order (not used: the joined tree was dropped) |
| 842bdffd31 | split-gpu-new-try-head: gpusearch: a batch's network can go to the Neural Engine, with the GPU before and after it (off unless set up) |
| 63c730ef76 | split-gpu-new-try-onward: gpusearch: a stopped line may go on from where it was stopped when answers have come (FlowHow::again, 0 as before) |
| 4d8ce49111 | split-join-hid-solver-hidden: Tests: two networks of the engine's tests have the new fields, and the store's example is not run |
| 2f6c326e1c | split-join-repo-solver-first: Each turn's log line says what the solver did |
| 3a01227633 | split-join-w3-solver-halves: Merge the search in two halves (883a49d6c) under the solver beside the search |
| 899aa1dd06 | split-join-w4-solver-blind-nets: The exact solver beside the GPU search while the opponent is out of sight |
| eb19079c43 | split-join-w4-solver-blind-nets-steps: victris-gpu: a position read back from the GPU has no knowledge note (State::since) |
| 83c7525ca1 | split-live-batch-choice: cost: by way of choosing, the entry limit too |
| e7bfac6164 | split-live-cheap-line: pvsearch: a stopped line may pick again at its last position, and whole waves of lines (both off by default) |
| 5a77846fbe | split-live-fast-256: Search in batches: only as many stopped lines go as there is room for |
| 9c6ca06104 | split-live-main: field-marshal: GPU moves end on time without waiting for the last batch; networks up to 1024 wide |

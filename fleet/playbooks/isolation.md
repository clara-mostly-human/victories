# The scout with the isolation network on columns

spy-master's version 11 (`eb086ebae`, live since Dec 22) with these additions, each off unless the playbook turns it on. The crate of the GPU
search is version 11's, byte for byte, so nothing new runs on the chip but shots ahead of a moving target in the searches over guesses, which
the search at an opponent in sight has had since version 10.

| playbook key | what it does |
|---|---|
| `maps` | settings of one map, laid over the others when a match is played there |
| `track_unseen` | hp, timers and pads of an opponent out of sight are worked out from what is shown (da53bdfc0), and how long it has stood in the zone |
| `track_healing` | a hidden opponent gets what the pads it walks onto give (hp, power-up), in every guess for itself, and a pad seen empty that we did not take tells what it got. Without it an opponent that healed out of sight kept its old hp |
| `tree_pv_fog_timers` | every guess at a hidden opponent keeps what is known of its guns' reload times and its power-up, from shots and blasts in view; without it its guns count as ready |
| `track_shot_origin` | a shot that comes into view tells the tile its hidden shooter stood on |
| `tree_pv_carry` | the guesses at a hidden opponent go on while we can't act (our own dashes); without it each dash makes the bot forget them |
| `tree_pv_unseen_lead` | shots ahead of a moving target in the searches over guesses too |

`isolation.json`: columns with the network that taught itself in isolation (each side sees only its own view, 512x256 from blank). There the
search decides every tick: before the first sight (`tree_pv_open`) and however long the opponent stays hidden (`tree_pv_fog_ticks` 1000), as in
its lessons. The other two maps as spy-master, with its networks, plus `track_unseen`, `track_healing`, `tree_pv_fog_timers`, `track_shot_origin` and `tree_pv_carry`.

**Beside spy-master on one GPU:** a search gets GPU time by the lines it has waiting. This one has `tree_pv_flow_out` 1 and
`tree_pv_flow_waiting` 512 to spy-master's 2 and 2,048. Its store is 800,000 positions, about 0.9 GB.

**Networks**, in a folder of their own on the mini, `/Volumes/Projects/victris/data/scout-nets/isolation-c100/`:

- `columns-21.json`: `isolation/scout/columns-21-g100.json` of the shared folder, generation 100 of the self-play, sha256
  `412e6ec969034c71eac765ae023313056daf1d11d534b5a470827288013d1679`. Against generation 80, which the scout has played since Dec 22
  (`isolation/scout/columns-21-g80.json`, sha256 `0a1dc75f7e97ad3f96e5a2bad7960a88be1db95ddd1a87b0833a73faf8b29ebc`), both from their own view
  at 800 lines: 114 won, 16 drawn, 70 lost, 61.0% +-6.3. At 10,000 lines against the live columns network: 72.8% +-6.4 over 200 games
  (generation 80: 65.8% +-6.4)
- `arena-21.json` and `pillars-21.json`: copies out of `scout-nets/big-gpu-v11d` (pillars: sha256
  `3abe12815f2fd4fbc463b7d6935169be4304ab44293ab0d921ed3ddcf9dccb75`)

`scout-nets/wide` stays the folder for the processor on the other two maps.

**Build** (on the Mac): `fleet release build --ref 74027c25b`, which runs the workspace's tests. A later commit of this branch that only
changes this file is the same program.
**Install**: the networks, then this playbook in place of the scout's, then `fleet deploy <scout> <release>`.
**Change of network only**: the new folder, this playbook, a restart of the scout; the program stays 74027c25b.
**Way back**: the scout's own release and playbook from before (or the folder `isolation-c80` in `tree_pv_dir` and `tree_pv_gpu_dir`); nothing else is touched.

**Checked in the cloud, on the processor (no Mac at hand):**

- With the new keys off, 8 whole games at 600 lines (columns and pillars) are turn for turn those of version 11.
- The search on the GPU, with the processor in its place, decides every tick of a columns game under these settings (`tests/pvflow.rs`).
- By the ladder's clock, one second a turn, frames held up to 700 ms, 2.5 s stalls and repeated hellos: every game ended by the rules, no
  output that is not JSON, middle think time 458 to 470 ms on a busy machine. Turns were lost where the frame was held for about 500 ms or more
  or in a stall, and three at the start of the first columns game while the network was read; since 74027c25b it is read before the first match.
**Look at on the Mac after the start:** `gpu search: ... ready` in the log, the note `pv-gpu-flow-guess` on ticks out of sight on columns with
the lines they had, and spy-master's own lines a move while both play.

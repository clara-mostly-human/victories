# The scout with the isolation networks on columns and pillars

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
| `track_heard_shot` | the opponent steps into view and fires, and a pillar covers the shot: we are told of the attack, so the shot flies on in our picture. Without it that hit comes as a surprise (in about one training game of 40 on pillars) |
| `tree_pv_carry` | the guesses at a hidden opponent go on while we can't act (our own dashes); without it each dash makes the bot forget them |
| `tree_pv_unseen_lead` | shots ahead of a moving target in the searches over guesses too |
| `tree_pv_unseen_frost` | frost at an opponent out of sight, thrown at the wall or corner that the shots from cover are aimed at. Needs `tree_pv_corner_shots` and `tree_pv_wall_shots`. Without it the search never throws one there, and real opponents throw 1 to 2 a game at us |
| `tree_pv_unseen_lanes` | shots at every tile an opponent out of sight can be on after its own turn, past corners and off a wall, however far off. Needs `tree_pv_unseen_lead`. Without it there is only the shot at the tile it is believed to stand on now, and none where no line reaches that tile or it is further off than sight goes; about 40% of songbirdx_com's shots from out of sight are of those kinds |

`isolation.json` is 5c7c8a28c (generation 220 on columns) with the opponent's ages mended in the networks of columns and pillars (below), and nothing else
changed. 5c7c8a28c was shock-trooper's version 20 (Dec 23: 00434b5f7) with generation 220 on columns in place of 200, and nothing else changed. That was
spy-master's version 15 (ee898bbaf) with `tree_pv_unseen_lanes` on columns and pillars, which version 15's program
passes over, and nothing else changed. Columns and pillars have the networks that taught themselves in isolation (each side sees only its own view,
512x256 from blank). There the search decides every tick: before the first sight (`tree_pv_open`) and however long the opponent stays hidden
(`tree_pv_fog_ticks` 1000), as in their lessons. The open map as spy-master, with its network, plus `track_unseen`, `track_healing`,
`tree_pv_fog_timers`, `track_shot_origin` and `tree_pv_carry`.

**On the GPU:** `tree_pv_flow_out` 2 and `tree_pv_flow_waiting` 2,048, as spy-master and as in versions 17 to 19. Its store is 800,000 positions, about
0.9 GB.

**The opponent's ages** (`isolation-c220-p140-ages`, the switch is the folder). A network is told how long ago each side last saw the other and the pads, in
one place for the side whose view it is and in a second place for its opponent. The lessons teach the moves of the side itself only, so the opponent's
moves, which the search asks for with the second place filled in, were read through inputs no lesson had taught. In these files the second place has the
weights of the first (`PvNet::one_ages`), so the opponent's moves are asked the way they were taught. No program changes, on the processor or the chip.
In self-play the share given to what the opponent really did rises: standing still within 5 tiles on pillars, really 74%, was 43%, now 55%. The same network
with it against without it, 200 games each at 800 lines, both from their own view: columns 240 52.0% +-6.4, pillars 195 57.5% +-7.2. Not proven better, not
worse. These two files themselves have not played yet.
**Way back:** the folder `isolation-c220-p140` in the three places of the playbook, no other change.

**Networks**, in a folder of their own on the mini, `/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-ages/`. The files are
`isolation/scout/columns-21-g220-ages.json`, sha256 `577d2333ec905a53dea37a9af02bf735fbea0d40db462998abba59723cada491`, and
`isolation/scout/pillars-21-g140-ages.json`, sha256 `6bc0e6b4f830c4a1a895eeb911b15f564605c561d96e220609425988a5c8af46`, of the shared folder, and the same
`arena-21.json`. They were made from the files of `isolation-c220-p140/`, which are:

- `columns-21.json`: `isolation/scout/columns-21-g220.json` of the shared folder, generation 220 of the self-play, sha256
  `de314bc7b627895a622757ee1ac0e08fa712e0bb0e34da15d83c76a3d3d0e3df`. Taught with frost at an opponent out of sight since generation 177 and with the
  shots into its lanes since about 218. Against generation 180, both with the same search: 58.0% +-4.7 at 800 lines (400 games). Against the older
  live columns network at 800 lines: 85.0% +-7.0 (100 games). It takes the place of generation 200 (versions 15 of spy-master and 20 of
  shock-trooper), against which it has not played by itself. Generation 230 is level with 190 (52.5% +-4.6, 400 games), so 220 goes on
- `pillars-21.json`: `isolation/scout/pillars-21-g140.json` of the shared folder, the file of version 19, sha256
  `af0c2661a847d05339e6ee9099c3d309189d5f7bfb62b0fb887be5833ce9a4dc`. The newer ones are not clearly better: generation 170 against 140, both
  with the frost 51.2% +-6.7, 170 with it against 140 without it 52.8% +-6.6 (200 games each at 800 lines)
- `arena-21.json`: the file of versions 17 to 19, a copy out of `scout-nets/big-gpu-v11d`

**Frost at an opponent out of sight**, the same network with it against without it, 800 lines a move, both from their own view: columns 190
55.5% +-7.0 (200 games), pillars 169 57.8% +-6.6 (200 games), pillars 140 62.7% +-6.5 (200 games). The search on the chip has it as well: its kernels, run on
the processor, give the same moves as the search it is checked against (`tests/flow.rs`, `tests/kernels.rs`). On a chip it has not run yet: run
`cargo test --release -p victris-gpusearch --test metal` on the mini first, with these networks.

**Shots into the lanes of an opponent out of sight**, the same network with them against without them, 800 lines a move, both from their own view:
columns 200 55.2% +-6.7, pillars 170 59.8% +-7.2 (200 games each). The networks were never taught with them; the training games have them since
Dec 23 12:07Z. Against an opponent that has none but whose search expects them of us: columns 55.8% +-6.3, pillars 170 51.7% +-6.3,
hp +5.0 a game (200 games each).
The shots are added to the root's list by the same code for the processor and the chip (`pvsearch::lead_turns`), so nothing new runs on the
chip; with its kernels run on the processor it makes the same choices as the ordinary search, line for line, in 40 of 40 positions on columns
and 36 of 40 on pillars (39 of 40 there without them). In the engine every one of 12,609 such shots hits a fighter that stands where its turn takes it (`tests/pvnet.rs`).

**The other three settings**, with against without, 200 games each at 800 lines: `track_healing` columns 59.5% +-6.5, pillars 49.8% +-5.4; the other
two together columns 53.0% +-7.1, pillars 58.2% +-6.7; all three on the open map 50.0% +-6.9 (160 games).

`scout-nets/wide` stays the folder for the processor on the open map.

**Build** (on the Mac): commit 96a125c30 or later, for all the settings; an older program passes over those it does not know. Networks with 663 inputs need
249e0e4 or later.
**Install**: the networks, then this playbook in place of the scout's, then `fleet deploy <scout> <release>`.
**Way back**: `tree_pv_unseen_lanes` false, or spy-master v15's playbook and release (ee898bbaf); the networks and their folder are the same.

**Checked in the cloud, on the processor (no Mac at hand):**

- With the new keys off, 8 whole games at 600 lines (columns and pillars) are turn for turn those of version 11.
- The search on the GPU, with the processor in its place, decides every tick of a columns game under these settings (`tests/pvflow.rs`).
- By the ladder's clock, one second a turn, frames held up to 700 ms, 2.5 s stalls and repeated hellos: every game ended by the rules, no
  output that is not JSON, middle think time 458 to 470 ms on a busy machine. Turns were lost where the frame was held for about 500 ms or more
  or in a stall, and three at the start of the first columns game while the network was read; since 74027c25b it is read before the first match.
**Look at on the Mac after the start:** `gpu search: ... ready` in the log, the note `pv-gpu-flow-guess` on ticks out of sight on columns with
the lines they had, and spy-master's own lines a move while both play.

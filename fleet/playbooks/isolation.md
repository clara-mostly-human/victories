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

`isolation.json` is shock-trooper's version 18 (Dec 23) with generation 160 on columns in place of 140, 140 on pillars in place of 90, and `track_heard_shot`, which version 18's
program passes over. Columns and pillars have the networks that taught themselves in isolation (each side sees only its own view,
512x256 from blank). There the search decides every tick: before the first sight (`tree_pv_open`) and however long the opponent stays hidden
(`tree_pv_fog_ticks` 1000), as in their lessons. The open map as spy-master, with its network, plus `track_unseen`, `track_healing`,
`tree_pv_fog_timers`, `track_shot_origin` and `tree_pv_carry`.

**On the GPU:** `tree_pv_flow_out` 2 and `tree_pv_flow_waiting` 2,048, as spy-master and as in versions 17 and 18. Its store is 800,000 positions, about
0.9 GB.

**Networks**, in a folder of their own on the mini, `/Volumes/Projects/victris/data/scout-nets/isolation-c160-p140/`:

- `columns-21.json`: `isolation/scout/columns-21-g160.json` of the shared folder, generation 160 of the self-play, sha256
  `19c2acc22d010b1d02f3d60314def2634812dbf39a66a1f5c9f67240f0a0fefd`. Both from their own view and with every mend above, at 800 lines:
  against generation 120 60.5% +-6.7 (200 games), against 130 61.6% +-7.2 (160 games); 140 (version 18's) had 61.0% +-6.5 against 100. Against
  the live columns network at 10,000 lines: 90.0% +-7.5 (50 games; 140: 81.0% +-11.1, without the mends)
- `pillars-21.json`: `isolation/scout/pillars-21-g140.json` of the shared folder, generation 140 of the self-play, sha256
  `af0c2661a847d05339e6ee9099c3d309189d5f7bfb62b0fb887be5833ce9a4dc`. Both from their own view and with every mend above, at 10,000 lines:
  against generation 90 (versions 17 and 18) 64.5% +-10.3 (76 games, more under way). Against the live pillars network at 800 lines: 78.0% +-9.1
  (100 games; 130: 66.0% +-9.2)
- `arena-21.json`: the file of versions 17 and 18, a copy out of `scout-nets/big-gpu-v11d`

`track_heard_shot` needs a build of 9890ce307 or later; version 18's program passes over it.

**The other three settings**, with against without, 200 games each at 800 lines: `track_healing` columns 59.5% +-6.5, pillars 49.8% +-5.4; the other
two together columns 53.0% +-7.1, pillars 58.2% +-6.7; all three on the open map 50.0% +-6.9 (160 games).

`scout-nets/wide` stays the folder for the processor on the open map.

**Build** (on the Mac): commit 9890ce307 or later, for all the settings; an older program passes over those it does not know. Networks with 663 inputs need
249e0e4 or later.
**Install**: the networks, then this playbook in place of the scout's, then `fleet deploy <scout> <release>`.
**Way back**: version 18's playbook (5c83a5f25), its folder `isolation-c140-p90` and its release; nothing else is touched.

**Checked in the cloud, on the processor (no Mac at hand):**

- With the new keys off, 8 whole games at 600 lines (columns and pillars) are turn for turn those of version 11.
- The search on the GPU, with the processor in its place, decides every tick of a columns game under these settings (`tests/pvflow.rs`).
- By the ladder's clock, one second a turn, frames held up to 700 ms, 2.5 s stalls and repeated hellos: every game ended by the rules, no
  output that is not JSON, middle think time 458 to 470 ms on a busy machine. Turns were lost where the frame was held for about 500 ms or more
  or in a stall, and three at the start of the first columns game while the network was read; since 74027c25b it is read before the first match.
**Look at on the Mac after the start:** `gpu search: ... ready` in the log, the note `pv-gpu-flow-guess` on ticks out of sight on columns with
the lines they had, and spy-master's own lines a move while both play.

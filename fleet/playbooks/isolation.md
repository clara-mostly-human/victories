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
| `tree_pv_unseen_odds` | a step's shots at an opponent out of sight are first shared out by each one's odds to hit over the ticks it flies. 1: the opponent goes by the network's shares and never learns of the shot. 2: once the shot comes into its sight it gets out of the way if one step or one dash can. Needs `tree_pv_unseen_lanes`. Without it they are shared out by the tile the opponent goes to in this tick, whether the shot flies one tick or five |
| `tree_pv_frost_reach` | the frost's range is judged from the tile the turn ends on, as the game judges it. Without it it is judged from the tile the turn begins on: a step that brings an opponent 8 tiles off into range never has the throw on offer, and a dash out of range has one that the game does not take |
| `tree_pv_whole_list` | two kinds of turn the search never had on its list. A dash that brings a hidden opponent into view with the shot (or frost) at it, and the step onto the opponent's own tile, plain or with the repulsor: if it leaves we follow and push it, if it stays we stay beside it and push it all the same |
| `tree_pv_dodge` | in the search whoever sees a shot that would hit it where it stands gets out of its way, for either fighter: its shares go to the turns that still get it past every shot it sees, with that turn alone or with one step or dash more, if there are any (5% stay spread over all its turns). Without it the network's shares leave many such hits standing |
| `tree_pv_dodge_into` | with `tree_pv_dodge`: nor does it step or dash into the line of a shot it sees, where it could not get out again in time. Without it nearly half of the hits that are left in the search begin that way. Not in `isolation.json` |

`isolation.json` is spy-master's version 16 (c6cd49c22) with generation 200 on pillars in place of 140, in a folder of its own (e4d019dbc), and
with `tree_pv_frost_reach`, `tree_pv_whole_list` and `tree_pv_dodge` on columns and pillars.
(`tree_pv_unseen_odds` is off again: with columns 220 and pillars 140 form 2 was level with none, 46.8% +-6.9 and 50.0% +-6.6 over 200 games each.) Version 16 was
5c7c8a28c (generation 220 on columns) with the opponent's ages mended in the network of pillars (below), and nothing else changed. 5c7c8a28c was shock-trooper's version 20 (Dec 23: 00434b5f7) with generation 220 on columns in place of 200, and nothing else changed. That was
spy-master's version 15 (ee898bbaf) with `tree_pv_unseen_lanes` on columns and pillars, which version 15's program
passes over, and nothing else changed. Columns and pillars have the networks that taught themselves in isolation (each side sees only its own view,
512x256 from blank). There the search decides every tick: before the first sight (`tree_pv_open`) and however long the opponent stays hidden
(`tree_pv_fog_ticks` 1000), as in their lessons. The open map as spy-master, with its network, plus `track_unseen`, `track_healing`,
`tree_pv_fog_timers`, `track_shot_origin` and `tree_pv_carry`.

**On the GPU:** `tree_pv_flow_out` 2 and `tree_pv_flow_waiting` 2,048, as spy-master and as in versions 17 to 19. Its store is 800,000 positions, about
0.9 GB.

**The opponent's ages, mended on pillars only.** A network is told how long ago each side last saw the other and the pads, in one place for the side whose
view it is and in a second place for its opponent. The lessons teach the moves of the side itself only, so the opponent's moves, which the search asks for
with the second place filled in, were read through inputs no lesson had taught. In a mended file the second place has the weights of the first
(`PvNet::one_ages`), so the opponent's moves are asked the way they were taught. No program changes, on the processor or the chip: the switch is the file.
The same network with it against without it, 200 games each at 800 lines, both from their own view: pillars 140 60.8% +-6.6, pillars 195 57.5% +-7.2;
columns 220 45.5% +-6.7, columns 240 52.0% +-6.4 (together 48.8% +-4.6). So the scouts play it on pillars and not on columns.
**Way back:** the unmended pillars file, `isolation/scout/pillars-21-g140.json`.

**Networks**, in a folder of their own on the mini, `/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200/` (version 16 played
`isolation-c220-p140-mix`, the same but for pillars):

- `columns-21.json`: `isolation/scout/columns-21-g220.json` of the shared folder, generation 220 of the self-play, sha256
  `de314bc7b627895a622757ee1ac0e08fa712e0bb0e34da15d83c76a3d3d0e3df`. Taught with frost at an opponent out of sight since generation 177 and with the
  shots into its lanes since about 218. Against generation 180, both with the same search: 58.0% +-4.7 at 800 lines (400 games). Against the older
  live columns network at 800 lines: 85.0% +-7.0 (100 games). It takes the place of generation 200 (versions 15 of spy-master and 20 of
  shock-trooper), against which it has not played by itself. Generation 230 is level with 190 (52.5% +-4.6, 400 games), so 220 goes on
- `pillars-21.json`: `isolation/scout/pillars-21-g200.json` of the shared folder, generation 200 of the self-play, sha256
  `27161cf34a77d3378170eec8bcaded2a1eb17bc776fec7b0a395e4a83bc0a0f7`. The mend of the opponent's ages is already in it (`oneages` gives the same file back).
  Taught with the shots into the lanes since about generation 186 and from games at 6,400 lines a move since 191. Against the older live pillars
  network at 800 lines: 76.0% +-8.5 (100 games; generation 140 was in the same range). It has not played generation 140: Mike wants the ladder to tell
- before that `isolation/scout/pillars-21-g140-ages.json`, sha256
  `6bc0e6b4f830c4a1a895eeb911b15f564605c561d96e220609425988a5c8af46`: the file of version 19 (`pillars-21-g140.json`, sha256
  `af0c2661a847d05339e6ee9099c3d309189d5f7bfb62b0fb887be5833ce9a4dc`) with the mend. The newer ones are not clearly better: generation 170 against 140, both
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

**Shots at an opponent out of sight shared out by their odds to hit** (`tree_pv_unseen_odds`). The most searched shot had 2.5 times the first share of
the best one on offer, and as the search finds both equally good, more lines never put that right: played on by the exact rule, the most searched shot
hits 6 to 12% without the setting, 6 to 14% with 1 and 8 to 18% with 2. The same network with it against without it, 200 games each at 800 lines, both
from their own view: form 1 against none, columns 240 54.8% +-6.8, pillars 198 54.0% +-6.1; form 2 against form 1, columns 240 50.5% +-6.1, pillars 200
53.0% +-6.0. With everything the bot isn't told made up anew it plays the same game byte for byte, in both forms on both maps. Not played with the
scouts' own two networks, nor at more lines. Self-play has form 1 on both sides since 15:24Z and form 2 since 15:45Z on Dec 23, so the networks here
were not taught with it.
It runs on the processor, for the root only (`pvsearch::by_odds`), also where the chip searches: about 3 ms a guess on a cloud processor, for up to three
guesses a move, less for the later doublings of the lines, since each shot is worked out once. The chip makes the same choices as the ordinary search with
it (`tests/flow.rs`), and a whole columns game is decided on every tick (`tests/pvflow.rs`).
**Way back:** `tree_pv_unseen_odds` 0 or the line taken out.

**Turns that were missing from the search's list** (`tree_pv_frost_reach`, `tree_pv_whole_list`). Every attack that players really sent in 197 games on
the three maps against the list the search has at that position, the opponent's tile known: missing were the frost with a step or dash that brings
the opponent into range, the shot with a dash that brings it into view (44 sent, 26 hit; other shots at one out of sight hit 8%) and the repulsor with the
step onto its own tile (27 sent, 26 hit). songbirdx_com plays them 0.20, 0.88 and 0.24 times a game on columns, 0.64, 0.80 and 0.28 on pillars, our
bots next to never. With both settings the list has a frost at an opponent in sight exactly where the engine takes it (columns, pillars and the open map,
every turn from a drawn fifth of the tiles), every attack with a dash at one out of sight is one the engine takes, and the repulsor with the step onto its
tile hits it whatever step it makes itself (`tests/cornershot.rs`). The chip's own code has the same lists (`tests/kernels.rs`) and makes the same
choices as the ordinary search with them (`tests/flow.rs`); a whole columns game is decided on every tick (`tests/pvflow.rs`).
The same network with against without, 200 games each at 800 lines, both from their own view, columns / pillars / open map: the frost's range alone
(columns 246, pillars 203, open map 28) 47.8% +-7.1 / 52.0% +-5.9 / 54.2% +-6.8; `tree_pv_whole_list` alone (247, 204, 30) 59.8% +-7.0 / 51.5% +-6.8 /
54.5% +-6.5; both 55.8% +-6.6 (hp +7.9 a game) / 52.2% +-6.3 / 51.0% +-6.7. The scouts' own networks with
both (each side with `tree_pv_unseen_odds` 2): columns 220 58.0% +-7.2 (hp +5.1), pillars 140 52.2% +-5.9 (hp -1.2), the open map's 49.5% +-6.1 (hp -3.2),
so the open map is left as it was. The same with that setting off, as here: columns 220 51.5% +-6.6 (hp +1.8), pillars 140 54.8% +-6.8 (hp +4.0); both
sets together columns 54.8% +-4.9, pillars 53.5% +-4.5 (400 games each). How often they play the three a game, over 48 games at 6,400 lines: columns 0.15, 0.75 and 0.09, pillars 0.40, 0.68 and 0.16.
None of these networks had been taught with them; self-play has both on both sides since 16:44Z (pillars, open map) and 16:48Z (columns) on Dec 23.
With everything the bot isn't told made up anew it plays the same game byte for byte, on all three maps.
A line of the search costs up to 8% more on a processor (4,000 lines at positions of real games). The time a turn is the playbook's, as before.
On the chip 7b186c03a had about 0.85 of the lines on columns. Since then a dash has a shot or a frost only where its last tile really sees the other: in real games of songbirdx_com
the ones past a corner or off a wall after a dash hit 16 times in 400 games, and they made the list out of sight longer on every line. Turns on the list, both settings
off, on as in 7b186c03a, on now: columns out of sight 18.0, 21.4, 19.5; pillars 20.1, 24.4, 22.7; in sight on is one turn shorter than off on both.
**Way back:** the two lines taken out.

**Getting out of the way of a shot** (`tree_pv_dodge`). Every gun shot sent in sight in 69 real games of the scouts with songbirdx_com, played on from the tick
it was fired with the target moving by the network's shares (what the search counts on until a position has had many lines), against what became of it:

| | shots | really hit | by the shares | with the rule |
|---|---|---|---|---|
| pillars, ours at it | 775 | 29.5% | 37.8% | 31.9% |
| pillars, its at us | 683 | 38.2% | 48.0% | 40.6% |
| columns, ours at it | 655 | 31.6% | 41.2% | 35.2% |
| columns, its at us | 615 | 39.7% | 52.3% | 41.5% |

(+-3 to 4 points each.) So the search thought too well of a shot at one who can still get away, most of all with the dash ready (pillars 17.6% real, 26.7% by the shares,
19.0% with the rule) and from 5 tiles on (6.3%, 21.1%, 13.5%), and feared the other's shots too much. The rule is worked out at every position the search
opens, and only where a shot in sight would hit: half a microsecond there on a processor. The chip's own code gives the same shares as the ordinary search
(`tests/kernels.rs`, 2,400 such positions in games of drawn turns on the three maps) and makes the same choices (`tests/flow.rs`).
The same network with it against without it, 200 games each at 800 lines, both from their own view: columns 240 48.5% +-5.9, pillars 200 52.5% +-6.1: level. In
those games hits taken on purpose fell from 39 to 7 (columns) and from 28 to 4 (pillars) in 24 games. Self-play has it on both sides since 18:02Z on Dec 23 (columns, pillars). The scouts' own two networks with it:
columns 220 49.0% +-4.7, pillars 200 52.5% +-4.6 (400 games each): no worse, not a proven gain. Nothing measured on the open map, so it is off there. It does not make the search step
in as it shoots: at 306 turns of real games at 3 to 4 tiles on pillars the search does the same with it as without.
**Way back:** the line taken out.

**The other three settings**, with against without, 200 games each at 800 lines: `track_healing` columns 59.5% +-6.5, pillars 49.8% +-5.4; the other
two together columns 53.0% +-7.1, pillars 58.2% +-6.7; all three on the open map 50.0% +-6.9 (160 games).

`scout-nets/wide` stays the folder for the processor on the open map.

**Build** (on the Mac): the commit that adds `tree_pv_dodge` or later, for all the settings (7b186c03a for all but that one); an older program passes over those it does not know. Networks with 663 inputs need
249e0e4 or later.
**Install**: the networks, then this playbook in place of the scout's, then `fleet deploy <scout> <release>`.
**Way back**: spy-master v16's playbook and its networks' folder `isolation-c220-p140-mix`; the release stays; `tree_pv_unseen_lanes` false, or spy-master v15's playbook and release (ee898bbaf); the networks and their folder are the same.

**Checked in the cloud, on the processor (no Mac at hand):**

- With the new keys off, 8 whole games at 600 lines (columns and pillars) are turn for turn those of version 11.
- The search on the GPU, with the processor in its place, decides every tick of a columns game under these settings (`tests/pvflow.rs`).
- By the ladder's clock, one second a turn, frames held up to 700 ms, 2.5 s stalls and repeated hellos: every game ended by the rules, no
  output that is not JSON, middle think time 458 to 470 ms on a busy machine. Turns were lost where the frame was held for about 500 ms or more
  or in a stall, and three at the start of the first columns game while the network was read; since 74027c25b it is read before the first match.
**Look at on the Mac after the start:** `gpu search: ... ready` in the log, the note `pv-gpu-flow-guess` on ticks out of sight on columns with
the lines they had, and spy-master's own lines a move while both play.

## The open map's own network (`isolation-open.json`)

`isolation.json` with the network that taught itself on the open map (arena-21, generation 90, from blank since Dec 23 13:36Z, each side taught from its own view only)
in place of the big network of version 11, and the settings of its lessons on that map: `tree_pv_open`, `tree_pv_unseen_lead`, `tree_pv_fog_ticks` 1000, `tree_pv_unseen_frost`,
`tree_pv_unseen_lanes`, `tree_pv_frost_reach`, `tree_pv_whole_list`, and `tree_pv_fog_maps` with arena-21 in it (without that line the hand rules decide out of sight there).
`tree_pv_dodge` is not on there: neither measured nor taught on that map. Shots past corners stay off there (`tree_pv_corner_maps`), as in its lessons.
Folder on the mini: `/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200-a90/`, with the columns and pillars files of `isolation-c220-p200` and

- `arena-21.json`: `isolation/scout/arena-21-g090.json` of the shared folder, sha256 `f48075e0c687d60b49a84027c91f51bd7e84f1fcac6d74f476d9198f5ea10a2c`. `oneages` gives the same file back.
  800 lines a move, each from its own view: against generation 60 67.4% +-4.0 (400 games, the settings of its lessons), against the network of version 11 67.0% +-8.7 (100 games; 80 had
  62.5% +-9.1 in as many). Against 80, as the scouts play, 51.5% +-9.4 (100 games): ten generations apart is less than so few games can show.
- the same three networks for the Neural Engine (only read with `tree_pv_flow_engine`, which this playbook does not have): the three folders `MAP.whole.v512.mlmodelc` of
  `gpu-search/engine/ane-c220-p200-a90` of the shared folder go beside the `.json` files. Made with `tools/nine_models.py` from `ane-c220-p200`; columns and pillars are the same files as there.
- Before it generation 80 (`isolation-c220-p200-a80`): `isolation/scout/arena-21-g080.json`, sha256 `557d41476b1649408a4ef0da31f439e36736ee02796ab906c4ed9e1b8ba8c7d1`. `oneages` gives the same file back.
  800 lines a move, each from its own view, as the scouts play: against generation 70 54.5% +-5.6 (300 games), against 50 60.5% +-4.6 (400 games), against the network of version 11
  62.3% +-4.9 (300 games).
- Before it generation 70 (`isolation-c220-p200-a70`): `isolation/scout/arena-21-g070.json`, sha256 `80066c95db0b2f84e698f23663f48387316df770562573763cf4faacf7081940`. The mend of the opponent's
  ages is already in it (`oneages` gives the same file back). Its lessons since generation 60 are made as on the other two maps (the newest 4,000 games once, the value from the next 20 ticks).
  800 lines a move, each from its own view: against generation 50 61.2% +-6.8 (200 games), with 10,000 lines 65.6% +-15.9 (16 games);
  against the network of version 11 62.2% +-6.2 (200 games; on 100 starts that all three played, 70 had 61.5%, 50 57.0% and 60 44.0%).
- Before it generation 50 (`isolation-c220-p200-a50`): `isolation/scout/arena-21-g050.json`, sha256 `fca073d9f7c42f3b7485c9b182d80bd4461b0c1399910ec57adcb93b3074cedc`.
  Against the network the scouts play there (the big one of version 11, played as the scouts play it), 800 lines a move, each from its own view: 57.5% +-6.6 (200 games,
  hp +1.2 a game). Generation 40 had 45.0% +-8.9, 30 45.5% (100 games each, an older version of the search). Generation 208 on pillars is level with 200 (49.0% +-6.5, 200 games), so 200 stays there

It is the network for the processor there too (`tree_pv_dir` in the map's section). Checked in the cloud with this playbook as it is, the processor in the chip's place and without the chip:
whole games on the open map, every tick decided by the search, no turn the engine did not take (`tests/pvflow.rs` has such a game now).
**Way back:** `isolation.json`.

## The mixed final move (`isolation-mix.json`)

`isolation.json` with `tree_pv_mix` 0.07 on every map, and `tree_pv_mix_read` 0.7 on pillars and the open map, for any build from 48068d8 on. Both sides move at once, so a turn that is always sent can be
read. With the opponent in sight the last 7% of the move (31 ms) go to the pairs of our six most searched turns and the opponent's six, and the best answers to our first three.
The small table is solved as a game. Where an opponent that knew our most searched turn could take 0.05 or more (results run from -1 to 1, so 2.5 points of the chance to win), the
turn is drawn from the solution; elsewhere the most searched one is sent as before. A turn is never drawn where a pair has fewer than 250 lines.

- An opponent with our own network that works out our next turn (columns 220, 800 lines of reading, same starts with and without the mix): it wins 81.3% of 75 games against us without it
  and 39.3% with it at 3,200 lines a move, 83.0% and 65.5% of 100 at 800
- Pillars and the open map (generation 50), the same reader at 800 lines: 84.0% to 60.0% (100 games on the same starts), 87.9% (99 games) to 67% (58)
- Against the same bot without it, 3,200 lines a move: columns 52.4% +-8.0 (143 games), pillars 44.3% +-7.4 (159), the open map with the scouts' older network 44.5% +-10.3
  (82). Pillars with `tree_pv_mix_read` 0.7: 53.8% +-10.9 (79), so that is what it plays there. On the open map 0.7 had not been played when this was handed over (Dec 23, 3:36 PM New York).
  With only 25 lines a pair the mix lost (29% of 40 games on pillars): hence the 250
- On the mini beside five bots (mix-and-lists-43e5fcf3b.txt in the shared folder): 5% fills 77 to 90% of the pairs to 1,000 lines, 10% all of them; latest move 4 and 10 ms over time

| playbook key | what it does |
|---|---|
| `tree_pv_mix` | the share of the move's time or lines held back for the pairs; 0: off |
| `tree_pv_mix_gain` | drawn from what gain on (0.05) |
| `tree_pv_mix_lines` | lines for each pair (1,000); under a quarter of them for any, nothing is drawn |
| `tree_pv_mix_read` | how far to count on being read (1: always). Below 1 a drawn turn has to do well against the opponent's usual turns too |

**Look at after the start:** the tick log's `"mixed": [gain, share of the most searched turn, turns to choose from]`, there only where a turn was drawn: about 5 to 15% of the ticks in
sight; and dashes and repulsors a game, which should stay where they were.
**Way back:** `isolation.json`.

## The hidden-step rule on columns (`isolation-open-steps.json`)

`isolation-open.json` with one line more in the section of columns-21: `unseen_open`, the folder with the lists of winning setups and, after the `@`, the mark of the list
of 5 hp and more. Out of sight of the other the search chooses as before; then its turn is changed where another way over the next five turns is at least 1 hp less open to
a setup of the lists, a shot from where we can't see or a frost, and the better one with what the search says of both. Our own pushes stay, and a pad is only ever a
reason to stay with the search's turn (`crates/bot/src/dark.rs`, `closed`; `crates/engine/src/route.rs`). Pillars and the open map have no such line: nothing changes there.
Program: the commit that adds this playbook or later. An older one passes over the line.

Folder on the mini: `/Volumes/Projects/victris/data/scout-nets/setups/`, with two files from `setups/` of the shared folder (140 MB together):

- `columns-12hp.pack`: sha256 `f7ed5a030c0abb5956a73bd14e82556c71dd4f8826d893c99f442ab333f3637f`
- `columns-5hp-dec23b.pack`: sha256 `d4b6e9312fadd304f7a2de5115487081fe693b5f6634dff628dc4c0d39326079`

They are read as the bot starts. If one can't be read the bot writes `columns-21 is played without its setups lists: ...` to its error log and plays on without the rule.

What is known of it, columns, the scouts' network of generation 160 at 800 lines:

- against the same bot without it 90-94-16 (49.0% +-6.6): level, pads and healing too. On pillars 46.2% +-6.6, so it is off there.
- the first 45 ticks of the same 799 starts: 1.8 hp further ahead (0.7 to 2.9). From tick 75 on, only the turns it changes played on both ways, 1,138 stretches out of
  sight: 3.1 hp ahead after 20 ticks (1.6 to 4.7), 1.3 after 30 (0 to 2.6).
- is the danger it warns of there? In real games, for the turns really made: each hp said above the best way was followed by 1.25 hp lost in the next 8 turns
  against songbird (473 games, +-0.10), 0.91 against the other bots of the ladder (464 games, +-0.12). That is not yet what the rule saves: the ladder says that.
- on 32 real games against songbird it changes about 14 turns a game and takes 4 ms a turn out of sight, 33 at the most.

**On pillars too: `isolation-open-steps-pillars.json`**, the same line in the section of pillars-21 as well. Two more files in the same folder (174 MB):

- `pillars-12hp.pack`: sha256 `f05053584e8f12b58c1f9248255ecdf92dc037a175223cfe3085787d62051995`
- `pillars-5hp-dec23b.pack`: sha256 `1c02f3e72916c30f0701c5cf22d93595ecab8b197c2a7a956ad4564bb35083f7`

What is known of it on pillars, generation 140 at 800 lines: 85-100-15 in the first 200 games (above). Then only the turns it changes, played on both ways (737 stretches out
of sight, `hidroll --changed`): 2.9 hp ahead after 10 ticks (1.8 to 3.9), 1.7 after 20 (0.4 to 3.0), 1.1 after 40 (-0.5 to 2.7). Where it gives up something at a pad it is ahead too.
The whole 440 games: 206-202-32 (50.5% +-4.5).

**In `main` since 151b3b480 (Dec 23), with the same playbooks and lists: a truer price of shots from out of sight, worked out beside the search.** What is known of it:

- columns, against the same bot without the rule: 39-16-5 (69.2% +-11.1).
- pillars, against the same bot without the rule: 88-96-15 (48.0% +-6.7), level. The turns it changes, played on both ways against that bot (620 stretches): 2.6 hp ahead after
  20 ticks (1.3 to 4.0), 1.2 after 60 (-0.8 to 3.3).
- pillars, against an opponent that fires from out of sight as often as songbird does, some 27 shots a game: the turns it changes, played on both ways (630 stretches out of sight,
  `hidroll --changed --other`): 2.6 hp ahead after 20 ticks (1.0 to 4.1), 2.5 after 60 (0.0 to 5.0). Those shots take 10 hp a game with the rule and 25 without (50 games).
- leaving what we fire to the search, so that the rule picks only the step, was tried on the 239 of those turns where it matters: 3.8 hp worse after 20 ticks (1.5 to 6.1). Dropped.

- The rule's work runs beside the search. After the search it takes under 0.1 ms; before, it took 5 to 20 ms more than the move had, now and then 70. What isn't there 5 ms
  after the move's time is left out. It gives the same choice (2,494 hidden moves of games on both maps).
- The price of shots from out of sight is that of songbird's real aims (`aims_taken` in `crates/engine/src/unseen.rs`). A shot of its was on us 2.5 times as often as said on
  pillars, 2 times on columns: it takes the best aim far more strictly than was taken for likely, and in about one of five shots goes by where we really are. Fitted on half of 12,000
  shots, on the other half it says 0.06 of the 0.09 that are on us on pillars and 0.08 of 0.08 on columns (before: 0.03 and 0.04).
- On the turns really made against songbird (17,783 on pillars, 24,366 on columns, `hidbot --claims`) the new price tells better than the old one what the next 3, 5 and 8 turns take, on both maps.
- What it takes of a setup it has on us is as said on pillars too (1,500 games): 1.08 of each hp when it sees us, 0.56 when it doesn't, 0.41 with our step slowed.

**Better, and built into the program: the explore and track rules** (`crates/bot/src/dark.rs`). On turns out of the other's sight the risk of blind shots and what a move gives up of
going after the other or of exploring (the pads, then the best lookout) are taken off a move together, at the search's root and in the choice between moves searched about as much.
Every bot with a network plays by them on columns and pillars. There is nothing to switch on and there are no lists to load: a scout's playbook is `isolation-open.json`.

- A build from before that needs `isolation-explore-track-pillars.json`, which names them (`unseen_price` 0.01, `unseen_near` 0.25, `unseen_worth` 0.01, `unseen_seek` 1.0). A newer one passes over
  these words and plays the same turns, all of them in 12 games on the two maps.
- `unseen_open` still puts the hidden-step rule in their place, so don't give a new build one of the two `isolation-open-steps` playbooks. That rule goes, with its lists, once the last games of
  its second form (`unseen_goals`) are in.
- against the same bot with `unseen_open`, both with the new price of blind shots, 800 lines: columns 112-73-15 (59.8% +-6.5), pillars 103-80-17 (55.8% +-6.6). Hits are level; it has more
  of the later power pads, 1.33 a game against 1.07 on columns, 1.51 against 1.24 on pillars.
- both at once against these rules alone, columns: 76-113-11 (40.8% +-6.6).
- against the same bot without either, with the old price, columns: 192-142-26 (56.9% +-4.9).

**Way back:** the release before.

## One bot on a whole Mac (`air-trees.json`)

One search tree keeps one fast core busy and leaves most of a Mac idle. With `tree_pv_flow_trees` (1 to 4) that many whole trees of the same position search side by
side, each on a fast core of its own with its own store and its own batches. They share the GPU; with `tree_pv_flow_engine` the last one has the Neural Engine. The
lines of the root's turns are added up at the end, and the mixed final move draws from the sum. (`gpusearch/src/many.rs`)

New lines a move of 450 ms on the warm MacBook Air (Dec 23, columns / pillars, each with its best batch size):

| trees | lines one by one | in groups of 8 |
|---|---|---|
| 1 | 561,000 / 702,000 | 904,000 / 1,078,000 |
| 2 | 688,000 / 739,000 | 1,168,000 / 1,301,000 |
| 3 | 851,000 / 971,000 | 1,210,000 / 1,275,000 |
| 4 | 918,000 / 1,073,000 | 1,098,000 / 1,187,000 |

- **Lines in groups** (`tree_pv_flow_together` 8, `tree_pv_flow_heavy` 128): up to 8 lines go down as one where many have been before. With them two trees are enough.
- **Fuller batches** (`tree_pv_flow_few`): a batch waits until so many positions want to go, or no line can go down any more. With one tree and no groups 512 gave 22 to
  29% more new lines a move, because the Air is held at about 8 W once warm and every batch costs power.
- **They pull a little apart** (`tree_pv_flow_trees_apart`, 0.1): the network's shares count 1, 0.9, 1.1 and 0.8 times as much. With the same numbers they would differ
  only by when their batches come back.
- **They can tell each other** (`tree_pv_flow_trees_tell`, 0: never): so many times a move each tree takes over what the others found near the root. Not graded yet.
- **Out of sight** the guesses at the opponent are dealt out, the likeliest first, each to the tree with the least so far. A tree has the whole time for its own.
- **Memory:** a tree takes about 1 KB for each position there is room for (`tree_pv_flow_nodes`), and 80 MB for the boards it keeps (`tree_pv_flow_known` 524288).

With `tree_pv_flow_trees` 1 and `tree_pv_flow_few` 0, or without them, everything is as before: 12 of 12 whole games on three maps were the same to the line.

**Look at after the start:** `gpu search: 2 trees side by side` in the log; new lines a move in the tick log (`sims`), and `ended .. ms after its time`.

**Way back:** `tree_pv_flow_trees` 1, `tree_pv_flow_nodes` 2,000,000 and `tree_pv_flow_waiting` 2,048.

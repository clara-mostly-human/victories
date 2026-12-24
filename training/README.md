# The training program

The program that plays and teaches the networks of all three maps, as it runs on Dec 23 (program 72): one network plays itself, each side with its own
tracker's view and nothing else, and learns from what that side knew. It is a workspace of its own beside `field-marshal/` (the live bots' program): the two
searches have drifted apart, and this copy is here so that the clean search can be checked against the training's own choices. Once the clean search plays
the training games, this folder can go.

    cd training && cargo build --release        # RUSTFLAGS="-C target-cpu=native" for the speed it runs at
    cargo test --release

| program | what it does |
| --- | --- |
| `ownplay MAP DIR WORKER THREADS` | plays lesson games with the newest network in DIR/nets until stopped; `--versus NET` plays a match instead |
| `owntrain` | teaches the network on the newest games; an attacker's side is no lesson (`--rival-side`: it is, as until Dec 24) |
| `ownleak` | looks in finished games for a side that knew more than it saw |
| `owndiff` | compares two games files, turn by turn |
| `choices MAP NET LINES MANY OUT FILE.own...` | writes positions with every turn's lines, mean and table share, for another search to be checked against |
| `padstarts MAP OUT NEARER TURNS...` | boards of our own games before a pad refills, in low-hp fights and late in a game (tick 440 to 499), for games to begin on |
| `steptest` | solves turns as a table of moves and says how far a search is from it |

## What a map's folder says

`ownplay` reads its settings from files in DIR; a file that isn't there means off.

| file | columns and pillars | open map | |
| --- | --- | --- | --- |
| `lines.txt` | 6400 | 1600 | lines a turn |
| `steady.txt` | 100 | 100 | so many of 100 games in stretches of 120 ticks, a quarter of them with drawn turns |
| `habit.txt` | pillars 0.25,1 | none | in a quarter of its stretches a side holds its gun |
| `sum_aims.txt` | 1 | none | how the aims of one shot are added up |
| `reach`, `whole` | on | on | which turns the search may take |
| `keepdash` | columns | none | see `ownplay` |
| `dodge`, `dodge_into` | on | none | the shot mask |
| `odds.txt` | 2 | none | shots at a hidden opponent by their odds |
| `by_table` | on | none | the lesson's value from the root solved as a table |
| `mix.txt` | 12000 | 12000 | the final move is drawn from the solved mix |
| `rivals.txt` | 30 of 100 games | 20 of 100 | attackers as the other side |
| `starts.txt` | columns 35 of 100 | 40 of 100 | games that begin before a pad refills or in a low-hp fight; late boards come after columns 270 and pillars 230 |
| `late/` | on | on | a folder: the turns of every game that lasts to tick 440 are kept there, for late boards (`padstarts`) |

Never put a network, a game log or a real opponent's replay in this folder.

## Checks

- **Leaks.** `ownplay --scramble` makes everything a side can't see up anew each turn. The games must come out the same, byte for byte; with `--control N`
  they must not. Run it for every change to the program.
- **The same program.** The same `--first`, `--games`, `--lines` and `--net` with `--no-store` must give the same games file as before a change that is
  meant to change nothing.
- **`choices`.** With `CHECK=1`, on games played with `FRESH=1 ownplay ... --no-store` and no `mix.txt`, its value must be the very one in the lesson
  (with the mix a turn gets more lines before its value is read).

`fixtures/choices-MAP-NETWORK.jsonl.gz` hold 20 positions a map out of lesson games, both sides in sight of each other and free to act, each searched afresh
with the lines of a training turn: 6,400 on columns and pillars, 1,600 on the open map. They come from this program alone. The networks they were made with are in the
project's shared folder, `isolation/checks/choices/`. The network's second layer is read in whole numbers of 16 bits (`pvnet::SHORT`), which moves a value
by about 0.0001 and is enough to send single lines another way.

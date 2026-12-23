# The movement search with all setups in it, on the GPU

Both sides move at once, nobody uses a weapon: what is every position worth to us (in hp, ours above 0) if either side may
start any setup it gets into? Going back tick by tick, a position is worth what both sides mixing their moves makes of the
tick after; a side with a setup on may take what it wins instead. Which setups are on depends on the feet of both and on what
the weapons and power-ups have ready by that tick.

Once every weapon is ready nothing changes from tick to tick any more. That far part is the same for every turn of every game
on a map: `settle` works it out once, for each of the four cases of who has a power-up. Only pairs of places with any worth in
them are kept.

A search has one table for all ticks and begins with the far part in it. Going back a tick it looks only at positions that can
come up from the board and in which another setup is on than a tick later, or after which a position changed: a few hundred
to 800,000 a tick instead of 22 million. It first tries the pair of moves that settled the position the last time, then all
moves against all, then both mixing.

A power-up counts as there for good if it lasts 8 ticks longer than every wait (`MoveGpu::lasts`). On 718 real boards with a
power-up no entry of the first turn came out different from what it is when none counts as there for good.

## One board

```rust
let e = Engine::shipped("columns-21");
let m = MoveMap::new(&e, |_| true);
let pack = Pack::from_bytes(&e, &std::fs::read("columns-12hp.pack")?)?;
let mut g = MoveGpu::open(&m, false)?;          // compiles the kernels (about 1 s the first time)
g.setups(&pack);
g.settle(50)?;                                  // 1 to 4 s on an M5; keep `far_bytes()` in a file and `read_far` it (48 MB)
// each turn:
let now = Now {
    tiles: [m.tile_at(us), m.tile_at(them)],
    waits: [m.wait(step, dash).unwrap(), ..],   // None: stunned or slowed, not a position of this map
    arms: [Arms { waits: [gun, push, frost], power }, ..],   // ticks to wait; ticks the power-up lasts
};
let t = g.turn(&now)?;                          // t.goes, t.worth[ours][theirs] in hp, t.mix, t.value
```

`g.worth(a, b, wa, wb)` is the worth of any position that can come up in one tick, in 1/250 hp; after `g.search(&now, n)` of
any that can come up in n ticks.

On an M5 (MacBook Air, other games on the GPU at the same time), 410 boards from recorded ladder games on columns, all 517,986
setups in: half under 0.7 ms on the GPU, one in ten over 3.5, one in a hundred over 12.6, the slowest 28 (a power-up that runs
out late), average 1.5; on the clock 0.3 to 1.8 ms more.

## Is it right, how long does it take

```
cargo run --release -p victris-movegpu -- columns-21 --setups columns-12hp.pack --check 20000 --boards 20
cargo run --release -p victris-movegpu -- columns-21 --setups columns-12hp.pack --check 0 --games DIR_OF_RECORDED_GAMES
```

(--lasts 99 --power 51: power-ups up to 50 ticks long, none counted as there for good. --whole beside --games: every entry of
the first turn against the search of all positions.) The first plays random moves from made-up boards, works out each position it comes to again on the CPU from the tick after
(every pair of moves, exact mixes in f64) and compares it with the same search of all positions without the far part. The
second times real boards. Kernels: src/move.metal (compiled at run time; MOVE_METAL=FILE takes them from there).

## One seeker, both mixing

`Form { alone: true, fade: 0.98, hp: 512.0, .. }` with `MoveGpu::open_as` makes the search of one side after its setups and the
other only stopping it (what is said holds against anybody). The settled table of it in the form of searcher/crossing/FORM.md:

```
cargo run --release -p victris-movegpu --bin still -- columns-21 columns-12hp.pack OUT [--by OTHER_TABLE]
```

It settles within 16 ticks (0.25 s on the GPU for each of the four cases) and goes through all 4 x 22,026,840 positions again on
the cores. `--by` lays another table of the same form beside it. `still MAP PACK TABLE --odds HABITS` checks a table made by
how the other side really moves: every entry worked out again on the cores from the table itself.

## The one-pass table: what we get and what they get

We play our best move, the other its best answer to it in 35% of the ticks and else by its real habits (`habits` in crates/engine,
fitted on recorded games); every weapon and setup is taken as often and worth as much as it really was in those games. Other forms:
`habit` (both by habit), `answers:SHARE:ROUNDS` with `--flat X` (they answer our spread of moves). In four steps, for a map MAP with
its recorded games in DIR:

```
habits --map MAP ..                                              # how songbird and how our bots move there
rates3 MAP PACK AIMS SONGBIRD.json OURS.json DIR RATES --waiting --once --chains --from 60   # what each weapon and each setup really brings, by place
onepass MAP PACK SONGBIRD.json --own OURS.json --three RATES-mean.f32 --waiting RATES-waiting.f32 --paid RATES.json \
        --forms seesfor:0.35 --here 0.25 --running PREFIX --fine 16 --judge --out PREFIX-nobody.still   # eleven tables: nobody powered, ours, theirs
onepass .. --share 0.35 --pads PREFIX PREFIX-pads                # power-ups on the board or up to 20 ticks away
onepass .. --share 0.35 --health --missing 0.5,0.5 --pads PREFIX OUT                     # the health pads, for what each is missing
```

`--out` and `--pads` work out every entry once more on the cores from the tick after (`once_more_by`) and say how many are off.
`--judge` holds real moves against each other: is the move the table likes better really followed by more hp? `--dashes TABLE`
holds its hp against what was really taken, by distance and by how long the other's dash still takes. `--table TABLE` does what
`--judge` does for a finished table. `--roll 12 --from 60` plays the rule out from real boards, both by habit, and holds the hp
against the real ones. `rates3 .. --rows FILE` writes every real tick as a line of numbers.

`--once --chains` cuts a game into pieces, from one tick where both can move to the next; every hp counts in the one piece it was
fired in, or for the frost, push or setup that held the other. A place then has one of 71 kinds a side (distance, and what the other
may still do), and RATES-waiting.f32 holds that kind; what a setup brings by kind is in RATES.json (`paid.classes`).

Always read the check: in this form what both get jumps where two moves are worth the same, so a thousand entries are off in what
each gets by itself, but the difference has to be right (a few dozen off, 0.1 hp at most). `--pads` first lets the table without
pads run one tick by its own rule and stops if it doesn't stay as it is.

Read a finished table from both sides and take the mean (`--even`; G = (G(a,b) + L(b,a)) / 2, L the same way): one side plays its best
move and the other by habit, so by itself it has us too far ahead. Read so it fits real games within 0 to 2 hp.

### What else hangs on a table

```
onepass .. --fit RATES-fit.f32 --weapons RATES-weapons.f32 --rounds 50 --hot push TABLE PREFIX   # what it changes that a push (gun, frost) still waits
onepass .. --counted TABLE OUT.json --even                 # what each weapon's wait adds, counted from the real games against the table
onepass .. --zone 260 [--lean K] [--pushes A,B,C,D] --settled TABLE --late 434 --out PREFIX [--check T,..]   # back from tick 600 with the closing ring
onepass .. --habits-out PREFIX                             # how both really move and use their weapons, as tables of bytes
onepass .. --table TABLE --even --moves TURNS.jsonl OUT [--with PREFIX] [--count FILE]   # what it says of every move of listed turns
onepass .. --views PREFIX --even                           # how far ahead the tables have us against what came, by who is powered
zonecount DIR [--them NAME] [--map MAP]                    # what the ring takes in recorded games, by stage
frostcount OUT.json NAME=DIR[:BOT|:!BOT] .. [--map MAP]    # how often a ready frost is thrown, and what came of it
```

`--counted` takes every position with both free, unpowered and at 60 hp or more: what came in 12 ticks and what the table says of the
place then, less what it says now, is what the waits of the six weapons add now less what they add then. It solves for all of them at once and
levels each to nothing over how long it really waits. The push changes of `--hot` pick better moves on played-out turns, those for gun
and frost don't; the counted frost shifts the level of a place by up to 6 hp (their dash gone, the frost ready) and hardly which move is picked.
Up to tick 433 a settled table with the exact cost of the ring is as good as the pass with the ring, so only the ticks from 434 on have files.

Memory: 0.4 GB beside the far part's file for a live search; the search of all positions (`whole`, `settle`) needs its seven
tables of 44 MB besides.

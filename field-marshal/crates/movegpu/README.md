# The movement search with all setups in it, on the GPU

Both sides move at once, nobody uses a weapon: what is every position worth to us (in hp, ours above 0) if either side may
start any setup it gets into? Going back tick by tick, a position is worth what both sides mixing their moves makes of the
tick after; a side with a setup on may take what it wins instead. Which setups are on depends on the feet of both and on what
the weapons and power-ups have ready by that tick.

Once every weapon is ready nothing changes from tick to tick any more. That far part is the same for every turn of every game
on a map: `settle` works it out once, for each of the four cases of who has a power-up. A search then only goes through the
ticks until everything is ready (14 at most), and only over the positions that can come up from the board.

## One board

```rust
let e = Engine::shipped("columns-21");
let m = MoveMap::new(&e, |_| true);
let pack = Pack::from_bytes(&e, &std::fs::read("columns-12hp.pack")?)?;
let mut g = MoveGpu::open(&m, false)?;          // compiles the kernels (about 1 s the first time)
g.setups(&pack);
g.settle(50)?;                                  // 4 s on an M5; keep `far_bytes()` in a file and `read_far` it (176 MB)
// each turn:
let now = Now {
    tiles: [m.tile_at(us), m.tile_at(them)],
    waits: [m.wait(step, dash).unwrap(), ..],   // None: stunned or slowed, not a position of this map
    arms: [Arms { waits: [gun, push, frost], power }, ..],   // ticks to wait; ticks the power-up lasts
};
let t = g.turn(&now, 14)?;                      // t.goes, t.worth[ours][theirs], t.mix, t.value
```

`g.values()[g.place(a, b, wa, wb)]` is the worth of any position that can come up in one tick, in 1/250 hp.

## Is it right, how long does it take

```
cargo run --release -p victris-movegpu -- columns-21 --setups columns-12hp.pack --check 20000 --boards 20
cargo run --release -p victris-movegpu -- columns-21 --setups columns-12hp.pack --check 0 --games DIR_OF_RECORDED_GAMES
```

The first plays random moves from made-up boards, works out each position it comes to again on the CPU from the tick after
(every pair of moves, exact mixes in f64) and compares it with the same search of all positions without the far part. The
second times real boards. Kernels: src/move.metal (compiled at run time; MOVE_METAL=FILE takes them from there).

## One seeker, both mixing

`Form { alone: true, fade: 0.98, hp: 512.0, .. }` with `MoveGpu::open_as` makes the search of one side after its setups and the
other only stopping it (what is said holds against anybody). The settled table of it in the form of searcher/crossing/FORM.md:

```
cargo run --release -p victris-movegpu --bin still -- columns-21 columns-12hp.pack OUT [--by OTHER_TABLE]
```

It settles within 16 ticks (0.25 s on the GPU for each of the four cases) and goes through all 4 x 22,026,840 positions again on
the cores. `--by` lays another table of the same form beside it.

Memory: seven tables of 44 MB (22 million positions, 16 bits each) and 70 MB beside them.

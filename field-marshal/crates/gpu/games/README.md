# Many small move-against-move games at once

`games.metal`: the worth to the row side when neither sees the other's choice, for many games at once, each with a lower and an upper bound that hold whatever was rounded.
- `by_lane`: one game a lane, the whole table of the simplex. For up to 16 by 16 (NUDGE 1e-5).
- `by_few`: one game a lane, reads only the rows and columns in use, (rows + columns) * moves in the mix a step. For wider games (NUDGE 1e-4). WIDE: a group of 32 lanes a game, for thousands of moves a side.
- `by_group`: one game a group, the whole table; slower than the other two.

`games_mx.metal`: the same on the M5's matrix hardware by rounds of table times mixes; 69 times slower than `by_lane`.
`games.m`: the bench. `games_cpu.rs`: one processor core, with the solver's own `lp_game` and with the steps of `by_lane` in 32-bit numbers.
Games come from `grow3` with NOTE_GAMES=FILE (`note_game`); `games.py` reads them.

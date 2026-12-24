# solved-one-game.work: what the solver worked out in one whole game

columns-21, seed 401, 457 ticks, the hidden form (solver on one core while the opponent was out of sight) against v12 on the Air, Dec 22, 7:25 PM.
112,314 records, 6.1 MB. Code: `field-marshal/crates/bot/src/worked.rs` (from the solved-positions bot's bd05ccb2; in `solver-hidden.patch.gz`).

## File
    8 bytes   VWORKED2
    4         length of the head, low byte first
    head      JSON: map, game (the seed), x (the fighter that solved: 0 or 1), engine, keys (version of the store's keys)
    records   to the end of the file; one cut off at the end is left out

## Record (numbers but the key have the low byte first)
    16  key, high byte first: `Window::key` of the position over the record's ticks, of the two fighters' keys the smaller; that fighter is
        the record's FIRST, and all below is in the picture (mirror, turn) that key was made in. As in the store.
     1  ticks solved
     1  what it says: 0 the worth in hp to the first fighter; 1 the first gets no more than v; 2 the second no more than v;
        3 the first can guarantee no more than v; 4 the second can guarantee no more than v
     2  how many turns the first, and the second fighter has in the record
     4  v (f32)
     4  how many tiles for the first, and the second (2 bytes each)
     6 each   turns: `store::pack` (4), odds of 65535 (2)
     2 each   tiles where a shot of that fighter would matter: ticks on << 12 | (x + 32) & 63 | ((y + 32) & 63) << 6, counted from the OTHER fighter

A record also holds with more shots in the air, as long as none crosses the tiles where a shot of its owner matters (`storeplay::solver::fits`).
A limit may stand in a file twice, the later one lower. So may a key with 0 and with limits.

## Merging
`workadd ALL.work FILE.work...` (a bin of the same patch) reads files, keeps one record a key and kind (of limits the lowest, none where the worth is known),
and writes ALL.work anew: this file gives 97,952 records, 5.3 MB. It remembers names and sizes in ALL.work.took and reads a file again only when
it has grown. Two worths that differ are printed. `workcheck FILE.whole` solves records again: 1,360 of this game's and 3,205 with other shots in their place, none wrong.

The bot writes one file a game, `MAP-SEED-FIGHTER-TIME-N.work`, into the folder in `store_worked`, and stops when the folder's `.work` files have
`store_worked_gb` (5). A file is finished once a newer one of the same bot is there; take files away only then.

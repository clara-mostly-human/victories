# Winning setups out of played games

A setup is a pattern both fighters stand in from which one of them makes sure of some hp, whatever the other does: the tiles,
the most we may still wait for a step, a dash and each weapon, and the least they must. The format is in `crates/engine/src/setups.rs`;
the results are in the project's shared folder, `setups/README.md`.

Everything runs from one work folder. `HITREAD` = `target/release/hitread` (`cargo build --release -p victris-engine --bin hitread`),
`GROW3` = the solver, `GAMES` = a folder with one folder of games a map, `REPO` = a clone with `origin/corpus`.

1. `pullmap.py MAP`: the games out of the corpus. `ls GAMES/MAP/* | hitread > ticks-MAP.jsonl`: every tick and every hit.
2. `keys.py MAP`, `hitread --clean --map MAP`: the different positions, without shots, pads and zone; `grow3 --max 3 --no-shots 1` solves them.
3. `place.py`: the winning ones by placement. `reduceq.py`: eases every wait for as long as the gain holds (exact solves).
4. `mkspread.py`, `spreadq.py`: tries every shape found on every placement within 7 tiles.
5. `export.py`: the lines the bot and the movement map read.

`queue-*.sh` are the words `setup4` and `setup5` of the solving machines' queue.

Checks: `hold.py` (turns covered in games the setups weren't made from), `hold45.py` (is the gain still there after 4 and 5 ticks),
`first.py` (count, share of songbird's hp), `prog.py` (reached and taken by program), `after.py`, `after2.py` (hp 5 to 20 ticks after one was
cashed in, by what it spent), `steps.py`, `steps2.py` (what each real move gave up), `lines.py` (where both stand after it).

A second map, or new games: `placeg.py` drops the winning positions a known setup catches already, `mkred.py` makes jobs of the rest,
`new_round.py MAP SET N` gets the next N ladder games ready for that (then `SET=SET- KNOWN=.. placeg.py`: the share it prints is also the
test on games the setups weren't made from). `mapstat.py` counts a map's games, `ownkeys.py` takes positions out of the self-play lessons. `draw.py FILE N MAP` draws lines of a finished
file and a random position each that it matches, and solves them: none may fail.
`slope.py`: does exact worth, and what a move gives up, show in real hp 3 to 30 ticks later. `missed.py`, `dashpush.py`: the 12+ setups a side
had, by the first move they ask for: what it did instead and what was left 3 to 30 ticks later.
`cooldown_race.py`: what the loser of a 12+ setup had used, and how long before; how often a turn is one by what the other one has cooling.
`new_lines.py LEAST FILE OUT SPREAD-RESULTS..`: the lines of a finished file that come from the last spreading only, for the checker.
`cash_in.py`: what playing our own setups right would have been worth in real hp 5 to 30 ticks later.
`whole_games.py`: for any set of games: how often each side gets into a setup, how often it plays it, the hp it leaves.
`real_turns.py`: the same question on 1,500 turns out of songbird's real games, one tick of a bot from each, next to what the real player did.
`solved.py`: which of a solved position's 17 moves a real turn is.

Frost (a frost hits 6 ticks after the throw, so the 3-tick setups can't hold one). `fr/` is the work folder of these:
`frost_windows.py`: how often a side can throw at someone whose dash is gone for 7+ ticks, throws and hits; `frost_after.py`: the hp 7 and 15 ticks later.
`frost_kinds.py MAP LETTER N`: every kind of such a turn in the real games (placement, how the other is held, both steps), most frequent first, one real turn
of each as solver jobs, 7 ticks, with the frost ready (F) and not (N). `frost_file.py MAP KINDS OUT ANSWERS..` writes the file: F less N is what the frost adds.
`frost_again.py MAP LETTER FIRST-NUMBER ANSWERS..`: the turns that ran out of time as new jobs, 900 s each. `frost_fit.py`: a formula fitted to the finished
file, for turns that are not in it, with examples to check another program's reading of it.
`frost_worth.py`: the same difference by the state of the other's dash. `frost_follow.py`, `frost_follow_read.py`: the turns after a real throw, exact, with
the frost on the ground: on which turn its worth is given away.

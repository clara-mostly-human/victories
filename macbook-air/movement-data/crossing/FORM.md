# Setups as targets on the movement map: the form, for the GPU pass

Code: branch claude/project-thread-lmligq, field-marshal/crates/engine/src/{setuppack,crossing}.rs. Map numbers are `MoveMap`'s
(`tiles`, `waits`: 22 of them, `homes`, `mirrors`).

## What stays the same for a map: `/mnt/project-files/setups/columns-12hp.pack` (also pillars, arena)
Little-endian u32 words. Head 11 words: magic, rules, w, h, gun, push, frost (their places in the rules), then the lengths
P, S, N, T. Then
- pairs [P = (w*h)^2]: by tile of the seeker * w*h + tile of the other (y*w + x): bits 0..29 the pair (0xffffffff: none), bits 30, 31 how it is mirrored.
- starts [S]: by pair, its first setup; one more for the end.
- asks [N x 2 words]: what each setup asks for, one u64 (low word first), fields of 4 bits:
  0..5 the most the SEEKER may wait: blocked, step, dash, gun, push, frost (15 = any);
  6..11 15 less the least the OTHER must still wait, same order;
  12 15 less the ticks the seeker's power-up must still last; 13 is 0 when the other must not have a power-up, else 15.
- wins [N x 7 words]: net hp (f32), gain (f32), ticks, line, first turn, turns, mirror. `net` is what the target is worth.
- turns [T x 3 words]: only for playing it.

## What changes with the board: which setups are hot at which tick (`Pack::hot`)
From the seeker's waits m[k] and the other's o[k] now (k = gun, push, frost) and the ticks p, q their power-ups last (0 none),
a setup is hot from tick `from` to tick `to`, both counted from the board (0 = now), as long as nobody uses a weapon:
    from = max(0, m[k] - most[k] for each k with most[k] < 15, q if the other must not have a power-up)
    to   = min(last tick, o[k] - least[k] for each k with least[k] > 0, p - power if a power-up is needed)
Not hot at all if from > to. One pass over N = 517,986 setups. At tick t the target (a, b, wa, wb) is worth the largest `net` of
the hot setups of its pair whose feet fields fit (wa's blocked, step, dash not over the most, wb's not under the least).

## The step
V[t] = max(target[t], 0.98 * the seeker's best move over the other's move on V[t + 1]). The other's move by odds: weights in
/mnt/project-files/searcher/habits/songbird.json ("map, after"), as a table by `habits::sums` / `Odds::from_sums`
[the seeker's tile after its move][what the other may do: 1 step, 2 dash, 3 both][move][the other's tile]. Or your value with both mixing;
then the same targets hold.

## It need not go 20 ticks live
From the tick on where nobody waits for a weapon any more (at most 14, mostly 6 to 10) the targets don't change, so the pass
settles to a fixed answer for any depth. `Still` in crossing.rs is that answer, worked out once a map (61 ticks back until no position changes by more
than 0.02 hp): four of them, by who has the power-up. Live only the ticks before that are gone through and end in it. Two seekers (us, them) a turn.

## Example board
example.json here: a real turn, for both seekers the number of targets and the sum of their hp at each tick 0 to 14 over the whole map (from tick 3 on they stay the
same here), all targets of tick 0 for the first seeker and every 1000th for some others, as [a tile, b tile, wa, wb, hp].

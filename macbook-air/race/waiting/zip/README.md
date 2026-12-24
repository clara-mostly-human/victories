# The waiting search (65a12d4e1): lean towards fighter 0, and values nearer to 0

M5 Air, Dec 23, 7:09 to 7:17 PM. slowswap (SLOW_SWAP=1) and compareswap (COMPARE_SWAP=1; the live one always) search the same positions
with the two fighters' numbers changed over: fighters, owners of shots and areas, since.who. The value w of the changed position should be -v.
Lean = (v + w) / 2, size = (v - w) / 2.

- slow-main-*, slow-waiting-*: 18 slow positions, 250 ms, two runs each (main 2d25e69d6). lean/main-*, lean/waiting-*: both ways round, and 375 and 800 ms.
- swap/: live search (6945e4ea7) changed over; equal/: the same not changed. lean/w48-*: the waiting one, both ways round.
- lean-read.py, swap-read.py, shrink-read.py: the numbers (paths of the Air inside).

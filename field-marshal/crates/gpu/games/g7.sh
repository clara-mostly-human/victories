#!/bin/zsh
# g7.sh: which games stay open (bounds over 0.01 hp apart) with one nudge, and whether another settles them
cd /Users/mike/Projects/victris/accel
go() { NUDGE=$1 GAPS=games/gap.$2.$9 out/games src/games.metal $3 $4 $5 $6 1 $7 $8 > /dev/null; }
for q in "games/a1.bin 1 1" "games/a1.bin 2 2" "games/a1.bin 2 3" "games/a1.bin 2 4" "games/b.bin 3 2"; do s=(${=q}); t=$s[2]$s[3]
  for u in 1e-4f 3e-5f 3e-4f 1e-3f; do NUDGE=$u GAPS=games/gap.$t.$u out/games src/games.metal by_few 256 256 128 1 $s[1] $s[2] $s[3] > /dev/null; done
  NUDGE=1e-5f GAPS=games/gap.$t.table out/games src/games.metal by_group 128 31 128 1 $s[1] $s[2] $s[3] > /dev/null
done

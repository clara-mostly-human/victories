#!/bin/bash
# pick.sh: pick-games.sh's own matches (the same commands, networks, lines and files) in another order: y50 first and alone (behind at 40 games: the end), y1 after it, 100,000 lines a move, without the third way (word of the coordinator, 4:43 PM); four at once. Ends by itself at END (19:50) or with a file stop;
# watches the memory: over LIMIT MB for the matches together, under 15% free, or a warning of macOS for 2 looks in a row ends the match that began last (its games so far stay; it is noted).
S=/Users/me/Projects/victris/scratch; R=$S/src-1f1b/field-marshal; H=$S/cmp/gpu-search/compare; BIN=$R/target/release/examples/compare; L=100000; AT=${AT:-4}; LIMIT=8000; END=${END:-1950}
. $S/env.sh; cd $H/pick || exit 1; mkdir -p nets-c220-p200 && cp $H/iso/*.json nets-c220-p200/ || exit 1; say() { echo "$(date +%T) $*"; }; rm -f stop score20 score40
say "begins, $AT at once"
( for way in y50 y1; do for first in 0 20 40; do for m in columns-21 pillars-21; do echo "$m $way $first"; done; done; done ) > jobs
xargs -P $AT -L 1 sh -c "[ -e stop ] || \"$BIN\" play nets-c220-p200 \$0 \$2 20 g${L}n128\$1 g${L}n128 > pick-\$0-\$1-\$2.txt 2> pick-\$0-\$1-\$2.err" < jobs & x=$!; w=0; k=0
while kill -0 $x 2>/dev/null; do
  sleep 5; k=$((k+1)); p=$(pgrep -f "^$BIN play" | tr '\n' ' '); [ -n "$p" ] || continue
  m=$(top -l 1 $(for q in $p; do echo -pid $q; done) -stats pid,mem 2>/dev/null | awk '/^[0-9]/ {v=$2; f=1; if (v ~ /G/) f=1024; if (v ~ /K/) f=1/1024; s+=(v+0)*f} END {printf "%d",s}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); l=$(sysctl -n kern.memorystatus_vm_pressure_level)
  n=$(cat pick-*-y50-*.txt | grep -c ^GAME)
  for z in 20 40; do if [ $n -ge $z ] && [ ! -e score$z ]; then python3 -I $S/cmp/score.py . > score$z.part; mv score$z.part score$z; say "at $n games of y50: $(grep '^y50' score$z)"
    if [ $z = 40 ] && grep '^y50' score40 | sed 's/.*drawn, \([0-9.]*\)%.*/\1/' | awk '{exit !($1 < 50)}'; then say "y50 is behind at 40 games: stops, the training goes on"; touch stop; fi; fi; done
  [ $l -gt 1 ] && w=$((w+1)) || w=0
  [ $((k%12)) -eq 0 ] && say "$m MB in $(echo $p | wc -w | tr -d ' ') matches, $f% free, level $l, $(cat pick-*.txt | grep -c ^GAME) games over"
  if [ $m -gt $LIMIT ] || [ $f -lt 15 ] || [ $w -ge 2 ]; then q=$(pgrep -n -f "^$BIN play"); say "TOO MUCH MEMORY ($m MB, $f% free, level $l): ends $(ps -o command= -p $q | cut -d' ' -f4-6)"; kill $q; w=0; sleep 5; fi
  if [ -e stop ] || [ $(date +%H%M) -ge $END ]; then touch stop; say "time is over"; for q in $p; do kill $q; done; sleep 3; break; fi
done
grep -h ^SCORE pick-*.txt; say "pick.sh over"

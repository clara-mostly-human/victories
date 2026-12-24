#!/bin/sh
# spy-master out; v12 and the solver build in its place, 3 games each (one a map), then the other way round; spy-master always comes back
S=/private/tmp/claude-501/s/780094771699/scratchpad/solver-time; D=/Volumes/Projects/victris; cd $D
data/bin/fleet stop spy-master --reason "timing its next version offline in its place, about 30 minutes"
trap 'data/bin/fleet resume spy-master; date -u +"%T spy-master resumed"; kill $MEM 2>/dev/null' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot spy-master" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T spy-master out"
( while :; do for p in $(pgrep -f "marshal --bot duel-a"); do echo "$(date -u +%T) $p $(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $S/mem.log; done; sleep 4; done ) & MEM=$!
one() { # name program playbook seed
  date +"%s start $1 seed $4" >> $S/times.log
  (cd $S && node duel-log.mjs --a $2 --a-playbooks $3 --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games 3 --seed $4 --max-load 100 --pause-file $S/none) > $S/games-$1-$4.jsonl 2>&1
  date +"%s end $1 seed $4" >> $S/times.log; date -u +"%T done $1 $4"
}
OLD=$D/data/releases/r73-06de7b5/marshal; NEW=/Volumes/Projects/victris-solver/field-marshal/target/release/marshal
one v12 $OLD $S/v12.json 41
one v13 $NEW $S/v13.json 41
one v13 $NEW $S/v13.json 42
one v12 $OLD $S/v12.json 42

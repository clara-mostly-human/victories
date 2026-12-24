#!/bin/sh
# spy-master out; v14 (solver) and the same thing without the solver (v18) in its place, 3 games each (one a map); spy-master always comes back
S=/private/tmp/claude-501/s/780094771699/scratchpad/v14-time; D=/Volumes/Projects/victris; cd $D
NEW=$(ls -d data/releases/r*-46cecb5)/marshal; [ -x "$NEW" ] || { echo "no release"; exit 1; }
data/bin/fleet stop spy-master --reason "timing its next version offline in its place, about 18 minutes"
trap 'data/bin/fleet resume spy-master; date -u +"%T spy-master resumed"; kill $MEM 2>/dev/null' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot spy-master" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T spy-master out"
( while :; do for p in $(pgrep -f "marshal --bot duel-a"); do echo "$(date -u +%T) $p $(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $S/mem.log; done; sleep 4; done ) & MEM=$!
one() { # name program seed
  date +"%s start $1 seed $3" >> $S/times.log
  (cd $S && node duel-log.mjs --a $2 --a-playbooks $S/$1.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games 3 --seed $3 --max-load 100 --pause-file $S/none) > $S/games-$1-$3.jsonl 2>&1
  date +"%s end $1 seed $3" >> $S/times.log; date -u +"%T done $1 $3"
}
one v14 $D/$NEW 61
one v18 $D/data/releases/r79-40cca7a/marshal 61

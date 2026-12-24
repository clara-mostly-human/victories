#!/bin/sh
# when shock-trooper v19 has its 50 games: out; the GPU test, then v20 and v15 in its place, 3 games each (one a map); shock-trooper always comes back
S=/private/tmp/claude-501/s/780094771699/scratchpad/st20; D=/Volumes/Projects/victris; cd $D
NEW=$(ls -d data/releases/r*-00434b5*)/marshal; [ -x "$NEW" ] || { echo "no release"; exit 1; }
q() { python3 -I -c "import sqlite3;print(sqlite3.connect('file:$D/data/fleet.db?mode=ro',uri=True).execute(\"select count(*) from matches where bot='shock-trooper' and version='v19' and coalesce(voided,0)=0 and result is not null\").fetchone()[0])"; }
while [ "$(q)" -lt 50 ]; do sleep 15; done
data/bin/fleet stop shock-trooper --reason "timing its next version v20 offline in its place, about 18 minutes"
trap 'cd $D; data/bin/fleet resume shock-trooper; date -u +"%T shock-trooper resumed"; kill $MEM 2>/dev/null' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot shock-trooper" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T shock-trooper out"
(cd /Volumes/Projects/victris-waves/field-marshal && GPUSEARCH_NETS=$D/data/scout-nets/isolation-c200-p140 nice -n 10 cargo test --release -p victris-gpusearch --test metal -- --nocapture) > $S/metal.log 2>&1; r=$?
date -u +"%T GPU test exit $r"; tail -3 $S/metal.log; [ $r = 0 ] || exit 1
( while :; do for p in $(pgrep -f "marshal --bot duel-a"); do echo "$(date -u +%T) $p $(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $S/mem.log; done; sleep 4; done ) & MEM=$!
one() { # name program seed
  date +"%s start $1 seed $3" >> $S/times.log
  (cd $S && node duel-log.mjs --a $2 --a-playbooks $S/$1.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games 3 --seed $3 --max-load 100 --pause-file $S/none) > $S/games-$1-$3.jsonl 2>&1
  date +"%s end $1 seed $3" >> $S/times.log; date -u +"%T done $1 $3"
}
one new $D/$NEW 73; one v15 $D/data/releases/r82-ee898bb/marshal 73

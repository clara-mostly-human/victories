#!/bin/sh
# after run.sh: one columns game with generation 140 in shock-trooper's place. Leaves shock-trooper out, for the swap right after
S=/private/tmp/claude-501/s/780094771699/scratchpad/heal-time; D=/Volumes/Projects/victris; cd $D
while pgrep -f "heal-time/run.sh" >/dev/null; do sleep 0.3; done
data/bin/fleet stop shock-trooper --reason "timing its next version offline, then the swap to v18"
n=0; while pgrep -f "releases/.*/marshal --bot shock-trooper" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 600 ] && { data/bin/fleet resume shock-trooper; echo "it did not stop"; exit 1; }; done
date -u +"%T shock-trooper out"
( while :; do for p in $(pgrep -f "marshal --bot duel-a"); do echo "$(date -u +%T) $p $(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $S/mem.log; done; sleep 4; done ) & MEM=$!
date +"%s start v18b seed 51" >> $S/times.log
(cd $S && node duel-col.mjs --a $D/data/releases/r79-40cca7a/marshal --a-playbooks $S/v18b.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games 1 --seed 51 --max-load 100 --pause-file $S/none) > $S/games-v18b-51.jsonl 2>&1
date +"%s end v18b seed 51" >> $S/times.log; kill $MEM; date -u +"%T done, shock-trooper still out"

#!/bin/sh
# spy-master out; the whole-chip search's checks on the GPU and three games of it in its place; spy-master always comes back
S=/private/tmp/claude-501/s/780094771699/scratchpad/waves-kit14; D=/Volumes/Projects/victris; W=/Volumes/Projects/victris-waves; cd $D
data/bin/fleet stop spy-master --reason "checking the whole-chip search offline in its place, about 15 minutes"
trap 'cd $D; data/bin/fleet resume spy-master; date -u +"%T spy-master resumed"; kill $MEM 2>/dev/null' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot spy-master" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T spy-master out"
export MODELS=/private/tmp/claude-501/s/780094771699/scratchpad/ane-v11d NETS=$D/data/scout-nets/isolation-c160-p140
cd $S; sh mini-check-13.sh $W check; c=$?; date -u +"%T check exit $c"
nice -n 10 sh mini-check-13.sh $W tests; t=$?; date -u +"%T tests exit $t"
(cd $W/field-marshal; nice -n 10 cargo test --release -p victris-gpusearch --test shots --test memory --test wave --test joint) > tests4.log 2>&1; echo "four more tests exit $?"; grep "test result\|panicked\|FAILED" tests4.log; date -u +%T
[ $c = 0 ] || { echo "check failed: no games"; exit 1; }
( while :; do for p in $(pgrep -f "marshal --bot duel-a"); do echo "$(date -u +%T) $p $(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $S/mem.log; done; sleep 4; done ) & MEM=$!
date +"%s start chip seed 71" >> $S/times.log
node duel-log.mjs --a $W/field-marshal/target/release/marshal --a-playbooks $S/chip.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games 3 --seed 71 --max-load 100 --pause-file $S/none > $S/games-chip-71.jsonl 2>&1
date +"%s end chip seed 71" >> $S/times.log; date -u +"%T games done"

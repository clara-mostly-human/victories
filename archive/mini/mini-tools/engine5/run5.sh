#!/bin/sh
# the engine bot without the GPU (1c986960e): build, its tests, then in quarter-master's place: engine-check-2's `cores`, and rounds of it (5h2, 4 batches out) with the live bots measured; quarter-master's minutes before and after
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine5; export NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix MODELS=$S/engine/models; R=/Volumes/Projects/victris-ocean; V=/Volumes/Projects/victris
# takes over the pause from run4.sh (quarter-master is off already; cores.py and mem.py go on)
C=$(pgrep -f "Python.* cores.py cores.log"); Y=$(pgrep -f "Python.* mem.py mem.log")
back() { cd $V; data/bin/fleet resume quarter-master; date -u +"%T quarter-master resumed"; kill $C $Y; }
mark() { echo "$(date +%s) $1" >> parts.log; }
trap back EXIT; trap 'exit 1' TERM INT HUP
date -u +"%T taking over the pause"
rm -f engine-check.txt; sh engine-check-3.sh $R cores > /dev/null 2>&1; grep "^-- cores\|new lines a move\|panicked" engine-check.txt; cp engine-check.txt check-3.txt
for i in 1 2 3 4 5 6 7 8; do f=$(memory_pressure | tail -1 | tr -dc 0-9); [ "$f" -ge 18 ] || { echo "too little memory: $f%"; exit 1; }
  W=$((2 - (i + 1) / 2 % 2)); [ $((i % 2)) = 0 ] && W=$((3 - W))
  export GPUSEARCH_FROM=$(($(date +%s) + 5)) GPUSEARCH_BUSY=1; (sleep 5; mark "spare $W") &
  GPUSEARCH_CORES=5h2 GPUSEARCH_SPARE=$W GPUSEARCH_MODELS=$MODELS $R/field-marshal/target/release/examples/speed $NETS 450 100 800000 40 4k1w2048n512t8 > out.$i 2>&1; r=$?; mark end
  echo "round $i, spare $W, $(date -u +%T), $f% free"; grep "new lines a move" out.$i | cut -c1-110; [ $r = 0 ] || tail -3 out.$i; done
trap - EXIT; (cd $V && data/bin/fleet resume quarter-master); date -u +"%T quarter-master resumed"
sleep 45; mark "quarter-master"; sleep 300; mark end; kill $C $Y; date -u +"%T done"

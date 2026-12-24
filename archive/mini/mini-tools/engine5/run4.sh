#!/bin/sh
# the engine bot without the GPU (1c986960e): build, its tests, then in quarter-master's place: engine-check-2's `cores`, and rounds of it (5h2, 4 batches out) with the live bots measured; quarter-master's minutes before and after
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine5; export NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix MODELS=$S/engine/models; R=/Volumes/Projects/victris-ocean; V=/Volumes/Projects/victris
(cd $R/field-marshal && export CARGO_BUILD_JOBS=3 && taskpolicy -b nice cargo build --release -p victris-gpusearch --example speed && taskpolicy -b nice cargo test --release -p victris-gpusearch --test ocean --test cores --no-run) > $S/engine5/build.log 2>&1 || { tail -30 $S/engine5/build.log; exit 1; }
date -u +"%T built"
T() { ls $R/field-marshal/$(grep -o "target/release/deps/$1-[0-9a-f]*" $S/engine5/build.log | tail -1); }
python3 -I $S/quiet2.py > /dev/null; cd $R/field-marshal/crates/gpusearch
echo "ocean:"; GPUSEARCH_NETS=$NETS $(T ocean) still_being_moved --nocapture 2>&1 | tail -4 | cut -c1-250
echo "cores:"; GPUSEARCH_NETS=$NETS GPUSEARCH_MODELS=$MODELS $(T cores) --nocapture 2>&1 | tail -12 | cut -c1-250
cd $S/engine5; : > parts.log; : > cores.log; python3 -I cores.py cores.log & C=$!; python3 -I mem.py mem.log & Y=$!
back() { cd $V; data/bin/fleet resume quarter-master; date -u +"%T quarter-master resumed"; kill $C $Y; }
mark() { echo "$(date +%s) $1" >> parts.log; }
date -u +"%T with quarter-master"; mark "quarter-master"; sleep 300; mark end
trap back EXIT; trap 'exit 1' TERM INT HUP
(cd $V && data/bin/fleet stop quarter-master --reason "paused for a speed test")
L=$V/logs/quarter-master/quarter-master-2026-12-23.jsonl; i=0
while :; do m=$(stat -f %m $L); [ $(($(date +%s) - m)) -ge 12 ] && break; i=$((i + 1)); [ $i -gt 240 ] && { echo "it is still playing"; exit 1; }; sleep 2; done
date -u +"%T it has stopped"
for q in $S/engine5/old $R; do echo "== cores, $q"; rm -f engine-check.txt; sh engine-check-2.sh $q cores > /dev/null 2>&1; grep "^-- cores\|new lines a move\|panicked" engine-check.txt; done
for i in 1 2 3 4 5 6 7 8; do f=$(memory_pressure | tail -1 | tr -dc 0-9); [ "$f" -ge 18 ] || { echo "too little memory: $f%"; exit 1; }
  W=$((2 - (i + 1) / 2 % 2)); [ $((i % 2)) = 0 ] && W=$((3 - W))
  export GPUSEARCH_FROM=$(($(date +%s) + 5)) GPUSEARCH_BUSY=1; (sleep 5; mark "spare $W") &
  GPUSEARCH_CORES=5h2 GPUSEARCH_SPARE=$W GPUSEARCH_MODELS=$MODELS $R/field-marshal/target/release/examples/speed $NETS 450 100 800000 40 4k1w2048n512 > out.$i 2>&1; r=$?; mark end
  echo "round $i, spare $W, $(date -u +%T), $f% free"; grep "new lines a move" out.$i | cut -c1-110; [ $r = 0 ] || tail -3 out.$i; done
trap - EXIT; (cd $V && data/bin/fleet resume quarter-master); date -u +"%T quarter-master resumed"
sleep 45; mark "quarter-master"; sleep 300; mark end; kill $C $Y; date -u +"%T done"

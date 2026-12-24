#!/bin/sh
# quarter-master pauses between two games; the engine bot (spare 2) thinks in its place for about nine minutes; five minutes with quarter-master before and after
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine4; export NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix MODELS=$S/engine/models GPUSEARCH_BUSY=1; R=/Volumes/Projects/victris-ocean; V=/Volumes/Projects/victris
while pgrep -f "engine3/release.sh" >/dev/null; do sleep 4; done
: > parts.log; : > cores.log; python3 -I cores.py cores.log & C=$!; python3 -I mem.py mem.log & M=$!
back() { cd $V; data/bin/fleet resume quarter-master; date -u +"%T quarter-master resumed"; kill $C $M; }
mark() { echo "$(date +%s) $1" >> parts.log; }
date -u +"%T with quarter-master"; mark "quarter-master"; sleep 300; mark end
trap back EXIT; trap 'exit 1' TERM INT HUP
(cd $V && data/bin/fleet stop quarter-master --reason "paused for ten minutes for a speed test")
L=$V/logs/quarter-master/quarter-master-2026-12-23.jsonl; i=0
while :; do n=$(tail -1 $L | cut -c1-14); m=$(stat -f %m $L); [ $(($(date +%s) - m)) -ge 12 ] && break; i=$((i + 1)); [ $i -gt 240 ] && { echo "it is still playing"; exit 1; }; sleep 2; done
date -u +"%T it has stopped"; tail -1 $L | cut -c1-120
for i in 1 2 3 4 5 6 7 8 9 10; do f=$(memory_pressure | tail -1 | tr -dc 0-9); [ "$f" -ge 18 ] || { echo "too little memory: $f%"; exit 1; }
  if [ $((i % 2)) = 0 ]; then k="engine 130k"; M=130000; else k=engine; M=4000000000; fi
  export GPUSEARCH_FROM=$(($(date +%s) + 5)); (sleep 5; mark "$k") &
  GPUSEARCH_MOST=$M GPUSEARCH_SPARE=2 GPUSEARCH_MODELS=$MODELS $R/field-marshal/target/release/examples/speed $NETS 450 100 800000 40 3k1w2048n512 > out.$i 2>&1; r=$?; mark end
  echo "round $i, $k, $(date -u +%T), $f% free"; grep "new lines a move" out.$i | cut -c1-110; [ $r = 0 ] || echo "the program stopped: $(grep -o "Err.*" out.$i | head -1)"; done
trap - EXIT; (cd $V && data/bin/fleet resume quarter-master); date -u +"%T quarter-master resumed"
sleep 45; mark "quarter-master"; sleep 300; mark end; kill $C $M; date -u +"%T done"

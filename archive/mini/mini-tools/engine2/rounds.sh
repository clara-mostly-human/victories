#!/bin/sh
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine2; export NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix MODELS=$S/engine/models; R=/Volumes/Projects/victris-engine; export GPUSEARCH_BUSY=1
CARGO_BUILD_JOBS=4 taskpolicy -b sh engine-check.sh $R build || { tail -20 engine-check.txt; exit 1; }
date -u +"%T built"; while pgrep -f "qm13/fixed3.sh" >/dev/null; do sleep 3; done; sleep 5
date -u +"%T values"; sh engine-check.sh $R values || exit 1
date -u +"%T alone"; sh engine-check.sh $R alone
date -u +"%T rounds"
python3 -I cores.py cores.log & C=$!; trap 'kill $C' EXIT
: > parts.log
rest() { echo "$(date +%s) pause" >> parts.log; sleep 60; echo "$(date +%s) end" >> parts.log; }
one() { f=$(memory_pressure | tail -1 | tr -dc 0-9); [ "$f" -ge 18 ] || { echo "too little memory: $f%"; exit 1; }
  export GPUSEARCH_FROM=$(($(date +%s) + 6)); (sleep 6; echo "$(date +%s) spare $1" >> parts.log) &
  echo "spare $1, $(date -u +%T), $f% of the memory free"
  GPUSEARCH_SPARE=$1 GPUSEARCH_MODELS=$MODELS $R/field-marshal/target/release/examples/speed $NETS 450 100 800000 40 3k1w2048n512 > out.$1 2>&1; r=$?; echo "$(date +%s) end" >> parts.log
  cat out.$1 >> rounds-full.txt; grep "new lines a move\|begins\|Neural Engine at" out.$1 | cut -c1-900; [ $r = 0 ] || exit 1; }
i=0; while [ $i -lt 9 ]; do i=$((i + 1)); rest; one 1; rest; one 2; n=$(python3 -I live.py count); echo "round $i: least moves of a deciding bot $n"; [ "$n" -ge 100 ] && break; done
date -u +"%T done"

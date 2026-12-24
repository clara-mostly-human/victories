#!/bin/sh
# four rounds: a minute with one engine bot at background priority, a minute without; after the fixed-lines check
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine; export GPUSEARCH_BUSY=1
while pgrep -f "qm13/fixed3.sh|target-test/release/deps/ocean" >/dev/null; do sleep 5; done; sleep 10
python3 -I cores.py cores2.log & C=$!; trap 'kill $C' EXIT
for i in 1 2 3 4; do
  echo "$(date +%s) bots 0 0" >> parts2.log; sleep 60; echo "$(date +%s) end" >> parts2.log
  [ "$(memory_pressure | tail -1 | tr -dc 0-9)" -ge 18 ] || { echo "too little memory"; exit 1; }
  export GPUSEARCH_FROM=$(($(date +%s) + 6)); (sleep 6; echo "$(date +%s) bots 0 1 background" >> parts2.log) &
  GPUSEARCH_MODELS=$S/engine/models taskpolicy -b /Volumes/Projects/victris-engine/field-marshal/target/release/examples/speed /Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix 450 100 800000 40 3k1w2048n512 2>&1 | grep "new lines a move\|begins" | cut -c1-200
  echo "$(date +%s) end" >> parts2.log
done
date -u +%T

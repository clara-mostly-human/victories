#!/bin/sh
Q=/private/tmp/claude-501/s/780094771699/scratchpad/qm13; cd $Q; W=/Volumes/Projects/victris-ocean
while pgrep -f "sh more2.sh|deps/ocean-" >/dev/null; do sleep 4; done; sleep 12
while pgrep -f "sh more2.sh|deps/ocean-" >/dev/null; do sleep 4; done
date -u +"%T building"; (cd $W && git apply $Q/calm.patch && cd field-marshal && CARGO_BUILD_JOBS=3 taskpolicy -b cargo build --release -p marshal > $Q/build-eng.log 2>&1) || { tail -5 $Q/build-eng.log; exit 1; }
cp $W/field-marshal/target/release/marshal $Q/marshal-calm-eng
one() { mkdir -p $Q/logs-$1-$4; sed "s#/qm13/logs#/qm13/logs-$1-$4#g" duel-log.mjs > duel-$1-$4.mjs
  NO_PONDER=1 node duel-$1-$4.mjs --a $2 --a-playbooks $Q/$3.json --b $Q/marshal-calm-old --b-playbooks $Q/bit.json --games 4 --seed 73 --max-load 100 --pause-file $Q/none --map $4 > games-$1-$4.jsonl 2>&1
  date -u +"%T $1 $4"; cut -c1-200 games-$1-$4.jsonl; }
for m in columns-21 pillars-21; do one eng0 $Q/marshal-calm-eng v16it $m; echo "231f24418, switches off, against r83:"; python3 -I cmp.py logs-old-$m logs-eng0-$m; done
date -u +"%T done"

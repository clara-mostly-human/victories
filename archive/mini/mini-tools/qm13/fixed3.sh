#!/bin/sh
Q=/private/tmp/claude-501/s/780094771699/scratchpad/qm13; cd $Q
while pgrep -f "sh lineups.sh|target-test/release/deps/ocean" >/dev/null; do sleep 5; done; sleep 8
while pgrep -f "sh lineups.sh|target-test/release/deps/ocean" >/dev/null; do sleep 5; done
date -u +"%T building"
(cd /Volumes/Projects/victris-odds/field-marshal && CARGO_BUILD_JOBS=4 taskpolicy -b cargo build --release -p marshal > $Q/build-odds.log 2>&1) || { tail -5 $Q/build-odds.log; exit 1; }
cp /Volumes/Projects/victris-odds/field-marshal/target/release/marshal $Q/marshal-calm-odds
one() { mkdir -p $Q/logs-$1-$4; sed "s#/qm13/logs#/qm13/logs-$1-$4#g" duel-log.mjs > duel-$1-$4.mjs
  NO_PONDER=1 node duel-$1-$4.mjs --a $2 --a-playbooks $Q/$3.json --b $Q/marshal-calm-old --b-playbooks $Q/bit.json --games 4 --seed 73 --max-load 100 --pause-file $Q/none --map $4 > games-$1-$4.jsonl 2>&1
  date -u +"%T $1 $4"; cut -c1-260 games-$1-$4.jsonl; }
for m in columns-21 pillars-21; do
  one odds0 $Q/marshal-calm-odds v16it $m; echo "off against r83:"; python3 -I cmp.py logs-old-$m logs-odds0-$m
  one odds2 $Q/marshal-calm-odds v16odds $m; echo "on against r83:"; python3 -I cmp.py logs-old-$m logs-odds2-$m
done

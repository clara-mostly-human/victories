#!/bin/sh
# 7b186c03a at fixed lines on the processor: with both new switches off against r83 (as c8f276f02, whose mend is in the GPU's search only), then on
Q=/private/tmp/claude-501/s/780094771699/scratchpad/qm13; cd $Q; W=/Volumes/Projects/victris-mend
(cd $W && git apply $Q/calm.patch && cd field-marshal && CARGO_BUILD_JOBS=3 taskpolicy -b cargo build --release -p marshal > $Q/build-list.log 2>&1; r=$?; cd $W && git apply -R $Q/calm.patch; exit $r) || { tail -5 $Q/build-list.log; exit 1; }
cp $W/field-marshal/target/release/marshal $Q/marshal-calm-list; date -u +"%T built"
one() { mkdir -p $Q/logs-$1-$4; sed "s#/qm13/logs#/qm13/logs-$1-$4#g" duel-log.mjs > duel-$1-$4.mjs
  NO_PONDER=1 node duel-$1-$4.mjs --a $2 --a-playbooks $Q/$3.json --b $Q/marshal-calm-old --b-playbooks $Q/bit.json --games 4 --seed 73 --max-load 100 --pause-file $Q/none --map $4 > games-$1-$4.jsonl 2>&1; }
for m in columns-21 pillars-21; do one list0 $Q/marshal-calm-list v16it $m; echo "switches off against r83, $m, $(date -u +%T):"; python3 -I cmp.py logs-old-$m logs-list0-$m
one list2 $Q/marshal-calm-list v16list $m; echo "switches on against r83, $m, $(date -u +%T):"; python3 -I cmp.py logs-old-$m logs-list2-$m | grep "^a"; tail -1 games-list2-$m.jsonl | cut -c1-120; done
date -u +"%T done"

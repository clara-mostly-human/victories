#!/bin/sh
# compiles the next ocean.rs, runs it three times after the measurement, then builds foot-soldier's release if all three pass
S=/private/tmp/claude-501/s/780094771699/scratchpad; C=cdbc3bb0b; cd /Volumes/Projects/victris-ocean || exit 1
git fetch -q origin claude/project-thread-xg7ap1 && git diff --stat fcead2153 $C | cat && git checkout -q --detach $C || exit 1
cd field-marshal; CARGO_BUILD_JOBS=2 taskpolicy -b cargo test --release -p victris-gpusearch --test ocean --no-run > $S/engine3/ocean-build.log 2>&1 || { tail -5 $S/engine3/ocean-build.log; exit 1; }
T=$PWD/$(grep -o "target/release/deps/ocean-[0-9a-f]*" $S/engine3/ocean-build.log); date -u +"%T compiled"
while pgrep -f "engine3/place.sh" >/dev/null; do sleep 3; done
while [ -e $S/engine3/hold ]; do sleep 3; done
cd crates/gpusearch; ok=0
for i in 1 2 3; do $T --nocapture > $S/engine3/ocean$i.txt 2>&1 && ok=$((ok + 1)); date -u +"%T run $i"; grep "wave [0-9]* (\|trees part\|test result" $S/engine3/ocean$i.txt | cut -c1-500; done
echo "$ok of 3 pass"; [ $ok = 3 ] || exit 1
cd /Volumes/Projects/victris; CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --note "foot-soldier: r83's search with its network read by the Neural Engine (tree_pv_flow_engine), leaving the fast cores to the others (tree_pv_flow_spare); both off by default" > $S/engine3/release.log 2>&1; echo "release exit $?"; date -u +%T; tail -5 $S/engine3/release.log | cut -c1-250

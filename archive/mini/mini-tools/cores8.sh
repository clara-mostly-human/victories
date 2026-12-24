#!/bin/sh
# runs the test that stopped v14's release 8 times at the release's low priority and keeps the output of each failure
S=/private/tmp/claude-501/s/780094771699/scratchpad; T=/Volumes/Projects/victris/data/build/target-test/release/deps/cores-c0f7e26714d92ded
cd /Volumes/Projects/victris-ocean/field-marshal/crates/gpusearch
for i in 1 2 3 4 5 6 7 8; do taskpolicy -b nice -n 20 $T > $S/mend/cores-$i.log 2>&1; echo "$(date -u +%T) run $i exit $? $(grep "FAILED\|panicked" $S/mend/cores-$i.log | head -4 | tr '\n' ' ' | cut -c1-500)"; done

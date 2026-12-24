#!/bin/sh
# quarter-master v14, second build: 63310cd40 = b2b0a5e0f plus the joint test's rewrite (a compiler crash). Goes live when the release has passed. Way back: quarter-master.v13.json with r86-9a7ccb5
S=/private/tmp/claude-501/s/780094771699/scratchpad; C=63310cd40; L=$S/release-v14c.log; export CARGO_BUILD_JOBS=4
cd /Volumes/Projects/victris; P=fleet/playbooks; date -u +"%T build $C"
taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --note "quarter-master v14: the joined program (Neural Engine build with the mend for late answers, dodge rule, mix and hidden-step rule behind switches)" > $L 2>&1; echo "exit $?"
grep "^release r" $L || { date -u +"%T the release failed"; grep "test result: F\|panicked\|^fleet: \|^error" $L | cut -c1-250; exit 1; }
R=$(grep "^release r" $L | awk '{print $2}')
set -e
grep -q $C data/releases/$R/release.json; cmp $P/quarter-master.json $P/quarter-master.v13.json
cp $P/quarter-master.v14.json $P/quarter-master.json.tmp && mv $P/quarter-master.json.tmp $P/quarter-master.json
data/bin/fleet deploy quarter-master $R --version v14 --force "mend for late answers, the GPU scouts' networks (pillars 200), the searched dodge on columns and pillars"
date -u +"%T deployed"

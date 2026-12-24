#!/bin/sh
# after the measurement: compile 8df025d73 (its Metal code for the first time), its GPU tests, then the four lists on the same positions
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200
while pgrep -f "engine4/place2.sh" >/dev/null; do sleep 4; done
cd /Volumes/Projects/victris-mend/field-marshal; export CARGO_BUILD_JOBS=3
taskpolicy -b cargo build --release -p victris-gpusearch --example speed > $S/mend/next.log 2>&1 && taskpolicy -b cargo test --release -p victris-gpusearch --test metal --test kernels --no-run >> $S/mend/next.log 2>&1 || { tail -20 $S/mend/next.log; exit 1; }
date -u +"%T compiled"; X=$PWD/target/release/examples/speed; cd crates/gpusearch
for t in metal kernels; do python3 -I $S/quiet2.py >/dev/null; T=../../$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/next.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$N $T --nocapture 2>&1 | grep "values off\|test result\|panicked" | cut -c1-220; done
for w in "2w2048n512c3,2w2048n512c7,2w2048n512c15,2w2048n512c31" "2w2048n512c31,2w2048n512c15,2w2048n512c7,2w2048n512c3"; do python3 -I $S/quiet2.py >/dev/null; date -u +%T; $X $N 450 100 1000000 30 $w 2>&1 | grep "new lines a move\|panicked"; done; date -u +"%T done"

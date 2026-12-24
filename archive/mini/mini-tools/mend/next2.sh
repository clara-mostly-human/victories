#!/bin/sh
# after the engine measurement: one build of 43e5fcf3b (holds 8df025d73): GPU tests, the four lists there and back, the mixed last choice twice
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200
while pgrep -f "engine5/run4.sh" >/dev/null; do sleep 4; done
cd /Volumes/Projects/victris-mend && git checkout -q --detach 43e5fcf3b && cd field-marshal; export CARGO_BUILD_JOBS=3
taskpolicy -b nice cargo build --release -p victris-gpusearch --example speed > $S/mend/next.log 2>&1 && taskpolicy -b nice cargo test --release -p victris-gpusearch --test metal --test kernels --no-run >> $S/mend/next.log 2>&1 || { tail -20 $S/mend/next.log; exit 1; }
date -u +"%T compiled"; X=$PWD/target/release/examples/speed; D=$PWD; cd crates/gpusearch
for t in metal kernels; do python3 -I $S/quiet2.py >/dev/null; T=$D/$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/next.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$N $T --nocapture 2>&1 | grep "values off\|test result\|panicked" | cut -c1-220; done
for w in "2k1w2048n512c31,2k1w2048n512c31m5,2k1w2048n512c31m10" "2k1w2048n512c31m10,2k1w2048n512c31m5,2k1w2048n512c31"; do python3 -I $S/quiet2.py >/dev/null; date -u +"%T mix"; $X $N 450 100 800000 12 $w 2>&1 | grep "new lines a move\|last choice\|panicked"; done
for w in "2w2048n512c3,2w2048n512c7,2w2048n512c15,2w2048n512c31" "2w2048n512c31,2w2048n512c15,2w2048n512c7,2w2048n512c3"; do python3 -I $S/quiet2.py >/dev/null; date -u +"%T lists"; $X $N 450 100 1000000 30 $w 2>&1 | grep "new lines a move\|panicked"; done; date -u +"%T done"

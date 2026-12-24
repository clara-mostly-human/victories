#!/bin/sh
# after the two releases: 48068d8 compiled in victris-mend, its GPU tests, a speed check (7 hundredths), then its release
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200
while pgrep -f "^sh .*two-releases.sh$" >/dev/null; do sleep 4; done
cd /Volumes/Projects/victris-mend && git checkout -q --detach 48068d8 && cd field-marshal; export CARGO_BUILD_JOBS=4
taskpolicy -b nice cargo build --release -p victris-gpusearch --example speed > $S/mend/v18.log 2>&1 && taskpolicy -b nice cargo test --release -p victris-gpusearch --test metal --test kernels --no-run >> $S/mend/v18.log 2>&1 || { tail -20 $S/mend/v18.log; exit 1; }
date -u +"%T compiled"; X=$PWD/target/release/examples/speed; D=$PWD; cd crates/gpusearch
for t in metal kernels; do python3 -I $S/quiet2.py >/dev/null; T=$D/$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/v18.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$N $T --nocapture 2>&1 | grep "values off\|test result\|panicked" | cut -c1-220; done
for w in "2k1w2048n512c31,2k1w2048n512c31m7" "2k1w2048n512c31m7,2k1w2048n512c31"; do python3 -I $S/quiet2.py >/dev/null; date -u +"%T speed"; $X $N 450 100 800000 20 $w 2>&1 | grep "new lines a move\|last choice\|panicked"; done
cd /Volumes/Projects/victris; date -u +"%T build 48068d8"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref 48068d8 --note "spy-master v18: 8aba84ab9 plus the last choice as a small game (tree_pv_mix), 7 hundredths of the move" > $S/release-48068d8.log 2>&1; echo "exit $?"; grep "test result: F\|FAILED\|panicked\|release r" $S/release-48068d8.log | tail -8 | cut -c1-200; date -u +"%T done"

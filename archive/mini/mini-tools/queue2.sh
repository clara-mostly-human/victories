#!/bin/sh
# spy-master v18 (48068d8) release again, then shock-trooper v23 (a13776345): GPU tests, speed with the open map's new network, release; then the engine bot's v14 (5623b3b62): metal, ocean, cores, release
S=/private/tmp/claude-501/s/780094771699/scratchpad; NN=/Volumes/Projects/victris/data/scout-nets; N=$NN/isolation-c220-p200-a50
export CARGO_BUILD_JOBS=4
rel() { cd /Volumes/Projects/victris; date -u +"%T build $1"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref $1 --note "$2" > $S/release-$1.log 2>&1; echo "exit $?"; grep "test result: F\|FAILED\|panicked\|release r" $S/release-$1.log | tail -8 | cut -c1-200; }
rel 48068d8 "spy-master v18: 8aba84ab9 plus the last choice as a small game (tree_pv_mix), 7 hundredths of the move"
if cd /Volumes/Projects/victris-mend && git checkout -q --detach a13776345 && cd field-marshal && taskpolicy -b nice cargo build --release -p victris-gpusearch --example speed > $S/mend/v23.log 2>&1 && taskpolicy -b nice cargo test --release -p victris-gpusearch --test metal --test kernels --test flow --no-run >> $S/mend/v23.log 2>&1; then
  date -u +"%T compiled a13776345"; X=$PWD/target/release/examples/speed; D=$PWD; cd crates/gpusearch
  for t in metal kernels flow; do python3 -I $S/quiet2.py >/dev/null; T=$D/$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/v23.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$N $T --nocapture 2>&1 | grep "values off\|test result\|panicked" | cut -c1-220; done
  for n in $NN/isolation-c220-p200 $N $N $NN/isolation-c220-p200; do python3 -I $S/quiet2.py >/dev/null; date -u +"%T speed $(basename $n)"; $X $n 450 100 800000 20 2k1w2048n512c31 2>&1 | grep "new lines a move\|panicked"; done
  rel a13776345 "shock-trooper v23: 8aba84ab9 plus the hidden-step rule (unseen_open), played on columns only, and the open map's own network"
else tail -20 $S/mend/v23.log; fi
if cd /Volumes/Projects/victris-ocean && git checkout -q --detach 5623b3b62 && cd field-marshal && taskpolicy -b nice cargo test --release -p victris-gpusearch --test metal --test ocean --test cores --no-run > $S/mend/v14.log 2>&1; then
  date -u +"%T compiled 5623b3b62"; D=$PWD; cd crates/gpusearch
  for t in metal ocean cores; do python3 -I $S/quiet2.py >/dev/null; T=$D/$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/v14.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$NN/isolation-c220-p140-mix GPUSEARCH_MODELS=$NN/isolation-c220-p140-mix-ane $T --nocapture 2>&1 | grep "values off\|^test \|test result\|panicked" | cut -c1-220; done
  cd $D && taskpolicy -b nice cargo build --release -p marshal --bin arena >> $S/mend/v14.log 2>&1 || tail -5 $S/mend/v14.log
  (sleep 60; date -u +"%T offline game beside the build"; ARENA_THINK=1 $D/target/release/arena --pairs 1 --threads 1 --a /Volumes/Projects/victris/fleet/playbooks/quarter-master.v14.json > $S/mend/v14-game.log 2>&1 & A=$!; sleep 420; kill $A; date -u +"%T offline game stopped") &
  rel 5623b3b62 "quarter-master v14: the engine bot with 8aba84ab9 merged in, and the mend for late answers (a search past its time goes before other programs and ends with what it has)"; wait
else tail -20 $S/mend/v14.log; fi; date -u +"%T done"

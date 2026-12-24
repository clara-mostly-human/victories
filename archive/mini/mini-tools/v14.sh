#!/bin/sh
# quarter-master v14 from the joined program, after the link's release: metal, ocean, cores tests, the values check with pillars 200, a 7-minute offline game beside its own release build, release
S=/private/tmp/claude-501/s/780094771699/scratchpad; NN=/Volumes/Projects/victris/data/scout-nets; export CARGO_BUILD_JOBS=4
while ! grep -q "^release r\|^fleet: " $S/release-link.log 2>/dev/null; do sleep 10; done
cd /Volumes/Projects/victris-ocean; git fetch -q origin claude/project-thread-a6xzov
C=5081cc902; git cat-file -e b2b0a5e91^{commit} 2>/dev/null && C=b2b0a5e91; echo $C > $S/mend/v14.commit; date -u +"%T v14 is $C"
if git checkout -q --detach $C && cd field-marshal && taskpolicy -b nice cargo test --release -p victris-gpusearch --test metal --test ocean --test cores --no-run > $S/mend/v14.log 2>&1; then
  date -u +"%T compiled $C"; D=$PWD; cd crates/gpusearch
  for t in metal ocean cores; do python3 -I $S/quiet2.py >/dev/null; T=$D/$(grep -o "target/release/deps/$t-[0-9a-f]*" $S/mend/v14.log | tail -1); echo "test $t"; GPUSEARCH_NETS=$NN/isolation-c220-p140-mix GPUSEARCH_MODELS=$NN/isolation-c220-p140-mix-ane $T --nocapture 2>&1 | grep "values off\|^test \|test result\|panicked" | cut -c1-220; done
  echo "values with pillars 200"; sh $S/ane200.sh
  cd $D && taskpolicy -b nice cargo build --release -p marshal --bin arena >> $S/mend/v14.log 2>&1 || tail -5 $S/mend/v14.log
  (sleep 60; date -u +"%T offline game beside the build"; ARENA_THINK=1 $D/target/release/arena --pairs 1 --threads 1 --a /Volumes/Projects/victris/fleet/playbooks/quarter-master.v14.json > $S/mend/v14-game.log 2>&1 & A=$!; sleep 420; kill $A; date -u +"%T offline game stopped") &
  cd /Volumes/Projects/victris; date -u +"%T build $C"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --note "quarter-master v14: the joined program (Neural Engine build with the mend for late answers, dodge rule, mix and hidden-step rule behind switches)" > $S/release-v14.log 2>&1; echo "exit $?"; grep "test result: F\|panicked\|^release\|^fleet: " $S/release-v14.log | cut -c1-250; wait
else tail -20 $S/mend/v14.log; fi; date -u +"%T done"

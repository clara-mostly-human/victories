#!/bin/sh
# shock-trooper v24 from main 5796bb4ba: ends the timing after two rounds, builds the release and main's test program at low priority, check-mac.sh with network 90 on the GPU and the Neural Engine, speed test, then 12 duel games against v23 (r88-a137763) in shock-trooper's place with spy-master off. Nothing goes live here
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; P=$V/fleet/playbooks; M=$S/mend; C=5796bb4ba; N=$V/data/scout-nets/isolation-c220-p200-a90-ane; D=$S/duel24; export CARGO_BUILD_JOBS=4
sh $S/end2.sh 2; cd $V
date -u +"%T release"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --no-tests --note "main $C: shock-trooper v24; all tests run on GitHub, chip tests on the mini" > $M/release-v24.log 2>&1; echo "release exit $?"; tail -3 $M/release-v24.log | cut -c1-250
R=$V/data/releases/r91-5796bb4; [ -s $R/marshal ] || { echo "no release"; ls -d $V/data/releases/r9*; exit 1; }
cd /Volumes/Projects/victris-link; git stash list | head -1; git diff --quiet || git commit -qam "speed: how many positions a batch waits for (f)

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"; git checkout -q --detach $C || exit 1; cd field-marshal
taskpolicy -b nice -n 20 cargo build --release --locked -p victris-fleet > $M/fleet24.log 2>&1; echo "fleet exit $?"; cp target/release/fleet $S/fleet-main24
export GPUSEARCH_NETS=$N GPUSEARCH_MODELS=$N; taskpolicy -b nice -n 20 cargo test --release --locked -p victris-gpusearch --lib --test metal --test memory --test pause --test shots --test undone --no-run > $M/check24-build.log 2>&1; echo "compiled exit $?"
python3 -I $S/quiet2.py; date -u +"%T check-mac"; bash tools/check-mac.sh $N $N > $M/check24.log 2>&1; echo "check-mac exit $?"; grep "test result\|panicked\|FAILED\|NOT CHECKED\|all right" $M/check24.log | cut -c1-200
rm -rf $D; mkdir -p $D/v24/playbooks $D/v23/playbooks; ln -s $R/marshal $D/v24/marshal; ln -s $V/data/releases/r88-a137763/marshal $D/v23/marshal
cp $P/shock-trooper.v24.json $D/v24/playbooks/default.json; cp $P/shock-trooper.v23-steps-pillars.json $D/v23/playbooks/default.json
unset GPUSEARCH_NETS GPUSEARCH_MODELS; F=$S/fleet-main24; cd $V; python3 -I $S/quiet2.py
data/bin/fleet stop spy-master --reason "speed and play test of shock-trooper v24 against v23 on the same GPU"; n=0; while [ $n -lt 60 ]; do pgrep -f "bot spy-master" >/dev/null || break; n=$((n+1)); sleep 5; done
date -u +"%T speed (spy-master is off)"; $F speed $D/v23 $D/v24 $D/v24 $D/v23 2>&1 | grep -v "^gpu" | cut -c1-300
date -u +"%T duel"; $F duel $D/v24 $D/v23 --games 12 --at-once 1 --seed 1 > $M/duel24.log 2>$M/duel24.err & d=$!
T=$(python3 -I -c 'import tempfile;print(tempfile.gettempdir())')/fleet-test-$d; mkdir -p $D/logs
while kill -0 $d 2>/dev/null; do cp -R $T/. $D/logs/ 2>/dev/null; sleep 5; done; wait $d; echo "duel exit $?"
date -u +"%T duel done"; grep -v '^{' $M/duel24.log | cut -c1-300; python3 -I $S/duelsum.py $M/duel24.log $D/logs

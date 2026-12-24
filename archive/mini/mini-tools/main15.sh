#!/bin/sh
# main's commit 3b25137ab on the mini, all at low priority: the release (GitHub ran all tests of this commit), then joint.rs and check-mac.sh on the chip with v15's networks. Nothing goes live here
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200-a90-ane; C=3b25137ab; M=$S/mend; export CARGO_BUILD_JOBS=4
cd /Volumes/Projects/victris; date -u +"%T release"
taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --no-tests --note "main $C: quarter-master v15; all tests ran on GitHub, chip tests on the mini" > $M/release-v15.log 2>&1; echo "release exit $?"; tail -3 $M/release-v15.log | cut -c1-250
cd /Volumes/Projects/victris-link; [ -z "$(git status -s)" ] || { echo "worktree not clean"; exit 1; }; git checkout -q --detach $C || exit 1; cd field-marshal; export GPUSEARCH_NETS=$N GPUSEARCH_MODELS=$N
date -u +"%T joint"; taskpolicy -b nice -n 20 cargo test --release --locked -p victris-gpusearch --test joint -- --nocapture > $M/joint-v15.log 2>&1; echo "joint exit $?"
grep "^test \|test result\|^error\|panicked\|compiler" $M/joint-v15.log | cut -c1-240
date -u +"%T check-mac"; taskpolicy -b nice -n 20 cargo test --release --locked -p victris-gpusearch --test metal --test memory --test pause --test shots --test undone --no-run > $M/check15-build.log 2>&1; echo "compiled exit $?"
bash tools/check-mac.sh $N $N > $M/check15.log 2>&1; echo "check-mac exit $?"
grep "^test \|test result\|values off\|Neural Engine\|panicked\|NOT CHECKED\|all right" $M/check15.log | cut -c1-240; date -u +"%T done"

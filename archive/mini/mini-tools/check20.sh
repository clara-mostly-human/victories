#!/bin/sh
# pull request 20's head $1 on the mini at low priority: check-mac.sh with network 90's Neural Engine models. Nothing goes live here
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200-a90-ane; M=$S/mend; export CARGO_BUILD_JOBS=4 GPUSEARCH_NETS=$N GPUSEARCH_MODELS=$N
cd /Volumes/Projects/victris-link; [ -z "$(git status -s)" ] || { echo "worktree not clean"; exit 1; }; git checkout -q --detach $1 || exit 1; git log -1 --format='%h %s'; cd field-marshal
date -u +"%T compile"; taskpolicy -b nice -n 20 cargo test --release --locked -p victris-gpusearch --no-run > $M/check20-build.log 2>&1; echo "compiled exit $?"
python3 -I $S/quiet2.py; date -u +"%T check-mac"; bash tools/check-mac.sh $N $N > $M/check20.log 2>&1; echo "check-mac exit $?"
grep "^test \|test result\|values off\|Neural Engine\|panicked\|NOT CHECKED\|all right" $M/check20.log | cut -c1-240; date -u +"%T done"

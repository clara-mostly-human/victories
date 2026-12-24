#!/bin/sh
# builds main (4ca1f301e) once at low priority and runs its tools/check-mac.sh with v14's networks, after v14 is live and spy-master v19's offline games are over. No release, no restart
S=/private/tmp/claude-501/s/780094771699/scratchpad; NN=/Volumes/Projects/victris/data/scout-nets; C=4ca1f301e; L=$S/mend/main-build.log; export CARGO_BUILD_JOBS=4
while pgrep -f "scratchpad/v14c.sh|scratchpad/v19b.sh" >/dev/null; do sleep 10; done
cd /Volumes/Projects/victris-link; [ -z "$(git status -s)" ] || { echo "worktree not clean"; exit 1; }; git checkout -q --detach $C || exit 1
cd field-marshal; date -u +"%T build $(git log -1 --format=%h)"; rustc --version
taskpolicy -b nice -n 20 cargo build --release --locked --workspace > $L 2>&1; echo "build exit $?"
taskpolicy -b nice -n 20 cargo test --release --locked --workspace --no-run >> $L 2>&1; echo "tests compiled, exit $?"; grep "^error\|panicked\|could not compile" $L | cut -c1-250; grep "Executable.*joint" $L | tail -1
date -u +"%T check-mac"; python3 -I $S/quiet2.py; sh -c "bash tools/check-mac.sh $NN/isolation-c220-p200-ane $NN/isolation-c220-p200-ane" > $S/mend/main-check.log 2>&1; echo "check-mac exit $?"
grep "^test \|test result\|values off\|Neural Engine\|panicked\|NOT CHECKED\|all right" $S/mend/main-check.log | cut -c1-240; date -u +"%T done"

#!/bin/sh
# after the timings of next2.sh: both releases, one after the other, at background priority
cd /Volumes/Projects/victris; S=/private/tmp/claude-501/s/780094771699/scratchpad
while pgrep -f "^sh .*mend/next2.sh$" >/dev/null; do sleep 4; done
export CARGO_BUILD_JOBS=4
for r in "9a7ccb570 the engine bot: the Neural Engine reads the network, slow cores make its batches, nothing on the GPU" "8aba84ab9 the scouts' next build: shorter turn list, dodging a seen shot, playbook with the open map's own network"; do
  c=${r%% *}; date -u +"%T build $c"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref $c --note "${r#* }" > $S/release-$c.log 2>&1; echo "exit $?"; grep "test result: F\|FAILED\|panicked\|release r" $S/release-$c.log | tail -8 | cut -c1-200; done; date -u +"%T done"

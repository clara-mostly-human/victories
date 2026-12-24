# the link's release as soon as v23's is through, then the queue (pid 86721, held) goes on with v14
S=/private/tmp/claude-501/s/780094771699/scratchpad; export CARGO_BUILD_JOBS=4
while ! grep -q "^release r\|^fleet: " $S/release-a13776345.log; do sleep 5; done; grep "^release r\|^fleet: \|test failed" $S/release-a13776345.log
while [ ! -f $S/link/commit ]; do sleep 5; done; C=$(cat $S/link/commit)
cd /Volumes/Projects/victris; date -u +"%T build $C"; taskpolicy -b nice -n 20 data/bin/fleet release build --ref $C --note "foot-soldier with its brain on the Air: 48068d8 plus the link, with a local brain for late answers" > $S/release-link.log 2>&1; echo "exit $?"; grep "test result: F\|panicked\|^release\|^fleet: " $S/release-link.log | cut -c1-250
kill -CONT 86721; date -u +"%T the queue goes on"

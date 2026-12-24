#!/bin/sh
# after the engine bot's release: the two GPU scouts' release with the mended sums, all tests. Its first argument only keeps the measurement waiting
while kill -0 $2 2>/dev/null; do sleep 2; done
cd /Volumes/Projects/victris; date -u +"%T building"
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 data/bin/fleet release build --ref c8f276f02 --note "spy-master and shock-trooper: r83's program with large sums of results rounded by chance (fault 31, ec289186a fitted onto e4d019dbc)" > /private/tmp/claude-501/s/780094771699/scratchpad/mend/release.log 2>&1; echo "release exit $?"; date -u +%T; tail -4 /private/tmp/claude-501/s/780094771699/scratchpad/mend/release.log | cut -c1-250

#!/bin/sh
# builds 883a49d6c's speed test on the slow cores; then both GPU scouts out after their games, same -> holds -> ways (stops at a fault), both straight back whatever happens
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; K=$S/waves-kit7; W=/Volumes/Projects/victris-waves
cd $K
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $K/mini-check-7.sh $W build > $K/build.out 2>&1; r=$?; date -u +"%T build exit $r"; [ $r = 0 ] || exit 1
back() { [ -n "$c" ] && kill $c; cd $V; data/bin/fleet resume spy-master; data/bin/fleet resume shock-trooper; date -u +"%T both set back"; }
c=
trap back EXIT
trap 'exit 1' INT TERM HUP
cd $V
for b in spy-master shock-trooper; do data/bin/fleet stop $b --reason "about 6 minutes: speed test of the whole-chip search on a quiet GPU"; done
n=0
while pgrep -f "releases/.*/marshal --bot (spy-master|shock-trooper)" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 420 ] && { echo "a scout did not stop"; exit 1; }; done
date -u +"%T both out"
( while :; do echo "$(date -u +%T) $(ps -Ao pcpu,command | grep 'marshal --bot' | grep -v grep | grep -v caffeinate | sed -E 's/^ *([0-9.]+) .*--bot ([a-z-]+).*/\2 \1%/' | tr '\n' ' ') load $(sysctl -n vm.loadavg)"; sleep 5; done ) > $K/cpu.log & c=$!
cd $K
part() { date -u +"%T $1"; date -u +"%T $1" >> $K/cpu.log; perl -e 'alarm 420; exec @ARGV' sh $K/mini-check-7.sh $W $1 > $K/$1.out 2>&1; echo "$1 exit $?"; }
part same
if ! grep -q "test result: ok" same.out || grep -qE "FAILED|panicked|error" same.out; then echo "same is not clean, stopping"; exit 1; fi
export SET=together=8; part holds
if [ "$(grep -cx '0 wrong' holds.out)" != 2 ] || grep -q panicked holds.out; then echo "holds is not clean, stopping"; exit 1; fi
part ways
date -u +"%T done"

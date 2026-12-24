#!/bin/sh
# both GPU scouts out of matches after their games, the three timed parts, both straight back whatever happens
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; K=$S/waves-kit4; D=$(date -u +%Y-%m-%d)
# not before 5:30 PM local (22:30Z), and only with the programs built
while [ "$(date -u +%s)" -lt 1797978600 ]; do sleep 10; done
grep -q "^exit 0" $K/build.log || { echo "not built"; exit 1; }
back() { cd $V; data/bin/fleet resume spy-master; data/bin/fleet resume shock-trooper; date -u +"%T both set back"; }
trap back EXIT
trap 'exit 1' INT TERM HUP
cd $V
for b in spy-master shock-trooper; do data/bin/fleet stop $b --reason "about 9 minutes: speed test of the whole-chip search on a quiet GPU"; done
n=0
while pgrep -f "releases/.*/marshal --bot (spy-master|shock-trooper)" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 420 ] && { echo "a scout did not stop"; exit 1; }; done
date -u +"%T both out"
( while :; do echo "$(date -u +%T) $(ps -Ao pcpu,command | grep 'marshal --bot' | grep -v grep | grep -v caffeinate | sed -E 's/^ *([0-9.]+) .*--bot ([a-z-]+).*/\2 \1%/' | tr '\n' ' ') load $(sysctl -n vm.loadavg)"; sleep 5; done ) > $K/cpu.log & c=$!
cd $K
for p in holds ways; do date -u +"%T $p"; date -u +"%T $p" >> $K/cpu.log; perl -e 'alarm 600; exec @ARGV' sh $K/mini-check-4.sh /Volumes/Projects/victris-waves $p > $K/$p.out 2>&1; echo "$p exit $?"; if [ $p = holds ] && ! grep -qE ": 0 faults" $K/holds.out; then echo "holds is not clean, so no ways"; break; fi; done
if grep -qE ": 0 faults" $K/holds.out; then date -u +"%T both-at-once"; date -u +"%T both-at-once" >> $K/cpu.log; perl -e 'alarm 480; exec @ARGV' sh $K/mini-check-5.sh /Volumes/Projects/victris-waves > $K/five.out 2>&1; echo "five exit $?"; fi
kill $c; date -u +"%T done"

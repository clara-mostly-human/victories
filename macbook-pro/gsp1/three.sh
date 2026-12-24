#!/bin/bash
# STORE and LIMIT in the environment: GB. others.txt: how many cores the programs that are not mine take, every 5 s
# three.sh [STEP..]: speed, steps, sweep of the self-play program one after the other. Ended under 12% free memory, or when 500 MB more is swapped out; or by the file stop
S=/Users/me/Projects/victris/scratch; cd $S/gsp1/gsp; . $S/env.sh
swap() { sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'; }
free() { memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }
say() { echo "$(date +%T) $*"; }
w=$(swap); n=0
for s in ${*:-speed steps sweep}; do
  low=100; most=0; say "$s begins, $(free)% free, $(swap) MB swapped out"
  ./m1max.sh $s > $s.print 2>&1 & p=$!; e=
  while kill -0 $p 2>/dev/null; do
    f=$(free); [ $f -lt $low ] && low=$f; q=$(swap); [ $q -gt $most ] && most=$q
    if [ $f -lt 12 ] || [ $q -gt $((w+500)) ] || [ -e ../stop ]; then e=1; say "$s stopped by my watch: $f% free, $q MB swapped out"; all $p; fi
    m=$(grep -h '^forest,' out/$( [ $s = speed ] && echo pillars || echo steps ).log 2>/dev/null | head -1 | sed 's/.*; \([0-9]*\) MB in use.*/\1/')
    [ $s = speed ] && [ -n "$m" ] && [ $m -lt $((STORE*1000000000/1048576)) ] && { e=1; say "$s stopped: only $m MB in use, less than the store of $STORE GB"; all $p; }
    [ $((n=n+1)) = 5 ] && { n=0; ps -axo %cpu,comm | awk -v t=$(date +%T) '!/ownplay|m1max.sh/ {a+=$1} /node|python/ {b+=$1} /ownplay/ {o+=$1} END {printf "%s own %.1f, others %.1f cores, of these node and python %.1f\n",t,o/100,a/100,b/100}' >> others.txt; }
    sleep 1
  done; wait $p; c=$?
  say "$s over (exit $c); least free memory $low%, most swapped out $most MB"; cat $s.print
  [ -n "$e" ] || grep -q ENDED $s.print && { say "the rest is skipped"; break; }
done; say "three.sh over"

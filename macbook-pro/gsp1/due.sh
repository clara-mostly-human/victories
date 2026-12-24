#!/bin/bash
# due.sh SECONDS: ends after so many seconds, or as soon as the program ends itself, my watch steps in, games are held back, or the training is no longer there; prints what there is to send
cd /Users/me/Projects/victris/scratch/gsp1/gsp; b=$(grep -c 'ended\|LEAK\|NOT packed' run/log); m=$(grep -c 'only\|stops' ../mem.log); e=$(( $(date +%s) + $1 ))
while [ $(date +%s) -lt $e ] && [ $(grep -c 'ended\|LEAK\|NOT packed' run/log) = $b ] && [ $(grep -c 'only\|stops' ../mem.log) = $m ] && kill -0 $(cat run/main) 2>/dev/null; do sleep 5; done
date +%T; tail -6 run/log; ls -l out | awk '/txz/ {print $5,$9}'; tail -2 ../mem.log | cut -c1-420; ls root/pillars-21/nets | tail -1; sysctl -n vm.swapusage; memory_pressure -Q | tail -1

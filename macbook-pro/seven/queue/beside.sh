#!/bin/bash
# beside.sh: my frost solvers beside the GPU training. The training comes first: when less than 30% of the memory is free three looks in a row, or macOS warns for 2 seconds, one solver goes
# (changed 3:25 PM: warnings of 2.4 to 2.7 s came with two solvers, and the training ends itself at 3 s: so any warning over 1 s in ../../gsp1/level.log sends a solver away)
# (its answers stay); when more than 45% was free for 10 minutes, one comes back, up to `most` (a file with the number). File 54 follows when file 53 is taken. Ends with the file stop-beside.
Q=/Users/me/Projects/victris/scratch/seven/queue; cd $Q; lo=0; hi=0; w=0
say() { echo "$(date +%T) $*"; }
l=1; while [ ! -e stop-beside ]; do
  f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'); n=$(pgrep -f 'work2.sh fast$' | wc -l | tr -d ' ')
  [ $f -lt 30 ] && lo=$((lo+1)) || lo=0; [ $f -gt 45 ] && hi=$((hi+1)) || hi=0; c=$(awk '$4+0 >= 1 || / for [1-9]/ {n++} END {print n+0}' ../../gsp1/level.log); w=0; [ $c -gt ${c0:-$c} ] && w=2; c0=$c
  if [ $n -gt 0 ] && { [ $lo -ge 3 ] || [ $w -ge 2 ]; }; then say "$f% free, level $l, $n solvers: one goes"; ./yield-some.sh 1; lo=0; hi=0; w=0
  elif [ $hi -ge 300 ] && [ $n -lt $(cat most) ]; then say "$f% free, $n solvers: one more"; ./more.sh 1; hi=0; fi
  if [ -e later/54/a--00setfr9a-0090.q ] && [ -d claims/a--00setfr9p-0361 ]; then mv later/54/*.q in/; say "file 54 is in the queue"; fi
  for z in 1 2 3 4; do l=$(sysctl -n kern.memorystatus_vm_pressure_level); [ $l -gt 1 ] && q=$((${q:-0}+1)) || q=0; [ $q -ge 2 ] && [ $(pgrep -f 'work2.sh fast$' | wc -l) -gt 0 ] && { say "macOS warns: a solver goes at once"; ./yield-some.sh 1; q=0; hi=0; }; sleep .45; done
done

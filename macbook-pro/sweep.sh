#!/bin/zsh
# sweep.sh OUT "THREADS GAMES"...: each self-play setting for 13 s, and how many cores the solver got meanwhile
cd /Users/me/Projects/victris/scratch/selfplay/run
out=$1; shift
cpu() { ps -o time= -p $1 | awk '{n=split($1,a,":"); s=0; for(i=1;i<=n;i++) s=s*60+a[i]; print s}' }
for s in "$@"; do
  p=$(pgrep -f 'grow3 .*store arena5.store' | head -1)
  c0=$(cpu $p); t0=$(perl -MTime::HiRes=time -e 'print time')
  r=$(./batchplay lessons columns-21 nets/x2.json try ${=s} 3200 9000000 0.0036 2>&1 | tail -1)
  c1=$(cpu $p); t1=$(perl -MTime::HiRes=time -e 'print time')
  echo "$s | $r | solver used $(echo "scale=2; ($c1-$c0)/($t1-$t0)" | bc) cores on $(cat ../../open-map/threads) threads" | tee -a $out
done

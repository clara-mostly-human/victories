#!/bin/bash
# (slowfrost: on the slow cores: any other job first, then those of file 43 from its end, with 450 s a position and not 70, since a slow core takes 5.75 times as long
# when both work, 6.1 times for long positions: measured Dec 23 in slowtest/)
# (slowly: on the slow cores, but none of the setfr jobs: their 150 s a position go by the clock, and a slow core would run out of them)
# work2.sh fast|slow: as work.sh, but looks into in/ anew after every job, and waits up to 40 minutes for new ones
Q=/Users/me/Projects/victris/scratch/seven/queue; cd $Q; w=$1; idle=0
how="nice -n 19"; [ $w = slow -o $w = slowly -o $w = slowfrost ] && how="taskpolicy -b"
while [ $idle -lt 120 ]; do
  [ -e stop ] || [ -e stop-$w ] && exit
  n=""
  for f in in/*.q; do m=$(basename $f .q); [ -s out/$m.jsonl ] && continue; [ $w = slowly -o $w = slowfrost ] && [[ $m = *setfr* ]] && continue; mkdir claims/$m 2>/dev/null && { n=$m; break; }; done
  unset BUDGET
  [ -z "$n" -a $w = slowfrost ] && for f in $(ls -r in/*setfr9p*.q); do m=$(basename $f .q); [ -s out/$m.jsonl ] && continue; mkdir claims/$m 2>/dev/null && { n=$m; export BUDGET=450; break; }; done
  [ -z "$n" ] && { idle=$((idle+1)); sleep 20; continue; }
  idle=0; t=$(date +%s); $how ./job.sh $n >> work.log 2>&1 && echo "$(date +%T) $w $n $(( $(date +%s) - t )) s" >> done.log || echo "$(date +%T) $n" >> failed
done

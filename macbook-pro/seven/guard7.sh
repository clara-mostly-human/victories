#!/bin/bash
# every 10 s: under 15% free memory, or solvers together above 14 GB, the solving is ended; once a minute a line in guard7.log
cd /Users/me/Projects/victris/scratch/seven; k=0
while true; do
  sleep 10; k=$((k + 1)); t=0
  for p in $(pgrep -x grow3); do v=$(footprint -p $p 2>/dev/null | sed -n 2p | sed 's/.*Footprint: //' | awk '{v=$1; if ($2=="GB") v*=1024; if ($2=="KB") v/=1024; printf "%d", v}'); t=$((t + ${v:-0})); done
  free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}')
  if [ "${free:-100}" -lt 15 ] || [ $t -gt 14336 ]; then echo "$(date '+%F %T') GUARD: free $free%, solvers $t MB: ended" >> guard7.log; ./pause.sh >> guard7.log; fi
  [ $((k % 6)) -eq 0 ] && echo "$(date '+%F %T') free $free%, $(pgrep -x grow3 | wc -l | tr -d ' ') solvers with $t MB, $(ls kit/kit8/out/*.jsonl 2>/dev/null | wc -l | tr -d ' ') jobs done (187 of the first list, 109 of the second)" >> guard7.log
done

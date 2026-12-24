#!/bin/bash
# beside the match: every 10 s the free memory. Under 14%: the paused self-play is ended (its running games are lost, its files stay).
# Under 8%: the match program is ended (match.sh starts it again on 2 threads fewer, and it goes on where it was).
# On battery under 50%: the match is ended for good. A line a minute in guard.log.
S=/Users/me/Projects/victris/scratch; cd $S/match; k=0
while true; do
  sleep 10; k=$((k + 1))
  free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}')
  charge=$(pmset -g batt | grep -o '[0-9]*%' | tr -d %); power=$(pmset -g batt | head -1 | grep -o "'.*'")
  if [ "$free" -lt 14 ]; then p=$(pgrep -x batchplay | head -1); if [ -n "$p" ]; then echo "$(date +%T) LOW MEMORY ($free%): paused self-play ended" >> guard.log; kill "$p"; kill -CONT "$p"; fi; fi
  if [ "$free" -lt 8 ]; then echo "$(date +%T) LOW MEMORY ($free%): match ended, again on fewer threads" >> guard.log; pkill -x 'matchgpu|matchnew'; sleep 20; fi
  if [[ "$power" == *Battery* ]] && [ "$charge" -lt 50 ]; then echo "$(date +%T) ON BATTERY: match ended" >> guard.log; touch stop; pkill -x 'matchgpu|matchnew'; fi
  if [ $((k % 6)) -eq 0 ]; then
    m=$(pgrep -x 'matchgpu|matchnew' | head -1); f=; if [ -n "$m" ]; then f=$(footprint -p $m 2>/dev/null | sed -n 2p | sed 's/.*Footprint: //' | cut -d'(' -f1); fi
    echo "$(date +%T) free $free%, match $f, load $(sysctl -n vm.loadavg | cut -d' ' -f2), games $(wc -l *.jsonl | tr -s " \n" " ")" >> guard.log
  fi
done

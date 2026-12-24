#!/bin/zsh
# Once a minute: memory, swap writes, power. If the Mac starts to swap in earnest (over 1 GB written in a minute) or
# falls under 12% free, the self-play is told to stop: it gives way before the solver does. On battery and under 50% charge both are told to.
cd /Users/me/Projects/victris/scratch
was=$(vm_stat | awk '/Swapouts/ {gsub(/\./,"",$2); print $2}')
while :; do
  sleep 60
  now=$(vm_stat | awk '/Swapouts/ {gsub(/\./,"",$2); print $2}')
  mb=$(( (now - was) * 16 / 1024 )); was=$now
  free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}')
  charge=$(pmset -g batt | grep -o '[0-9]*%' | tr -d %)
  power=$(pmset -g batt | head -1 | grep -o "'.*'")
  lines=$(cat open-map/runs/costly-arena5-*.jsonl | wc -l | tr -d ' ')
  echo "$(date '+%F %T') free ${free}% swapped ${mb} MB, $power ${charge}%, positions $lines, load $(sysctl -n vm.loadavg | cut -d' ' -f2), $(tail -1 selfplay/run/lessons.log 2>/dev/null)" >> watch.log
  if [ $mb -gt 1000 ] || [ $free -lt 12 ]; then echo "$(date '+%F %T') LOW MEMORY: self-play told to stop" >> watch.log; touch selfplay/run/lessons/stop; fi
  if [[ "$power" == *Battery* ]] && [ $charge -lt 50 ]; then echo "$(date '+%F %T') ON BATTERY: both told to stop" >> watch.log; touch selfplay/run/lessons/stop open-map/stop; fi
done

#!/bin/bash
# Every 10 seconds the self-play's memory: above 14 GB it is told to stop, and ended if it is still there 20 s later.
# Solvers and self-play together above 25 GB: the fill's run is ended (fill5.sh sends its lines again on a thread fewer).
# Once a minute, a line: memory, swap writes, power. If the Mac starts to swap in earnest (over 1 GB written in a minute) or
# falls under 12% free, the self-play is told to stop: it gives way before the solver does; under 8% the solver is ended too.
# On battery and under 50% charge both are told to stop.
cd /Users/me/Projects/victris/scratch || exit 1
OUT=selfplay/run5/columns-21-cover
mem() { # megabytes of all programs named $1 together, 0 when none is running
  t=0
  for p in $(pgrep -x "$1"); do
    v=$(footprint -p "$p" 2>/dev/null | sed -n 2p | sed 's/.*Footprint: //' | awk '{v=$1; if ($2=="GB") v*=1024; if ($2=="KB") v/=1024; printf "%d\n", v}')
    t=$((t + ${v:-0}))
  done
  echo $t
}
swaps() { vm_stat | awk '/Swapouts/ {gsub(/\./,"",$2); print $2}'; }
was=$(swaps); k=0; top=0
while true; do
  sleep 10; k=$((k + 1))
  m=$(mem batchplay); m=${m:-0}
  if [ "$m" -gt "$top" ]; then top=$m; fi
  if [ "$m" -gt 14336 ]; then
    echo "$(date '+%F %T') GUARD: self-play at $m MB, told to stop" >> watch.log
    touch "$OUT/stop"; sleep 20
    if pgrep -x batchplay > /dev/null; then
      pkill -CONT -x batchplay; pkill -x batchplay
      echo "$(date '+%F %T') GUARD: self-play ended" >> watch.log
    fi
  fi
  g=$(mem grow3); g=${g:-0}
  if [ $((m + g)) -gt 25600 ]; then
    q=$(pgrep -f 'target-df8e/release/grow3 --list' | tail -1)
    echo "$(date '+%F %T') GUARD: solvers $g MB and self-play $m MB, the fill's run is ended" >> watch.log
    if [ -n "$q" ]; then kill "$q"; fi
    sleep 10
  fi
  if [ $((k % 6)) -ne 0 ]; then continue; fi
  now=$(swaps); mb=$(( (now - was) * 16 / 1024 )); was=$now
  free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}')
  charge=$(pmset -g batt | grep -o '[0-9]*%' | tr -d %)
  power=$(pmset -g batt | head -1 | grep -o "'.*'")
  lines=$(tail -1 open-map/ties.state 2>/dev/null | cut -c12-60)
  echo "$(date '+%F %T') free ${free}% swapped ${mb} MB, $power ${charge}%, self-play $m MB (most $top), solvers $(mem grow3) MB, positions $lines, load $(sysctl -n vm.loadavg | cut -d' ' -f2), $(tail -1 $OUT.log 2>/dev/null)" >> watch.log
  top=0
  if [ "$mb" -gt 1000 ] || [ "$free" -lt 12 ]; then echo "$(date '+%F %T') LOW MEMORY: self-play told to stop" >> watch.log; touch "$OUT/stop"; fi
  if [ "$free" -lt 8 ]; then echo "$(date '+%F %T') LOW MEMORY: solver ended" >> watch.log; touch open-map/stop; pkill -x grow3; fi
  if [[ "$power" == *Battery* ]] && [ "$charge" -lt 50 ]; then echo "$(date '+%F %T') ON BATTERY: both told to stop" >> watch.log; touch "$OUT/stop" open-map/stop; fi
done

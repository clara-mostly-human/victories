#!/bin/bash
# (FIRST=1: from that start on)
# match.sh OUT MS A B PAIRS MAPS...: PAIRS starts on every map, one start of each map after another, each start twice with the seats
# swapped; goes on where OUT stops. A file `hold` here: it waits before the next start. `stop`: it ends.
cd /Users/me/Projects/victris/scratch/play; o=$1 ms=$2 a=$3 b=$4 n=$5; shift 5; P=${PLAY:-./play-1}
f=${FIRST:-0}; for k in $(seq $f $((f + n - 1))); do for m in "$@"; do
  [ "$(grep -c "^$m GAME $((2 * k)) \|^$m GAME $((2 * k + 1)) " $o 2>/dev/null)" -ge 2 ] && continue
  while [ -e hold ] && [ ! -e stop ]; do sleep 2; done; [ -e stop ] && exit 0
  free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}'); [ "$free" -lt 20 ] && { echo "$free% free memory: ended" >> $o.log; exit 1; }
  r=$($P $m ../live/nets/$m.json 1 $k $ms $a $b 2>> $o.log | tee -a $o.all | grep '^GAME') && [ "$(echo "$r" | wc -l)" -eq 2 ] && echo "$r" | sed "s/^/$m /" >> $o || echo "$m $k broke" >> $o.log
done; done

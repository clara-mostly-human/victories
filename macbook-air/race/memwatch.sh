#!/bin/zsh
# memwatch.sh PATTERN: ends the programs that match when the Mac runs short: under 12% free, or swap over 1 GB while under 40% is free,
# twice in 4 s (never the listener brain_server.py, whose command line names the brain too); one line every 30 s. (Swap alone is no sign: what a big program pushed out stays there long after it has ended.)
n=0; i=0
while true; do
  s=$(sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'); f=$(memory_pressure -Q | tail -1 | grep -o '[0-9]*')
  r=$(ps axo rss,command | grep -E "$1" | grep -v "grep\|memwatch" | awk '{s+=$1} END {printf "%.2f", s/1e6}')
  if [ $f -lt 12 ] || [ $s -gt 1000 -a $f -lt 40 ]; then n=$((n+1)); else n=0; fi
  [ $((i%15)) = 0 -o $n -gt 0 ] && echo "$(date +%T) $f% free, swap $s MB, $r GB held"
  if [ $n -ge 2 ]; then echo "SHORT: ending $1"; ps axo pid,command | grep -E "$1" | grep -v "grep\|memwatch\|brain_server" | awk '{print $1}' | xargs kill; n=0; fi
  i=$((i+1)); sleep 2
done

#!/bin/zsh
# queue5.sh: plays every match listed in out/queue5.txt (A B OUT LINES PAIRS FIRST MAP), one after another; lines can be added while it runs
cd /Users/me/Projects/victris/accel
k=1
while true; do
  while pgrep -f "bin/match12 match" > /dev/null; do sleep 2; done
  L=$(sed -n "${k}p" out/queue5.txt); if [ -z "$L" ]; then [ -e out/queue5.stop ] && exit; sleep 3; continue; fi
  k=$((k+1)); set -- ${=L}
  LIVE=$([ "$7" = arena-21 ] && echo 0 || echo 1) FIRST=${6:-0} AT_ONCE=64 nice -n 5 bin/match12 match ${7:-columns-21} $1 $2 ${5:-250} 4 ${4:-400} >> $3 2>&1
done

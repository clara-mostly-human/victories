#!/bin/bash
# extra.sh: two more workers while nobody is at the Mac (keyboard and mouse still for 10 minutes); at the first touch they finish their job and stop
cd /Users/me/Projects/victris/scratch/seven/queue
still() { ioreg -c IOHIDSystem -d 4 | awk '/"HIDIdleTime"/ {printf "%d", $NF / 1e9; exit}'; }
while [ ! -e stop ] && [ ! -e stop-extras ]; do
  s=$(still); on=$(pgrep -f 'queue/work2.sh extra' | wc -l)
  if [ "$s" -ge 600 ] && [ $on = 0 ]; then mv stop-extra old-stop-extra 2>/dev/null; echo "$(date +%T) two extra workers on" >> extra.log
    for i in 1 2; do nohup /Users/me/Projects/victris/scratch/seven/queue/work2.sh extra > /dev/null 2>&1 & done
  elif [ "$s" -lt 60 ] && [ $on != 0 ] && [ ! -e stop-extra ]; then touch stop-extra; echo "$(date +%T) somebody is there: extra workers stop after their job" >> extra.log; fi
  sleep 15
done

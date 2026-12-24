#!/bin/sh
# gate5.sh (coordinator, 17:41Z): when n5 is made (d5/ appears as gen 6 starts), pause arena-sm's loop,
# let vksm.sh score sm5 v live first; under 45%: stop arena-sm for good (no v-sniper score) and give its
# threads to arena-dm2 (5 -> 10); 45% or more: let the v-sniper score run and resume the loop.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-asm; D=$S/arena-sm
LP=$(pgrep -f "scratch-asm/fogloop.sh")
until [ -s $D/d5/arena-21.json ]; do sleep 20; done
kids() { ps -axo pid,ppid | awk -v p=$LP '$2==p {print $1}'; }
kill -STOP $LP $(kids); echo "$(date -u +%H:%M:%SZ) n5 made; loop paused for the v live score" >> $S/start.log
until grep -q "arena-sm5-vlive" $S/pushc.log 2>/dev/null; do sleep 20; done
pct=$(grep "^n5 v live" $D/vk.txt | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$")
echo "$(date -u +%H:%M:%SZ) sm5 v live $pct%" >> $S/start.log
if [ $(echo "$pct < 45" | bc) -eq 1 ]; then
  VK=$(pgrep -f "scratch-asm/vksm.sh"); kill $VK $(pgrep -f "scratch/pusheach.sh $S") $(pgrep -f "scratch/finishrun.sh $S")
  sleep 1; pkill -f "scratch-asm/arena-sm/vs5/"; for p in $(ps -axo pid,command | grep "scratch-asm/bin/arena" | grep "vs5" | awk '{print $1}'); do kill $p; done
  K=$(kids); kill $LP; kill $K 2>/dev/null; kill -CONT $K $LP 2>/dev/null
  echo 10 > $V/scratch-adm2/threads
  echo "$(date -u +%H:%M:%SZ) under 45%: arena-sm stopped for good (no v-sniper score); arena-dm2 threads 5 -> 10" >> $S/start.log
else
  kill -CONT $(kids) $LP
  echo "$(date -u +%H:%M:%SZ) 45% or more: v-sniper score runs, loop resumed" >> $S/start.log
fi

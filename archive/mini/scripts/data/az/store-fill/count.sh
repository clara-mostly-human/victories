#!/bin/sh
# Runs the position count map by map (depth 3, then depth 2); kills a run past 1.5 GB.
R=/Volumes/Projects/victris; cd $R; D=data/az/store-fill; BIN=data/az/scratch-exact/grow3-bin/grow3-ae3ae37f7
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
for d in 3 2; do for m in arena columns pillars; do
  echo "$(date -u +%H:%M:%SZ) start $m d$d" >> $D/count.log
  taskpolicy -b nice -n 15 $BIN --count-prints $d --list $D/count-$m.txt --threads 2 --maxdist 6 > $D/count-$m-d$d.jsonl 2> $D/count-$m-d$d.err &
  P=$!; echo $P > $D/count.pid
  while kill -0 $P 2>/dev/null; do sleep 10; if [ $(memmb $P) -gt 1536 ]; then kill $P; echo "$(date -u +%H:%M:%SZ) KILLED $m d$d: memory" >> $D/count.log; exit 1; fi; done
  echo "$(date -u +%H:%M:%SZ) end $m d$d" >> $D/count.log
done; done

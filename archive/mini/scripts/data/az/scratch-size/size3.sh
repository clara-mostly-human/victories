#!/bin/sh
# size3.sh (coordinator 23:16Z): takes over from size2.sh while w128@60 runs (arena 96669). After it:
# post-process and push w128@60; resume arena-um and arena-x; step 3 (w128 and c64 at 3,200 lines, ARENA_CLOCK 20,
# both at once, 2 threads each); stop um and x again; c64 v live at 60 ms exactly as w128@60 (2 threads, same
# niceness); resume um and x; then gate 8 set 900000 unless w128@60 < 52%.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-size; TPL=$V/scratch-adm2/tpl.json; A=$V/scratch-fm/bin/arena
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $S/size.log; }
books() { NAME=$1; NET=$2; ITERS=$3; MS=$4; X=$S/$NAME; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$NET\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $ITERS|; s|\"tree_ms\": [0-9]*|\"tree_ms\": $MS|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $ITERS|; s|\"tree_ms\": [0-9]*|\"tree_ms\": $MS|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json; }
post() { NAME=$1; X=$S/$NAME
  ls $X/replays/*.jsonl > $X/list.txt; python3 $S/margin.py $X/list.txt > $X/margin.txt; python3 $V/scratch-ax/chunks.py $X/replays 900000 > $X/chunks.txt
  log "$NAME done: $(sed -n 1p $X/eval.txt) | $(cat $X/margin.txt) | $(sed -n 2p $X/eval.txt)"
  Q=$W/$P/size-$NAME; mkdir -p $Q; for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/margin.txt $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/size-$NAME && git commit -q -m "size test $NAME v live, arena-21, seeds 900000, drawn openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): size-$NAME" >> $S/pushc.log ); }
runset() { NAME=$1; CLOCK=$5; T=$6; books $1 $2 $3 $4; X=$S/$NAME; log "$NAME started"
  env ARENA_MAPS=arena-21 $CLOCK ARENA_REPLAYS=$X/replays $A --pairs 100 --seed 900000 --threads $T --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  post $NAME; }
stopruns() { : > $S/stopped.txt; for r in scratch-aum scratch-ax; do LP=$(pgrep -f "$r/fogloop.sh"); [ -z "$LP" ] && continue; kill -STOP $LP; sleep 6
    K=$(ps -axo pid,ppid | awk -v p=$LP '$2==p {print $1}' | tr '\n' ' '); kill -STOP $K; echo "$LP $K" >> $S/stopped.txt
    echo "$(date -u +%H:%M:%SZ) paused by SIGSTOP for a timed size set: loop $LP children $K" >> $V/$r/start.log; done; log "um and x stopped: $(tr '\n' ' ' < $S/stopped.txt)"; }
startruns() { for p in $(cat $S/stopped.txt); do kill -CONT $p; done; for r in scratch-aum scratch-ax; do echo "$(date -u +%H:%M:%SZ) resumed" >> $V/$r/start.log; done; log "um and x resumed"; }
echo "32977 82724" > $S/stopped.txt; echo "2331 59215" >> $S/stopped.txt
while kill -0 96669 2>/dev/null; do sleep 20; done
post w128-60ms
startruns
runset w128-3200 w128 3200 9000 "ARENA_CLOCK=20" 2 & sleep 30; runset c64-3200 c64 3200 9000 "ARENA_CLOCK=20" 2; wait
stopruns
runset c64-60ms c64 195000 60 "" 2
startruns
pct=$(sed -n 1p $S/w128-60ms/eval.txt | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$")
if [ $(echo "$pct < 52" | bc) -eq 1 ]; then log "w128@60 $pct% < 52%: gate 8 not started"; exit 0; fi
log "w128@60 $pct%: gate 8 set 900000 started (2 threads, nice +15 as gates 6/7, arena-um and arena-x beside)"
cd $V/ngate8 && sh gate8-900000.sh 2 > gate8.out 2>&1
log "gate 8 set 900000 done"

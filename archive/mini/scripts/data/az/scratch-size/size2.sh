#!/bin/sh
# size.sh (coordinator 22:17Z, revised 22:22Z: c64@60 and the 200 ms set dropped; after the 60 ms set the 3,200-line sets, then gate 8 set 900000 unless w128@60 < 40%, "Find how to beat songbird" size test). Step 2, timed, 2 threads (2 of the
# 4 performance cores; the two live bots take the other two), arena-um and arena-x SIGSTOPped, after the
# dm2-10 sets: w128 v live at 60 ms, c64 v live at 60 ms, w128 v live at 200 ms (tree_iters 195000, no
# ARENA_CLOCK, drawn openings). Then arena-um and arena-x resumed, and step 3 untimed: w128 and c64 v live
# at 3,200 lines (ARENA_CLOCK 20), both at once. Seeds 900000, 100 pairs each; pushed to scratch-b/size-<name>/.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-size; TPL=$V/scratch-adm2/tpl.json; A=$V/scratch-fm/bin/arena
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
runset() { NAME=$1; NET=$2; ITERS=$3; MS=$4; CLOCK=$5; T=$6; X=$S/$NAME; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$NET\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $ITERS|; s|\"tree_ms\": [0-9]*|\"tree_ms\": $MS|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $ITERS|; s|\"tree_ms\": [0-9]*|\"tree_ms\": $MS|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
  t0=$(date +%s); echo "$(date -u +%H:%M:%SZ) $NAME started" >> $S/size.log
  env ARENA_MAPS=arena-21 $CLOCK ARENA_REPLAYS=$X/replays $A --pairs 100 --seed 900000 --threads $T --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  ls $X/replays/*.jsonl > $X/list.txt; python3 $S/margin.py $X/list.txt > $X/margin.txt; python3 $V/scratch-ax/chunks.py $X/replays 900000 > $X/chunks.txt
  echo "$(date -u +%H:%M:%SZ) $NAME done in $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt) | $(cat $X/margin.txt) | $(sed -n 2p $X/eval.txt)" >> $S/size.log
  Q=$W/$P/size-$NAME; mkdir -p $Q; for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/margin.txt $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/size-$NAME && git commit -q -m "size test $NAME v live, arena-21, seeds 900000, drawn openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): size-$NAME" >> $S/pushc.log ); }
C=$V/scratch-adm2; until grep -q "arena-dm2-10-vlive-nowander" $C/pushc.log 2>/dev/null && grep -q "arena-dm2-10-vlive$" $C/pushc.log; do sleep 20; done
runset w128-60ms w128 195000 60 "" 2
kill -CONT 82724 59215; kill -CONT 32977 2331; echo "$(date -u +%H:%M:%SZ) timed sets done; arena-um and arena-x resumed" >> $S/size.log
for r in scratch-aum scratch-ax; do echo "$(date -u +%H:%M:%SZ) resumed (size test's timed sets done)" >> $V/$r/start.log; done
runset w128-3200 w128 3200 9000 "ARENA_CLOCK=20" 2 & sleep 30; runset c64-3200 c64 3200 9000 "ARENA_CLOCK=20" 2; wait
echo "$(date -u +%H:%M:%SZ) 3,200-line sets done" >> $S/size.log
pct=$(sed -n 1p $S/w128-60ms/eval.txt | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$")
if [ $(echo "$pct < 40" | bc) -eq 1 ]; then echo "$(date -u +%H:%M:%SZ) w128@60 $pct% < 40%: gate 8 not started" >> $S/size.log; exit 0; fi
echo "$(date -u +%H:%M:%SZ) w128@60 $pct%: gate 8 set 900000 started (2 threads, nice 15 as gates 6/7, arena-um and arena-x running beside)" >> $S/size.log
cd $V/ngate8 && sh gate8-900000.sh 2 > gate8.out 2>&1
echo "$(date -u +%H:%M:%SZ) gate 8 set 900000 done" >> $S/size.log

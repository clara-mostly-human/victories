#!/bin/sh
# Gate 9 (coordinator 09:30Z): w128 v the live bot on arena-21 at the live time, both sides on main's live playbook
# (field-marshal/playbooks/flagship.json "default", tree_ms 450, no line cap) plus tree_pv_ponder 42000 for the
# pondering the live bots do between frames (median of 173 live arena-21 matches since r59: 41,667 lines a tick).
# Only A's arena-21 net differs (w128, sha256 72dbd02c4264). The live release's own arena (r59-1562d20).
# No wander keys, as gate 8. Seed 902000, 60 pairs, 2 threads, nice 0. Summary pushed at 30, 60, 90 and 120 games.
V=/Volumes/Projects/victris/data/az; N=$V/ngate9; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b/gate9-450ms
cd $N; log() { echo "$(date -u +%H:%M:%SZ) $*" >> $N/done.txt; }
part() { k=$1; T=$N/part$k; rm -rf $T; mkdir -p $T; n=0
  for f in $(ls -tr replays/*.jsonl); do tail -1 $f | grep -q '"type":"result"' && { cp $f $T/; n=$((n+1)); [ $n -ge $k ] && break; }; done
  ls $T/*.jsonl > $T.list; s="$(sh wld.sh $T) | $(python3 $V/scratch-size/margin.py $T.list) | pads (A / B): $($V/scratch-size/azstyle --list $T.list --who A --map arena-21 2>/dev/null | grep -E '^  (power|health) pads taken  ' | awk '{print $1, $(NF-1), "/", $NF}' | paste -sd';' -)"
  log "at $k games: $s"
  Q=$W/$D; mkdir -p $Q/replays; for f in $T/*.jsonl; do [ -f $Q/replays/$(basename $f).gz ] || gzip -c $f > $Q/replays/$(basename $f).gz; done
  echo "gate 9 (w128 v the live bot, arena-21, 450 ms live playbook), first $k finished games: $s" > $Q/summary-$k.txt; cp gate9.sh a.json b.json $Q/
  ( cd $W && git add $D && git commit -q -m "gate 9 at $k games: $(sh $N/wld.sh $T)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    log "$(git rev-parse --short HEAD): gate9 at $k pushed" ); }
( for k in 30 60 90; do until [ $(for f in replays/*.jsonl; do tail -1 $f 2>/dev/null | grep -q '"type":"result"' && echo; done | wc -l) -ge $k ] || grep -q "set 902000 done" done.txt; do sleep 60; done
    grep -q "set 902000 done" done.txt || part $k; done ) &
log "set 902000 started on 2 threads"; t0=$(date +%s)
env ARENA_MAPS=arena-21 ARENA_REPLAYS=$N/replays ./arena --pairs 60 --seed 902000 --threads 2 --a a.json --b b.json > set902000.txt 2>&1 < /dev/null
log "set 902000 done, $(( $(date +%s) - t0 ))s wall: $(sed -n 1p set902000.txt)"
wait; part 120; cp set902000.txt $W/$D/eval.txt; python3 $V/scratch-ax/chunks.py $N/replays 902000 > chunks.txt; sed 's/ \/\/ 25/ \/\/ 15/; s/25\*k+24/15*k+14/g; s/25\*k/15*k/g' $V/scratch-ax/chunks.py > q15.py; python3 q15.py $N/replays 902000 > quarters.txt; cp chunks.txt quarters.txt $W/$D/
( cd $W && git add $D && git commit -q -m "gate 9 final: $(sed -n 1p $N/set902000.txt | sed 's/ (95%.*//')

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done; log "$(git rev-parse --short HEAD): gate9 final pushed" )
# then the four 60 ms sets (coordinator 09:30Z: after gate 9), without pausing anything (arena-um is stopped)
log "starting the 60 ms sets"; sh $V/scratch-sizecp/timed2.sh > $V/scratch-sizecp/timed2.out 2>&1

#!/bin/sh
# timed.sh (coordinator 09:28Z): equal-time sets after gate 8 set 900000: columns W, columns C, pillars W, pillars C
# v that map's live net, tree_ms 60, tree_iters 195000 cap, no ARENA_CLOCK, drawn openings (wander 1e-06, seeds 1/2),
# seeds 900000, 100 pairs, 2 threads, the live book's switches (shots from cover on columns and pillars).
# arena-um SIGSTOPped while they run (as for the w128@60 set), resumed after.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-sizecp; TPL=$V/scratch-adm2/tpl.json; A=$V/scratch-fm/bin/arena
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b; T=2
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $S/timed.log; }
book() { python3 -c "
import json,sys; d=json.load(open('$TPL')); d.update(tree_pv_dir=sys.argv[1], tree_iters=195000, tree_ms=60, tree_pv_wander_seed=int(sys.argv[2]), tree_pv_corner_shots=True, tree_pv_wall_shots=True, tree_pv_corner_maps=['columns-21','pillars-21']); json.dump(d, open(sys.argv[3],'w'), indent=1)" "$@"; }
LP=$(pgrep -f "scratch-aum/fogloop.sh"); kill -STOP $LP; sleep 6; K=$(ps -axo pid,ppid | awk -v p=$LP '$2==p {print $1}'); for k in $K; do kill -STOP $k; done
echo "$LP $K" > $S/um-pids2.txt; echo "$(date -u +%H:%M:%SZ) paused by SIGSTOP for the columns/pillars 60 ms sets (coordinator 09:28Z): loop $LP children $(echo $K)" >> $V/scratch-aum/start.log; log "arena-um paused: $LP $K"
for job in columns-21:W columns-21:C pillars-21:W pillars-21:C; do m=${job%:*}; k=${job#*:}; X=$S/$m/$k-60ms; mkdir -p $X/replays
  book $S/$m/$k 1 $X/a.json; book $S/$m/live 2 $X/b.json
  t0=$(date +%s); log "$m $k-60ms started"
  env ARENA_MAPS=$m ARENA_REPLAYS=$X/replays $A --pairs 100 --seed 900000 --threads $T --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  ls $X/replays/*.jsonl > $X/list.txt; python3 $V/scratch-size/margin.py $X/list.txt > $X/margin.txt; python3 $V/scratch-ax/chunks.py $X/replays 900000 > $X/chunks.txt
  log "$m $k-60ms done in $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt) | $(cat $X/margin.txt) | $(sed -n 2p $X/eval.txt) | A: $(sed -n 3p $X/eval.txt | grep -o 'power pads.*') | B: $(sed -n 4p $X/eval.txt | grep -o 'power pads.*')"
  Q=$W/$P/size-$m/$k-60ms; mkdir -p $Q/replays; for f in $X/replays/*; do gzip -c $f > $Q/replays/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/margin.txt $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/size-$m/$k-60ms && git commit -q -m "size test on $m: $k v live at 60 ms, seeds 900000, drawn openings ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    log "$(git rev-parse --short HEAD): size-$m/$k-60ms pushed" )
done
for p in $(cat $S/um-pids2.txt); do kill -CONT $p; done; echo "$(date -u +%H:%M:%SZ) resumed (60 ms sets done)" >> $V/scratch-aum/start.log
log "all four 60 ms sets done; arena-um resumed"

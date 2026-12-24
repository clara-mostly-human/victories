#!/bin/sh
V=/Volumes/Projects/victris/data/az; B=$V/scratch-bf; TPL=$V/scratch-adm2/tpl.json; X=$B/arena-h5-vlive-901000; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b; s=901000
mkdir -p $X/replays
sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$V/scratch-ah/arena-h/d5\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$V/scratch-ah/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $V/scratch-fm/bin/arena --pairs 100 --seed $s --threads 3 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
python3 $V/scratch-ax/chunks.py $X/replays $s > $X/chunks.txt
echo "$(date -u +%H:%M:%SZ) arena-h5-vlive-901000: $(sed -n 1p $X/eval.txt)" >> $B/done.txt
Q=$W/$P/arena-h5-vlive-901000; mkdir -p $Q; for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
cd $W && git add $P/arena-h5-vlive-901000 && git commit -q -m "arena-h n5 v live at 3,200 lines, seeds 901000, drawn openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-h5-vlive-901000" >> $B/pushc.log

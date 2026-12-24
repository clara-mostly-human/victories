#!/bin/sh
V=/Volumes/Projects/victris/data/az; Z=$V/scratch-ds2v; X=$Z/vk-900000-nowander; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b; s=900000
env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $V/scratch-fm/bin/arena --pairs 100 --seed $s --threads 3 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
python3 $V/scratch-ax/chunks.py $X/replays $s > $X/chunks.txt
Q=$W/$P/arena-ds2-5-vlive-nowander; mkdir -p $Q
for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
cd $W && git add $P/arena-ds2-5-vlive-nowander && git commit -q -m "cloud ds2-5 v the live book at 3,200 lines on the Mac, seeds 900000, books without wander/roam keys: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-ds2-5-vlive-nowander" >> $Z/pushc.log

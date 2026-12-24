#!/bin/sh
# ds2-5 (cloud arm-2 gen 5, zyoe7q 9001c2ad8, sha256 b3b9407af482552f) v the live book at 3,200 lines, the
# dm2-5 sets' books/binary/env, seeds 900000 and 901000 at once on 3 threads each; push per set.
V=/Volumes/Projects/victris/data/az; Z=$V/scratch-ds2v; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
oneset() { s=$1; sfx=$2; X=$Z/vk-$s
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $V/scratch-fm/bin/arena --pairs 100 --seed $s --threads 3 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  echo "$(date -u +%H:%M:%SZ) seeds $s: $(sed -n 1p $X/eval.txt)" >> $Z/done.txt
  python3 $V/scratch-ax/chunks.py $X/replays $s > $X/chunks.txt
  Q=$W/$P/arena-ds2-5-vlive$sfx; mkdir -p $Q
  for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/arena-ds2-5-vlive$sfx && git commit -q -m "cloud ds2-5 v the live book at 3,200 lines on the Mac, seeds $s: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-ds2-5-vlive$sfx" >> $Z/pushc.log ); }
oneset 900000 "" & sleep 45; oneset 901000 -901000; wait
echo "$(date -u +%H:%M:%SZ) both sets pushed" >> $Z/done.txt

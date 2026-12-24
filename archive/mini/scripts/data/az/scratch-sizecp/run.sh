#!/bin/sh
# run.sh (coordinator 04:12Z): network-size test on columns-21 then pillars-21, on arena-um's 3 threads.
# Per map: W0 = live widened to 128x64 (widen.py, 94b88f3bc), checked v live at 32 lines (100 pairs); C and W
# trained on the same ~4M-position self-play pool (the map's Dec 5 loop, azgen at 800 lines, every 8th file
# g5..g269) with the same flags, known 0 as the live nets were trained (loop.sh passes no --known);
# then C and W v live at 32 lines (500 pairs) and 200 lines (250 pairs), seed 992000, drawn openings;
# step 5 (3,200 lines, 100 pairs, seeds 900000) only if W beats C by 5+ points at both sizes.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-sizecp; TPL=$V/scratch-adm2/tpl.json; B=$V/scratch-fm/bin
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b; T=3
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $S/run.log; }
pct() { sed -n 1p $1 | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$"; }
vs() { m=$1; net=$2; lines=$3; pairs=$4; seed=$5; out=$6
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$m/$net\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $lines|" $TPL > $S/$m/$out.a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$m/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $lines|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $S/$m/$out.b.json
  env ARENA_MAPS=$m ARENA_CLOCK=20 nice -n 15 $B/arena --pairs $pairs --seed $seed --threads $T --a $S/$m/$out.a.json --b $S/$m/$out.b.json > $S/$m/$out.txt 2>&1 < /dev/null
  log "$m $out: $(sed -n 1p $S/$m/$out.txt)"; }
for m in columns-21 pillars-21; do
  D=$S/$m; mkdir -p $D/C $D/W
  vs $m w0 32 100 991000 w0-32
  for k in C W; do init=$D/live/$m.json; [ $k = W ] && init=$D/w0/$m.json
    log "$m training $k from $(basename $(dirname $init))"
    nice -n 15 $B/aztrain --map $m --init $init --out $D/$k/$m.json --data $(cat $D/data.txt) --epochs 3 --batch 256 --lr 0.001 --eps 0.0001 --holdout 0.02 --threads $T > $D/train-$k.txt 2>&1
    log "$m $k trained: $(head -1 $D/train-$k.txt | cut -c1-140) | $(grep 'held out' $D/train-$k.txt | tail -1 | sed 's/^ *//')"
  done
  for k in C W; do vs $m $k 32 500 992000 $k-32; vs $m $k 200 250 992000 $k-200; done
  d32=$(echo "$(pct $D/W-32.txt) - $(pct $D/C-32.txt)" | bc); d200=$(echo "$(pct $D/W-200.txt) - $(pct $D/C-200.txt)" | bc)
  log "$m W - C: $d32 points at 32 lines, $d200 at 200 lines"
  Q=$W/$P/size-$m; mkdir -p $Q; cp $D/C/$m.json $Q/$m-C.json; cp $D/W/$m.json $Q/$m-W.json; cp $D/train-C.txt $D/train-W.txt $D/data.txt $Q/; for f in w0-32 C-32 C-200 W-32 W-200; do cp $D/$f.txt $Q/$f-summary.txt; done
  ( cd $W && git add $P/size-$m && git commit -q -m "size test on $m: C (live net retrained) and W (live widened to 128x64, retrained) on the same self-play pool, with their low-line scores v live

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    log "$(git rev-parse --short HEAD): size-$m pushed" )
  if [ $(echo "$d32 >= 5 && $d200 >= 5" | bc) -eq 1 ]; then
    for k in W C; do vs $m $k 3200 100 900000 $k-3200; cp $D/$k-3200.txt $Q/$k-3200-summary.txt; done
    ( cd $W && git add $P/size-$m && git commit -q -m "size test on $m: W and C v live at 3,200 lines

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
      log "$(git rev-parse --short HEAD): size-$m 3,200-line scores pushed" )
  else log "$m: step 5 not run (W - C under 5 at one size)"; fi
done
log "both maps done"

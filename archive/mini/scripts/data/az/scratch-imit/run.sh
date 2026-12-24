#!/bin/sh
# run.sh: the one offline imitation test the owner allowed (19 Dec, 04:12Z card "One offline test"). arena-21.
# Two nets, identical flags, both --init the live arena-21 net, --known 0 as the live loop trained:
#   C = self-play pool only: the Dec 5 arena-21 loop (azgen, 800 lines), every 8th file g5..g269 (34 files, ~4M positions)
#   I = the same pool + sb-teach.az four times (songbird's played turn as the move target, real result as value;
#       359 replays, 107,027 positions; azreal --teach)
# Both v live: 32 lines (500 pairs) and 200 lines (250 pairs), seed 992000; 3,200 lines both ways (100 pairs, seeds
# 900000). 2 threads, nice +15, after pillars step 5. The nets stay here (no loop, no live folder, not pushed).
V=/Volumes/Projects/victris/data/az; I=$V/scratch-imit; TPL=$V/scratch-adm2/tpl.json; B=$V/scratch-fm/bin; T=2; m=arena-21
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $I/run.log; }
until grep -q "pillars step 5 done" $V/scratch-sizecp/run.log 2>/dev/null; do sleep 30; done
mkdir -p $I/live $I/C $I/I; cp /Volumes/Projects/victris/field-marshal/models/pv/$m.json $I/live/
: > $I/pool.txt; for g in $(seq 5 8 274); do echo $V/arena-21/g$g.az >> $I/pool.txt; done
for k in C I; do extra=""; [ $k = I ] && extra="$I/sb-teach.az $I/sb-teach.az $I/sb-teach.az $I/sb-teach.az"
  log "training $k"
  nice -n 15 $B/aztrain --map $m --init $I/live/$m.json --out $I/$k/$m.json --data $(cat $I/pool.txt) $extra --epochs 3 --batch 256 --lr 0.001 --eps 0.0001 --holdout 0.02 --threads $T > $I/train-$k.txt 2>&1
  log "$k trained: $(head -1 $I/train-$k.txt | cut -c1-130) | $(grep 'held out' $I/train-$k.txt | tail -1 | sed 's/^ *//')"
done
vs() { k=$1; lines=$2; pairs=$3; seed=$4; out=$5; fixed=$6
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$I/$k\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $lines|" $TPL > $I/$out.a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$I/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": $lines|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $I/$out.b.json
  if [ "$fixed" = 1 ]; then for s in a b; do python3 -c "
import json; d=json.load(open('$I/$out.$s.json')); [d.pop(x,None) for x in ('tree_pv_wander','tree_pv_wander_seed','tree_pv_roam')]; json.dump(d,open('$I/$out.$s.json','w'))"; done; fi
  env ARENA_MAPS=$m ARENA_CLOCK=20 nice -n 15 $B/arena --pairs $pairs --seed $seed --threads $T --a $I/$out.a.json --b $I/$out.b.json > $I/$out.txt 2>&1 < /dev/null
  log "$out: $(sed -n 1p $I/$out.txt) | power pads $(sed -n 3p $I/$out.txt | grep -o 'power pads [0-9.]*' | cut -d' ' -f3) / $(sed -n 4p $I/$out.txt | grep -o 'power pads [0-9.]*' | cut -d' ' -f3)"; }
for k in C I; do vs $k 32 500 992000 $k-32; vs $k 200 250 992000 $k-200; done
for k in C I; do vs $k 3200 100 900000 $k-3200; vs $k 3200 100 900000 $k-3200-fixed 1; done
log "imitation test done"

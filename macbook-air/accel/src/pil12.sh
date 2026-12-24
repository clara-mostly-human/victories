#!/bin/zsh
# pil12.sh: pillars 512x256 for live, from s1/pil-half (pillars-small3-plain): on LIVE=1 lessons together with the older ones, and on the LIVE=1 lessons alone; graded on a whole unseen file
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); L=data/cloud/cover/pillars; mkdir -p data/s4
echo "== lay out $(date +%T)"
CORNER=2 nice -n 5 target/release/netbench spread pillars-21 $P/live1 8 4 $L/g572000.az $L/g572001.az $L/g572002.az $L/g576000.az $L/g576001.az $L/g576002.az $L/g580000.az $L/g580002.az
while pgrep -f "src/(open11|col12).sh" > /dev/null; do sleep 1; done
r() { echo "== s4/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s4/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r pil-mix data/s1/pil-half.json $P/live1,$P/sp5,$P/sp6,$P/sp7 $XP 40000 0.0005
r pil-live data/s1/pil-half.json $P/live1 $XP 40000 0.0005
echo "== grades $(date +%T)"; N=(data/mix-pil/new.json data/s1/pil-half.json data/pair/pil1/live1.json data/s4/pil-mix.json data/s4/pil-live.json)
for g in live1 sp7; do echo "-- $g"; GPU=1 $PY src/ens.py $P/$g/test.bin $N; done
$PY src/score.py data/pair/pil1/unseen $N[2] $N[1] $N[3] $N[4] $N[5] | grep -v "ticks\|before\|earlier"
date +%T

#!/bin/zsh
# col12.sh: columns 512x256 for live, from s1/col-half (columns-small3-plain): on the LIVE=1 lessons alone (teachers new-plain and steps-plain), and together with the older ones; graded on two whole unseen files
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); L=data/cloud/cover/columns; mkdir -p data/s4
echo "== lay out $(date +%T)"
CORNER=2 nice -n 5 target/release/netbench spread columns-21 $C/live1 8 4 $L/g560000.az $L/g560001.az $L/g560002.az $L/g560003.az $L/g564000.az $L/g564001.az $L/g564002.az $L/g568000.az $L/g568002.az $L/air380000.az $L/air380001.az
CORNER=2 nice -n 5 target/release/netbench spread columns-21 $C/live2 8 4 $L/g584000.az $L/g584001.az $L/g588000.az
while pgrep -f src/open11.sh > /dev/null; do sleep 1; done
r() { echo "== s4/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s4/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-mix data/s1/col-half.json $C/live1,$C/live2,$C/sp4,$C/sp5,$C/sp7 $XC 40000 0.0005
echo "gpu-col-mix columns-21 data/s4/col-mix.json data/s1/col-half.json 9000 500 400 400" >> out/m/queue2.txt
r col-live data/s1/col-half.json $C/live1,$C/live2 $XC 40000 0.0005
echo "gpu-col-live columns-21 data/s4/col-live.json data/s1/col-half.json 9000 500 400 400" >> out/m/queue2.txt
echo "== grades $(date +%T)"; CORNER=2 src/laygames.sh columns-21 data/val/live2 $L/g568001.az $L/g588001.az
N=(kit/nets-13/columns-steps-plain.json data/s1/col-half.json data/pair/col1/live1.json data/s4/col-mix.json data/s4/col-live.json)
for g in live1 live2 sp6; do echo "-- $g"; GPU=1 $PY src/ens.py $C/$g/test.bin $N; done
$PY src/score.py data/val/live2 $N[2] $N[1] $N[3] $N[4] $N[5] | grep -v "ticks\|before\|earlier"
date +%T

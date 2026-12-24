#!/bin/zsh
# open11.sh: open map 512x256 from lessons with the led shots (LEAD=1, 152 to 154 million): on those alone from arena-steps-plain, and together with the older lessons from s1/open-half; graded on a whole unseen file
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); O=data/fix-open XO=data/exact/lay-a1 L=data/cloud/lead/arena; mkdir -p data/s3
echo "== lay out $(date +%T)"; nice -n 5 target/release/netbench spread arena-21 $O/lead1 8 4 $L/g608000.az $L/g608001.az $L/g612000.az $L/g612001.az $L/g616000.az $L/g616001.az
r() { echo "== s3/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s3/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r open-lead data/next-open/plain.json $O/lead1 $XO 40000 0.0005
echo "gpu-open-lead arena-21 data/s3/open-lead.json data/next-open/plain.json 8000 500 400 400" >> out/m/queue2.txt
r open-mix data/s1/open-half.json $O/lead1,$O/sp5,$O/sp6 $XO 40000 0.0005
echo "gpu-open-mix arena-21 data/s3/open-mix.json data/next-open/plain.json 8000 500 400 400" >> out/m/queue2.txt
echo "== grades $(date +%T)"; src/laygames.sh arena-21 data/val/lead $L/g612002.az
for g in lead1 sp5 sp6; do echo "-- $g"; GPU=1 $PY src/ens.py $O/$g/test.bin data/next-open/plain.json data/s1/open-half.json data/s3/open-lead.json data/s3/open-mix.json; done
$PY src/score.py data/val/lead data/next-open/plain.json data/s1/open-half.json data/s3/open-lead.json data/s3/open-mix.json | grep -v "ticks\|before\|earlier"
date +%T

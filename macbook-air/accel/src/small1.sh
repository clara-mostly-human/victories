#!/bin/zsh
# small1.sh: 512x256 for live: r6/col-a taught on with all 3.05 million corrected columns positions: with the lessons alone (control), and with half or all of the target from the wide r8/col-long
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/s1; D=$C/sp4,$C/sp5,$C/sp6,$C/sp7,$C/st1
r() { echo "== s1/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s1/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
FROM=data/r8/col-long.json KD=0.5 r col-half data/r6/col-a.json $D $XC 40000 0.0005
FROM=data/r8/col-long.json KD=1 r col-all data/r6/col-a.json $D $XC 40000 0.0005
r col-none data/r6/col-a.json $D $XC 40000 0.0005
for g in $C/sp4/test.bin,$C/sp5/test.bin $C/sp6/test.bin,$C/sp7/test.bin $C/st1/test.bin; do GPU=1 $PY src/ens.py $g kit/nets-13/columns-steps-plain.json data/mix-col/new.json data/r6/col-a.json data/s1/col-none.json data/s1/col-half.json data/s1/col-all.json data/r8/col-long.json; done
date +%T

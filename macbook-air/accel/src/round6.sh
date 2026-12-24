#!/bin/zsh
# round6.sh: columns with the seven new files (1,228,901 corrected positions in all), from the best grades so far; graded on both sets of held-out games
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r6
r() { echo "== r6/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r6/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
g() { echo "$(GPU=1 $PY src/ens.py $1 ${@:2})"; }
if [ "$1" = col ]; then
r col-a data/mix-col/new-slow-40k.json $C/sp4,$C/sp5 $XC 30000 0.0005
r col-b data/mix-col/new.json $C/sp4,$C/sp5 $XC 40000 0.001
g $C/sp4/test.bin,$C/sp5/test.bin data/size/long-1e3.json data/mix-col/new.json data/mix-col/new-slow-40k.json data/merge/c5.json data/r6/col-a.json data/r6/col-b.json
g $C/sp5/test.bin data/mix-col/new.json data/r6/col-a.json data/r6/col-b.json
fi
date +%T

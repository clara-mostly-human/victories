#!/bin/zsh
# blindtry.sh MAP DIR TESTDIR CLOUDNET "BATCHES RATE [ENV=..]"...: trains from blank with each setting and grades all on games none of them saw
cd /Users/me/Projects/victris/accel; m=$1 d=$2 t=$3 c=$4; shift 4; source <(sed -n '/^cd /p;/^export/p' src/next2.sh); q=()
for s in $@; do w=(${=s}); o=data/blind/try/$m-${s// /_}.json; mkdir -p data/blind/try; env ${w[3,-1]} src/slot.sh $((w[1] / 1000 + 4)) nice -n 3 $PY src/mlx_tune2.py new:$m:512x256 $o $d data/exact/none 0 $w[1] $w[2] 1 > data/blind/try/log.txt 2>&1 || tail -3 data/blind/try/log.txt; q+=$o; done
nice -n 5 $PY src/ens.py $t/test.bin $c $q; date +%T

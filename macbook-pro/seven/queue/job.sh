#!/bin/bash
# (sit9: grow3 itself, with the arguments of the first line; BUDGET in the environment: so many s a position instead, for the slow cores)
# job.sh NAME: one job of the cloud's queue (its first line says which kind) as bin-express-setup4 and -setup5 do it, with this Mac's own builds
Q=/Users/me/Projects/victris/scratch/seven/queue; n=$1; set -- $(head -1 $Q/in/$n.q); kind=$1; shift; k=1.5
while [ $# -gt 1 ]; do case $1 in --max) t=$2 ;; --map) export MAP=$2 ;; --least) hp=$2 ;; --slack) k=$2 ;; esac; shift 2; done
r=$Q/tmp/$n; mkdir -p $r; sed 1d $Q/in/$n.q > $r/in; export RUST_MIN_STACK=268435456
case $kind in
  setup5) python3 -I $Q/spreadq2.py $t $r/in $r/out $Q/hitread $Q/grow3 $r $hp ;;
  setup4) python3 -I $Q/reduceq3.py $t $r/in $r/out $Q/hitread $Q/grow3 $r $hp 1 $k ;;
  sit9) k=$Q/part/$n; [ -s $k ] && python3 -I $Q/left.py $r/in $k   # (answers of this job from before it was interrupted: only the others are asked)
        c=$(head -1 $Q/in/$n.q | sed "s#^sit9 ##; s# IN # $r/in #; s# OUT\$# $r/out#; s#--budget [0-9]*#--budget ${BUDGET:-&}#; s#--budget --budget#--budget#"); $Q/grow3 $c && if [ -s $k ]; then cat $k $r/out > $r/both && mv $r/both $r/out && rm $k; fi ;;
  *) echo "$n: $kind is not known here"; false ;;
esac && mv $r/out $Q/out/$n.jsonl; e=$?; rm -rf $r; exit $e

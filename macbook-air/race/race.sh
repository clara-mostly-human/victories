#!/bin/zsh
# race.sh NAME BIN THREADS [extra args...]  -> runs/NAME.{jsonl,log,time}
cd /Users/me/Projects/victris/race
name=$1; bin=$2; th=$3; shift 3
rm -f runs/$name.store*
start=$(python3 -c 'import time;print(time.time())')
/usr/bin/time -l ${=PRE} $bin --list g24.orig.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com \
  --store runs/$name.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --threads $th \
  --out runs/$name.jsonl "$@" > runs/$name.log 2> runs/$name.err
echo "exit $?" >> runs/$name.err
end=$(python3 -c 'import time;print(time.time())')
n=$(wc -l < runs/$name.jsonl)
python3 -c "s=$start;e=$end;n=$n;print(f'$name: {n} lines in {e-s:.1f}s = {n/(e-s)*60:.0f}/min')" | tee runs/$name.time

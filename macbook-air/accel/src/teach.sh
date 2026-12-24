#!/bin/zsh
# teach.sh PRICED.jsonl TAG [SHARE BATCHES RATE]: lessons from the priced answers, then the taught network and its control
# (same start, batches and rate, no answers), then both priced on every position of the games held out
cd /Users/me/Projects/victris/accel; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
D=data/exact/$2; mkdir -p $D; S=data/columns.w512x256.s1.json; N=big; SH=${3:-0.03}; K=${4:-4000}; R=${5:-0.0002}
target/release/netbench exact columns-21 $1 ../fill/columns/games $D/lay $N 20000 0.5 0.25 || exit 1
python3 -I src/heldlist.py $1 $D/held.txt
NOFROST=2 target/release/netbench exact columns-21 $1 ../fill/columns/games $D/lay-dry $N 20000 0.5 0.25 | sed -n '1,3p'
# control: no answers; taught: all of them; dry: only those where neither side can throw a frost burst now
for n in control taught dry; do s=$SH; L=lay; [ $n = control ] && s=0; [ $n = dry ] && L=lay-dry
  echo "== $n"; nice -n 5 $PY src/mlx_tune.py $S $D/$n.json data/sp-columns-more $D/$L $s $K $R 1 || exit 1; done
[ "$GRADE" = 0 ] && exit
# the start network's own prices are in PRICED already
A=$PWD; (cd ../fill/columns; nice -n 10 $A/bin/exact3 --list columns.txt --ticks $A/$D/held.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 3000000 --threads ${THREADS:-3} --limit ${GRADE:-120} --budget 60 --one-bits 22 --near-bits 22 \
  --price-top 1 --corner 2 --lead 256 --out $A/$D/graded.jsonl --nets control=$A/$D/control.json:20000,taught=$A/$D/taught.json:20000,dry=$A/$D/dry.json:20000 > $A/$D/grade.txt 2>&1)
for n in taught dry; do python3 -I src/gradediff.py $D/graded.jsonl $1 $n; done

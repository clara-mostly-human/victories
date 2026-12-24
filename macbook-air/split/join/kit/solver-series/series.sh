#!/bin/zsh
# series.sh ARENA FIRST LAST NAME:A:B...: seeds FIRST to LAST on all three maps, the series taking turns, so that all have about the
# same number of games at any time. One pair (both seats) at a time, THREADS (1 or 2) games of it at once. Ends when a file `stop` is there.
cd ${0:A:h}
export ARENA_THINK=1 ARENA_CHANGED=1 VICTRIS_STORE_BITS=22
arena=$1; first=$2; last=$3; shift 3
mkdir -p out
for seed in {$first..$last}; do for map in columns-21 pillars-21 arena-21; do for s in $@; do
  [[ -e stop ]] && exit 0
  p=(${(s.:.)s}); o=out/$p[1]-$map-$seed
  [[ -s $o.txt ]] && continue
  mkdir -p rep/$p[1]
  ARENA_REPLAYS=rep/$p[1] ARENA_MAPS=$map $arena --pairs 1 --seed $seed --threads ${THREADS:-2} --a $p[2].json --b $p[3].json > $o.txt 2> $o.err
done; done; done

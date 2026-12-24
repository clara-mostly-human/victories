#!/bin/bash
# run.sh PART PARTS [SECONDS]: this machine's share of the 7-tick answers, costliest positions first, one
# process a core. PART counts from 0. SECONDS: at most so long a position (150).
# Every few positions are a file of their own in OUT, copied there when finished: start it again with the
# same numbers and it goes on where it was.
set -u; cd "$(dirname "$0")"; P=$1; N=$2; B=${3:-150}
OUT=${OUT:-/mnt/project-files/solver-race/costly/seven/cloud}; mkdir -p "$OUT" work
export MALLOC_CONF=thp:always,metadata_thp:always; J=$(nproc)
share() { # one core's share: every (N x cores)-th line of each map, eight at a time
  local k=$((P * J + $1)) of=$((N * J)) c m t o
  for c in $(seq 0 999); do
    local any=0
    for m in columns pillars arena; do
      t=work/$m.$k-$of.$c.t; o=$m.$k-$of.$c.jsonl
      awk -v k=$k -v of=$of -v c=$c '(NR - 1) % of == k && int(int((NR - 1) / of) / 8) == c' $m.ticks > $t
      [ -s $t ] || continue
      any=1; [ -s "$OUT/$o" ] && continue
      LD_PRELOAD=$PWD/libjemalloc.so.2 nice -n 5 ./grow3 --list $m.txt --ticks $t --ticks-order 1 --maxdist 99 --max 7 --bound 1 \
        --vs songbirdx_com --entries 4000000 --threads 1 --budget $B --growth 4 --one-bits 22 --near-bits 22 --pairs 0 \
        --out work/$o 2> work/$o.err && cp work/$o "$OUT/$o.part" && mv "$OUT/$o.part" "$OUT/$o"
    done
    [ $any = 1 ] || break
  done
}
for j in $(seq 0 $((J - 1))); do share $j & done; wait; echo "part $P of $N finished"

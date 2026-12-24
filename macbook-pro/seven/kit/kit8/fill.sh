#!/bin/bash
# fill.sh MACHINE MACHINES: this machine's share of the solver's jobs, one process a core (4). MACHINE counts from 0.
# The jobs are lists in the shared folder (round1.list, round2.list ...), one job a line: result file, map, seconds a
# position, then game,tick of each position. First this machine's own lines, then those of others that nobody has
# begun, then the next list as soon as it is there. A newer solver in the shared folder is taken over between two jobs.
# Stopped or restarted: the same command goes on where it was. A file named "stop" beside the lists ends it.
set -u; cd "$(dirname "$0")"; M=$1; N=$2; J=${CORES:-4}
S=${JOBS:-/mnt/project-files/solver-race/costly/seven/jobs}; OUT=${OUT:-/mnt/project-files/solver-race/costly/seven/cloud}
mkdir -p "$OUT" "$S/claims" work; export MALLOC_CONF=thp:always,metadata_thp:always
newest() { # the solver of the shared folder, when it is another one
  local v; v=$(cat "$S/solver.version" 2>/dev/null) || return
  [ -n "$v" ] && [ "$v" != "$(cat work/version 2>/dev/null)" ] || return
  cp "$S/grow3-$v" "work/grow3.$1" && chmod +x "work/grow3.$1" && mv "work/grow3.$1" ./grow3 && echo "$v" > work/version
}
job() { # core, file, map, seconds, positions
  local n=$1 o=$2 m=$3 b=$4; shift 4
  [ -s "$OUT/$o" ] && return
  newest "$n"; touch "$S/claims/$o"; printf '%s\n' "$@" | tr , ' ' > "work/$o.t"
  LD_PRELOAD=$PWD/libjemalloc.so.2 nice -n 19 ./grow3 --list $m.txt --ticks "work/$o.t" --ticks-order 1 --maxdist 99 --max 7 --bound 1 \
    --vs songbirdx_com --entries 4000000 --threads 1 --budget $b --growth 4 --one-bits 22 --near-bits 22 --pairs 0 \
    --out "work/$o" 2> "work/$o.err" && cp "work/$o" "$OUT/$o.part" && mv "$OUT/$o.part" "$OUT/$o"
}
core() {
  local me=$((M * J + $1)) of=$((N * J)) r=1 l
  while :; do
    while [ ! -s "$S/round$r.list" ]; do [ -e "$S/stop" ] && return; sleep 20; done
    cp "$S/round$r.list" "work/round$r.$1"
    while read -r -a l; do [ -e "$S/stop" ] && return; job $1 "${l[@]}"; done < <(awk -v k=$me -v of=$of 'NR % of == k' "work/round$r.$1")
    # (the rest in an order of this core's own, so that two seldom take the same)
    while read -r -a l; do
      [ -e "$S/stop" ] && return; [ -s "$S/round$((r + 1)).list" ] && break
      [ -s "$OUT/${l[0]}" ] || [ -n "$(find "$S/claims/${l[0]}" -mmin -25 2>/dev/null)" ] || job $1 "${l[@]}"
    done < <(awk -v s=$me 'BEGIN { srand(s + 1) } { print rand() "\t" $0 }' "work/round$r.$1" | sort -g | cut -f2)
    r=$((r + 1))
  done
}
for j in $(seq 0 $((J - 1))); do core $j & done; wait; echo "machine $M of $N finished"

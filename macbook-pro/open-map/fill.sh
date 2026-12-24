#!/bin/zsh
# Fills the 5-tick answers of the open map's costly positions from the front, CHUNK lines a run, all in one store.
# A run at a time ends by itself, so the store's log is empty between runs and it can be copied or merged there.
#   threads      number of solver threads, read before each run
#   stop         make this file and the fill ends after the run under way
#   last         the last line to do (the cloud machine works from the end), read before each run
#   fill.state   where it is
cd "$(dirname "$0")"
CHUNK=${1:-250}
mkdir -p runs
total=$(wc -l < costly/arena.txt | tr -d ' ')
from=1
[ -f done-to ] && from=$(( $(cat done-to) + 1 ))
while :; do
  last=$total; [ -f last ] && last=$(cat last)
  if [ -f stop ]; then echo "$(date '+%F %T') stopped by the stop file, lines 1 to $((from - 1)) done" >> fill.state; exit 0; fi
  if [ $from -gt $last ]; then echo "$(date '+%F %T') FINISHED: lines 1 to $((from - 1)) done" >> fill.state; exit 0; fi
  to=$(( from + CHUNK - 1 )); [ $to -gt $last ] && to=$last
  n=$(printf %04d $from)
  sed -n "${from},${to}p" costly/arena.txt > runs/ticks-$n.txt
  threads=$(cat threads)
  echo "$(date '+%F %T') lines $from to $to on $threads threads" >> fill.state
  t0=$(date +%s)
  nice -n 19 ../target/release/grow3 --list arena-oldest-first.txt --ticks runs/ticks-$n.txt --ticks-order 1 \
    --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads $threads --budget 60 \
    --one-bits 24 --near-bits 24 --store arena5.store --store-min 4 --store-merge 3000000 --pairs 0 \
    --out runs/costly-arena5-$n.jsonl > runs/log-$n.txt 2>&1
  code=$?
  t1=$(date +%s)
  if [ $code -ne 0 ]; then echo "$(date '+%F %T') FAILED with code $code at lines $from to $to: $(tail -1 runs/log-$n.txt)" >> fill.state; exit 1; fi
  other=$(grep -o 'other worth [0-9]*' runs/log-$n.txt | sort -u | paste -sd, -)
  echo "$(date '+%F %T') done $from to $to in $((t1 - t0)) s, $(wc -l < runs/costly-arena5-$n.jsonl | tr -d ' ') positions out; $other" >> fill.state
  echo $to > done-to
  if [ "$other" != "other worth 0" ]; then echo "$(date '+%F %T') FAULT: $other at lines $from to $to" >> fill.state; exit 2; fi
  from=$(( to + 1 ))
done

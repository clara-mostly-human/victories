#!/bin/zsh
# Fills the 5-tick answers of the open map's costly positions from the front, CHUNK lines a run, all in one store, with solver 73ca0a30f, 10 seconds a position.
# What does not finish in that time goes to slow.txt ("game tick n"), for a later pass.
# A run at a time ends by itself, so the store's log is empty between runs and it can be copied or merged there.
#   threads      number of solver threads, read before each run
#   stop         make this file and the fill ends after the run under way
#   last         the last line to do (the cloud machine works from the end), read before each run
#   again.txt    lines ("game tick n") to send again before the next lines; renamed when its run starts
#   fill.state   where it is
# When the guard (watch4.sh) ends a run for its memory (code 143), the same lines go again on one thread fewer; what was solved is in the store.
cd "$(dirname "$0")"
CHUNK=${1:-250}
mkdir -p runs
total=$(wc -l < costly/arena.txt | tr -d ' ')
solve() { # name, what: runs/ticks-NAME.txt to runs/costly-arena5-NAME.jsonl
  threads=$(cat threads)
  while :; do
    echo "$(date '+%F %T') $2 on $threads threads" >> fill.state
    t0=$(date +%s)
    nice -n 19 ../target-73ca/release/grow3 --list arena-oldest-first.txt --ticks runs/ticks-$1.txt --ticks-order 1 \
      --maxdist 6 --max 5 --bound 1 --vs songbirdx_com --entries 4500000 --threads $threads --budget $(cat budget) \
      --one-bits 24 --near-bits 24 --store arena5.store --store-min 4 --store-merge 3000000 --pairs 0 \
      --out runs/costly-arena5-$1.jsonl > runs/log-$1.txt 2>&1
    code=$?
    t1=$(date +%s)
    if [ $code -eq 143 ] && [ $threads -gt 1 ]; then
      echo "$(date '+%F %T') ended for its memory after $((t1 - t0)) s, $(wc -l < runs/costly-arena5-$1.jsonl | tr -d ' ') positions out; again on one thread fewer" >> fill.state
      mv runs/costly-arena5-$1.jsonl runs/part-$1-$threads.jsonl
      threads=$((threads - 1)); sleep 5; continue
    fi
    break
  done
  if [ $code -ne 0 ]; then echo "$(date '+%F %T') FAILED with code $code at $2: $(tail -1 runs/log-$1.txt)" >> fill.state; exit 1; fi
  python3 -I unsolved.py runs/costly-arena5-$1.jsonl 2>/dev/null >> slow.txt
  other=$(grep -o 'other worth [0-9]*' runs/log-$1.txt | sort -u | paste -sd, -)
  echo "$(date '+%F %T') done $2 in $((t1 - t0)) s, $(wc -l < runs/costly-arena5-$1.jsonl | tr -d ' ') positions out, $(python3 -I unsolved.py runs/costly-arena5-$1.jsonl 2>/dev/null | wc -l | tr -d ' ') hit the limit; $other" >> fill.state
  if [ "$other" != "other worth 0" ]; then echo "$(date '+%F %T') FAULT: $other at $2" >> fill.state; exit 2; fi
}
from=1
[ -f done-to ] && from=$(( $(cat done-to) + 1 ))
while :; do
  last=$total; [ -f last ] && last=$(cat last)
  if [ -f stop ]; then echo "$(date '+%F %T') stopped by the stop file, lines 1 to $((from - 1)) done" >> fill.state; exit 0; fi
  if [ -f again.txt ]; then
    a=again-$(date +%H%M); mv again.txt runs/ticks-$a.txt
    solve $a "$(wc -l < runs/ticks-$a.txt | tr -d ' ') lines sent again"
    continue
  fi
  if [ $from -gt $last ]; then echo "$(date '+%F %T') FINISHED: lines 1 to $((from - 1)) done" >> fill.state; exit 0; fi
  to=$(( from + CHUNK - 1 )); [ $to -gt $last ] && to=$last
  n=$(printf %04d $from)
  sed -n "${from},${to}p" costly/arena.txt > runs/ticks-$n.txt
  solve $n "lines $from to $to"
  echo $to > done-to
  from=$(( to + 1 ))
done

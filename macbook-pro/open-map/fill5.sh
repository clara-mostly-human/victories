#!/bin/zsh
# 5-tick answers with move lists and ties for the open map's costly positions, solver df8eab5c7, 10 seconds a position (and as much
# again for its ties), in a store of its own (ties5.store). CHUNK lines a run: lines 901 to 1499 first, then 1 to 900.
#   threads      number of solver threads, read before each run
#   stop         make this file and the fill ends after the run under way
#   ties.state   where it is
#   ties/costly5-NNNN.jsonl.gz   the finished answers, a file a run
#   slow5.txt    lines that did not finish in their time, for a later pass
# When the guard (watch5.sh) ends a run for its memory (code 143), the lines without an answer go again on one thread fewer.
cd "$(dirname "$0")"
CHUNK=${1:-60}
mkdir -p ties
for from in $(seq 901 $CHUNK 1499) $(seq 1 $CHUNK 900); do
  if [ $from -gt 900 ]; then last=1499; else last=900; fi
  to=$(( from + CHUNK - 1 )); [ $to -gt $last ] && to=$last
  n=$(printf %04d $from); f=ties/costly5-$n
  [ -f $f.jsonl.gz ] && continue
  if [ -f stop ]; then echo "$(date '+%F %T') stopped by the stop file before line $from" >> ties.state; exit 0; fi
  sed -n "${from},${to}p" costly/arena.txt > $f.ticks
  threads=$(cat threads); t0=$(date +%s); rm -f $f.jsonl; part=0
  while :; do
    python3 -I left.py $f.ticks $f.jsonl > $f.todo
    [ -s $f.todo ] || { code=0; break; }
    echo "$(date '+%F %T') lines $from to $to, $(wc -l < $f.todo | tr -d ' ') to do, on $threads threads" >> ties.state
    nice -n 19 ../target-df8e/release/grow3 --list arena-oldest-first.txt --ticks $f.todo --ticks-order 1 --maxdist 6 \
      --max 5 --lists 5 --ties 1 --bound 1 --vs songbirdx_com --entries 4000000 --threads $threads --budget 10 \
      --one-bits 24 --near-bits 24 --store ties5.store --store-min 4 --store-merge 3000000 --pairs 0 \
      --out $f.part.jsonl > $f.log 2>&1
    code=$?
    cat $f.part.jsonl >> $f.jsonl; rm -f $f.part.jsonl
    if [ $code -eq 143 ]; then
      echo "$(date '+%F %T') ended for its memory; again on fewer threads" >> ties.state
      [ $threads -gt 1 ] && threads=$((threads - 1)); sleep 5; continue
    fi
    break
  done
  if [ $code -ne 0 ]; then echo "$(date '+%F %T') FAILED with code $code at lines $from to $to: $(tail -1 $f.log)" >> ties.state; exit 1; fi
  other=$(grep -o 'other worth [0-9]*' $f.log | sort -u | paste -sd, -)
  python3 -I unsolved.py $f.jsonl 2>/dev/null > $f.slow; cat $f.slow >> slow5.txt
  echo "$(date '+%F %T') done lines $from to $to in $(( $(date +%s) - t0 )) s, $(wc -l < $f.jsonl | tr -d ' ') positions out, $(wc -l < $f.slow | tr -d ' ') hit the limit; $other" >> ties.state
  gzip -9 $f.jsonl
  if [ "$other" != "other worth 0" ]; then echo "$(date '+%F %T') FAULT: $other at lines $from to $to" >> ties.state; exit 2; fi
done
echo "$(date '+%F %T') FINISHED: lines 1 to 1499 done" >> ties.state

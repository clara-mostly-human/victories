#!/bin/zsh
# heat.sh N: run the 24-game race N times back to back, CPU only, 10 threads, fresh store each
# time; one line per lap: lap, seconds, rate, thermal state.
cd /Users/me/Projects/victris/race
B=/Users/me/Projects/victris/victories/field-marshal/target/release/grow3
: > runs/heat.laps
for i in $(seq 1 $1); do
  rm -f runs/heat.store* runs/heat.jsonl
  s=$(python3 -c 'import time;print(time.time())')
  $B --list g24.orig.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --store runs/heat.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --threads 10 --out runs/heat.jsonl > /dev/null 2> runs/heat.err
  e=$(python3 -c 'import time;print(time.time())')
  n=$(wc -l < runs/heat.jsonl | tr -d ' ')
  th=$(pmset -g therm 2>/dev/null | grep -v '^$' | tr '\n' ' ' | sed 's/  */ /g' | cut -c1-160)
  python3 -c "print(f'$i {$e-$s:.1f}s {$n/($e-$s)*60:.0f}/min | $th')" >> runs/heat.laps
done

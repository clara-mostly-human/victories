#!/bin/zsh
# after the old fill has ended: the same 40 positions with the old and the new solver, each with a store of its own
cd "$(dirname "$0")/.."
while pgrep -x grow3 > /dev/null; do sleep 2; done
for v in new old; do
  bin=../target-272c/release/grow3; extra=(); [ $v = old ] && { bin=../target/release/grow3; extra=(--slabs 0); }
  rm -f check-272c/$v.store* check-272c/$v.jsonl
  t0=$(date +%s)
  nice -n 19 $bin --list arena-oldest-first.txt --ticks check-272c/ticks-lines.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 $extra \
    --vs songbirdx_com --entries 6000000 --threads 5 --budget 60 --one-bits 24 --near-bits 24 --store check-272c/$v.store --store-min 4 \
    --store-merge 3000000 --pairs 0 --out check-272c/$v.jsonl > check-272c/$v.log 2>&1
  echo "$v: code $?, $(( $(date +%s) - t0 )) s, $(wc -l < check-272c/$v.jsonl) positions, $(grep -o 'other worth [0-9]*' check-272c/$v.log | sort | uniq -c | paste -sd, -)" >> check-272c/result.txt
done
echo ended >> check-272c/result.txt

#!/bin/bash
# work9.sh: the sit9 jobs of in9/, one after another, at the lowest priority, with the queue's own settings
cd /Users/me/Projects/victris/scratch/seven/queue; export RUST_MIN_STACK=268435456
for f in in9/*.q; do n=$(basename $f .q); [ -e stop ] && exit; [ -s out9/$n.jsonl ] && continue; mkdir claims9/$n 2>/dev/null || continue
  t=$(date +%s); nice -n 19 ./grow3 --situations $f --max 3 --bound 1 --no-shots 1 --ties 0 --values 0 --budget 40 --threads 1 --entries 600000 --one-bits 20 --near-bits 20 --pairs 0 --out out9/$n.part >> work9.log 2>&1 && mv out9/$n.part out9/$n.jsonl && echo "$(date +%T) $n $(( $(date +%s) - t )) s" >> done9.log || echo "$(date +%T) $n" >> failed9
done

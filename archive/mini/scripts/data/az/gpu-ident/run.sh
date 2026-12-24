#!/bin/sh
# identity check: old v new GPU grow3 on 3 unreached arena games, scratch stores, 2 threads; killed on batch.pause
cd /Volumes/Projects/victris/data/az/gpu-ident
PAUSE=/Volumes/Projects/victris/data/run/batch.pause
for B in 09174179b 2a34f87f0; do
  while [ -e $PAUSE ]; do sleep 30; done
  rm -f $B.store*  # scratch stores of this test only
  echo "$(date -u +%H:%M:%SZ) start $B" >> run.log
  /usr/bin/time -p taskpolicy -b nice -n 15 /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-$B --list list.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --budget 90 --entries 750000 --threads 2 --store $B.store --store-merge 1500000 --store-cap 250000000 --gpu 1 --gpu-backlog 1000000000000 --gpu-check 100000 --out $B.jsonl 2> $B.err < /dev/null > /dev/null &
  P=$!
  while kill -0 $P 2>/dev/null; do sleep 10; if [ -e $PAUSE ]; then pkill -P $P; kill $P; echo "$(date -u +%H:%M:%SZ) killed $B: batch.pause" >> run.log; fi; done
  wait $P; echo "$(date -u +%H:%M:%SZ) end $B rc $?" >> run.log
done
echo done >> run.log

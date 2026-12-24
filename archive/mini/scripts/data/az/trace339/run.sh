#!/bin/sh
# trace of the t339 disagreement; scratch stores only; A (CPU) then B (GPU, every table checked)
cd /Volumes/Projects/victris/data/az/trace339
C="--list list.txt --ticks ticks.txt --vs songbirdx_com --max 3 --bound 1 --maxdist 6 --budget 300 --store-min 2 --pairs 1 --threads 1"
echo "$(date -u +%H:%M:%SZ) start A" >> run.log
/usr/bin/time -p taskpolicy -b nice -n 15 /Volumes/Projects/victris/data/az/scratch-exact/grow3-bin/grow3-c77a7f0ae $C --entries 1500000 --store A.store --out A.jsonl 2> A.err < /dev/null > /dev/null
echo "$(date -u +%H:%M:%SZ) end A rc $?" >> run.log
echo "$(date -u +%H:%M:%SZ) start B" >> run.log
/usr/bin/time -p taskpolicy -b nice -n 15 /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-09174179b $C --entries 1500000 --store B.store --gpu 1 --gpu-backlog 1000000000000 --gpu-check 1000000000 --out B.jsonl 2> B.err < /dev/null > /dev/null
echo "$(date -u +%H:%M:%SZ) end B rc $?" >> run.log
echo done >> run.log

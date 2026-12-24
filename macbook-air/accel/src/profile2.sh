#!/bin/zsh
# profile2.sh DEPTH SECONDS: the newest solver (a0bf36f5e), CPU only, 10 threads, profiled from its start
cd /Users/me/Projects/victris/race
O=/Users/me/Projects/victris/accel/out; B=/Users/me/Projects/victris/accel/bin/solvernew
rm -f $O/new$1.store $O/new$1.store.log $O/new$1.jsonl
$B --list g24.orig.txt --all-ticks 1 --maxdist 6 --max $1 --bound 1 --vs songbirdx_com \
  --store $O/new$1.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --threads 10 --out $O/new$1.jsonl > $O/new$1.log 2> $O/new$1.err &
p=$!; t0=$(python3 -c 'import time;print(time.time())')
sleep 0.4
sample $p $2 1 -mayDie -file $O/new$1.sample > /dev/null 2>&1 &
wait $p; echo "exit $? after $(python3 -c "import time;print(round(time.time()-$t0,1))") s"
wait
wc -l < $O/new$1.jsonl; tail -8 $O/new$1.err | cut -c1-300

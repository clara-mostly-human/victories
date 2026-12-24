#!/bin/zsh
# One solver run (10 threads, CPU only, the race's own settings) with a sampling profile of
# 12 seconds from its middle.
cd /Users/me/Projects/victris/race
O=/Users/me/Projects/victris/accel/out
rm -f $O/prof.store* $O/prof.jsonl
/Users/me/Projects/victris/accel/bin/solverprof --list g24.orig.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com \
  --store $O/prof.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --threads 10 --out $O/prof.jsonl > $O/prof.log 2> $O/prof.err &
p=$!
sleep 7
sample $p 12 1 -mayDie -file $O/prof.sample > /dev/null 2>&1
wait $p
wc -l $O/prof.jsonl
rm -f $O/prof.store*

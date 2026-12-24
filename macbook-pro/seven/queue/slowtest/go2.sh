#!/bin/bash
export RUST_MIN_STACK=268435456; cd /Users/me/Projects/victris/scratch/seven/queue/slowtest
taskpolicy -b ../grow3 --situations b.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 400 --out two-1.out > two-1.log 2>&1 &
taskpolicy -b ../grow3 --situations b.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 400 --out two-2.out > two-2.log 2>&1 &
wait
taskpolicy -b ../grow3 --situations b.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 400 --out one.out > one.log 2>&1
nice -n 19 ../grow3 --situations b.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 70 --out fast2.out > fast2.log 2>&1
echo done > done2

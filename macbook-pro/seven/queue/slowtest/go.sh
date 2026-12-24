#!/bin/bash
# go.sh: the same 8 positions of file 43 on a fast core and on the two slow ones, for how much slower these are
export RUST_MIN_STACK=268435456; cd /Users/me/Projects/victris/scratch/seven/queue/slowtest
nice -n 19 ../grow3 --situations ab.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 70 --out fast.out > fast.log 2>&1 &
taskpolicy -b ../grow3 --situations a.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 400 --out slow-a.out > slow-a.log 2>&1 &
taskpolicy -b ../grow3 --situations b.in --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --budget 400 --out slow-b.out > slow-b.log 2>&1 &
wait; echo done > done

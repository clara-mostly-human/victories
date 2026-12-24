cd /Users/me/Projects/victris/race
rm -f runs/i-bench.*(N)
bin/fed/grow3 --list g5.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --parts 250 --limit 300 --store runs/i-bench.store --out runs/i-bench.jsonl --threads 10 --feeders 3 --solves 64 --feed-bench 100000 > runs/i-bench.log 2> runs/i-bench.err; echo EXIT $? >> runs/i-bench.err

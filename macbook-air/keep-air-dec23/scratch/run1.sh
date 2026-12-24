cd /Users/me/Projects/victris/race
N=$1; shift
rm -f runs/$N.jsonl runs/$N.store*
/usr/bin/time -l bin/fed/grow3 --all-ticks 1 --maxdist 6 --bound 1 --vs songbirdx_com --store-min 2 --one-bits 23 --entries 1500000 --budget 90 --store runs/$N.store --out runs/$N.jsonl "$@" > runs/$N.log 2> runs/$N.err; echo "EXIT $?" >> runs/$N.err

cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=20
for p in 0 1; do nice -n 10 ./guided-k v11.json th-hidchg.jsonl th-hidchg.g$p --grade 6 --part $p/2 > th-hidchg.log$p 2>&1 & done; wait
cat th-hidchg.g[01] > th-hidchg.graded.jsonl
echo done > th-hidchg.done

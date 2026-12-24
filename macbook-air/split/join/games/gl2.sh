# gl2.sh: the moves changed in the L2 games so far, solved exactly at the true place
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=20
grep -h "^CHANGED" out/L2-*.txt | sed 's/^CHANGED //' | grep '"sight":false' > l2chg.jsonl
for p in 0 1; do nice -n 10 ./guided-k v11.json l2chg.jsonl l2chg.g$p --grade 5 --part $p/2 > l2chg.log$p 2>&1 & done; wait
cat l2chg.g? > l2chg.graded.jsonl; date > l2chg.done

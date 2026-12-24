# gr2.sh NAME: grades th-NAME.jsonl so far, exact hp and the long search's value
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=21
cp th-$1.jsonl th-$1.now; n=$(wc -l < th-$1.now)
for p in 0 1 2; do nice -n 10 ./guided-k v11.json th-$1.now th-$1.g$p --grade 6 --part $p/3 & done; wait
cat th-$1.g[012] > th-$1.graded.jsonl
grep LOOKED th-$1.log | tail -1
python3 -I grade2.py th-$1.graded.jsonl

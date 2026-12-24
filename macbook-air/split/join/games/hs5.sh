# hs5.sh IN NAME WAYS: settings of the solver on every recorded turn of IN, two at a time
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
for p in 0 1; do ./hiddenset-g weigh live12s.json $1 $2.w$p $3 --ticks 5 --part $p/2 2>> $2.log & done; wait
echo ended >> $2.log

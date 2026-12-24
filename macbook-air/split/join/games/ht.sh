# ht.sh IN NAME: every move's exact cost on the likely tiles, on three cores
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=21
for p in 0 1 2; do nice -n 5 ./hiddenset-d table $1 ht-$2.t$p --part $p/3 2>> ht-$2.log & done; wait
echo ended >> ht-$2.log

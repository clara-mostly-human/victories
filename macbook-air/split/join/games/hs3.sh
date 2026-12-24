# hs3.sh WAYS NAME: weighs the settings on each piece as it comes, on three cores
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
for i in 1 2 3 4; do
  while [[ ! -e hs-$i.jsonl ]]; do sleep 1; done
  for p in 0 1 2; do nice -n 5 ./hiddenset-b weigh live12s.json hs-$i.jsonl hs-$2-$i.w$p $1 --part $p/3 2>> hs-$2.log & done; wait
done
echo "all weighed" >> hs-$2.log

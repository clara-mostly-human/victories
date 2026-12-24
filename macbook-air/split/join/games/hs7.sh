# hs7.sh: today's rule, the new one, and the new one with a limit of 1 and of 3 hp, on each piece of hs6.sh as it comes
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
for i in 1 2 3 4; do
  while [[ ! -e hb-$i.jsonl ]]; do sleep 1; done
  for p in 0 1; do ./hiddenset-g weigh live12s.json hb-$i.jsonl hbw-$i.w$p 3:3:0:1:0,3:1.5:0.5:1:4,3:1:0.5:1:4 --ticks 5 --part $p/2 2>> hbw.log & done; wait
done
echo ended >> hbw.log

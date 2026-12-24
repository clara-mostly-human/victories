#!/bin/zsh
# alone.sh: the rule as it is against the one in which every number of ticks from 4 on counts by itself, on every recorded game once it is weighed; over 6 ticks
cd /Users/me/Projects/victris/split/join/games
for n in {18..29}; do
  while [[ ! -s hrw-$n.w2 ]]; do [[ -e rec-stop ]] && exit 0; sleep 3; done
  for p in 0 1; do nice -n 10 ./hiddenset-u weigh st18t.json hr-$n.jsonl hra-$n.p$p 3:1.5:0.5:1:4,3:1.5:0.5:1:14 --ticks 6 --part $p/2 2>> hra.log & done; wait
  for p in 0 1; do mv hra-$n.p$p hra-$n.w$p; done; echo "alone $n $(date +%T)" >> hra.list
done
echo done >> hra.list

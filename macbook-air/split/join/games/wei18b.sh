#!/bin/zsh
# wei18b.sh: every recorded game as it comes: the rule as it is, from 0.5 hp, and over 10 tiles (in a move's time), then the table with no limit of time
cd /Users/me/Projects/victris/split/join/games
for n in {18..29}; do
  while [[ ! -s hr-$n.jsonl ]]; do [[ -e rec-stop ]] && exit 0; sleep 3; done
  for p in 0 1 2; do nice -n 10 ./hiddenset-s weigh st18t.json hr-$n.jsonl hrw-$n.p$p 3:1.5:0.5:1:4,3:0.5:0.5:1:4,10:1.5:0.5:1:4 --ticks 5 --part $p/3 2>> hrw.log & done; wait
  for p in 0 1 2; do nice -n 10 ./hiddenset-s table hr-$n.jsonl hrt-$n.p$p --part $p/3 --ticks 5 2>> hrw.log & done; wait
  for p in 0 1 2; do mv hrw-$n.p$p hrw-$n.w$p; mv hrt-$n.p$p hrt-$n.t$p; done
  echo "weighed $n $(date +%T)" >> hrw.list
done
echo done >> hrw.list

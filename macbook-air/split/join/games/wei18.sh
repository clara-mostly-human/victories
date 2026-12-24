#!/bin/zsh
# wei18.sh: weighs every recorded game as it comes, two parts at once, then the table without a limit of time
cd /Users/me/Projects/victris/split/join/games
for n in {18..29}; do
  while [[ ! -s hr-$n.jsonl ]]; do [[ -e rec-stop ]] && exit 0; sleep 5; done
  [[ -s hrw-$n.w1 ]] && continue
  for p in 0 1; do nice -n 10 ./hiddenset-s weigh st18t.json hr-$n.jsonl hrw-$n.p$p 3:1.5:0.5:1:4,3:1:0.5:1:4,3:0.5:0.5:1:4,3:1.5:0.5:1:3 --ticks 5 --part $p/2 2>> hrw.log & done; wait
  for p in 0 1; do mv hrw-$n.p$p hrw-$n.w$p; done
  echo "weighed $n $(date +%T)" >> hrw.list
done

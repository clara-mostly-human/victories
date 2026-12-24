#!/bin/zsh
# both18.sh: game by game: the rule as it is against the one with every number of ticks from 4 on by itself (over 6 ticks, two at once, so that the
# solver has a core as in a game), then the table with no limit of time where there is none yet
cd /Users/me/Projects/victris/split/join/games
for n in {18..29}; do
  while [[ ! -s hr-$n.jsonl ]]; do [[ -e rec-stop ]] && exit 0; sleep 3; done
  for p in 0 1; do nice -n 5 ./hiddenset-u weigh st18t.json hr-$n.jsonl hra-$n.p$p 3:1.5:0.5:1:4,3:1.5:0.5:1:14 --ticks 6 --part $p/2 2>> hra.log & done; wait
  for p in 0 1; do mv hra-$n.p$p hra-$n.w$p; done
  if [[ ! -s hrt-$n.t2 ]]; then
    for p in 0 1 2; do nice -n 10 ./hiddenset-u table hr-$n.jsonl hrt-$n.p$p --part $p/3 --ticks 5 2>> hrw.log & done; wait
    for p in 0 1 2; do mv hrt-$n.p$p hrt-$n.t$p; done
  fi
  echo "both $n $(date +%T)" >> hra.list
done
echo done >> hra.list

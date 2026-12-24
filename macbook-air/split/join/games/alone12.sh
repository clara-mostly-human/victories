#!/bin/zsh
# alone12.sh: both forms on the older turns (v12's networks, up to 10 ticks out of sight), over 6 ticks: turns the pattern was not found on
cd /Users/me/Projects/victris/split/join/games
while ! grep -q done hra.list; do sleep 3; done
for n in 1 2 3 4; do
  for p in 0 1; do nice -n 8 ./hiddenset-u weigh st18t.json hb-$n.jsonl hc-$n.p$p 3:1.5:0.5:1:4,3:1.5:0.5:1:14 --ticks 6 --part $p/2 2>> hc.log & done; wait
  for p in 0 1; do mv hc-$n.p$p hc-$n.w$p; done; echo "older $n $(date +%T)" >> hc.list
done; echo done >> hc.list

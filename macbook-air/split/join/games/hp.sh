cd /Users/me/Projects/victris/split/join/games
for k in low true; do for r in 1 2; do ./hiddenset-r weigh live12s.json hp-$k.jsonl hpw-$k.$r 3:1.5:0.5:1:4 --ticks 5 2>> hpw.log; done; done
date > hpw.done

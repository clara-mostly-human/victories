#!/bin/bash
# pkg.sh [SECONDS]: a reminder that ends when a package of games is ready to be sent, when "bad" leaves the value in badseen, on trouble with the training, or after SECONDS; says what there is
cd /Users/me/Projects/victris/scratch/gsp1; e=$(( $(date +%s) + ${1:-1200} )); [ -e badseen ] || echo 0 > badseen; l0=$(wc -l < gsp/run/log); m0=$(wc -l < mem.log); v0=$(wc -l < level.log)
while [ $(date +%s) -lt $e ]; do
  ls gsp/out | grep -q 'txz$' && { sleep 1; break; }
  b=$(grep '^forest' gsp/run/game.log 2>/dev/null | tail -1 | sed -n 's/.*bad \([0-9]*\).*/\1/p'); [ "${b:-0}" -gt $(cat badseen) ] && { echo "BAD: $(cat badseen) -> $b"; grep -n '' gsp/run/game.log | tail -6 | cut -c1-500; echo $b > badseen; break; }
  tail -n +$((l0+1)) gsp/run/log | grep -q 'ended\|LEAK \|NOT packed\|ENDED' && { echo TROUBLE; break; }
  tail -n +$((m0+1)) mem.log | grep -q 'only\|stops' && { echo "TROUBLE: memory"; break; }
  kill -0 $(cat gsp/run/main) 2>/dev/null || { echo "TROUBLE: the training doesn't run"; break; }
  u=$(grep "^forest" gsp/run/game.log 2>/dev/null | tail -1 | sed -n "s/.*turns; \([0-9]*\) MB in use.*/\1/p"); [ "${u:-0}" -gt 5900 ] && { echo "TROUBLE: $u MB in use, over 5900: stop, then GAMES=160 ./run.sh"; break; }
  [ $(tail -n +$((v0+1)) level.log | grep -c "level") -gt 0 ] && tail -n +$((v0+1)) level.log | awk "\$5+0 >= 1 {f=1} END {exit !f}" && { echo "TROUBLE: macOS warned for over a second"; break; }
  sleep 3
done
for p in gsp/out/*.txz; do [ -e $p ] && { grep -q "$(basename $p)" nets-in.log || ./nets-in.sh $p; }; done; ./look.sh 4 | cut -c1-190

#!/bin/bash
# lines a move of today's search at 150 ms with 0, 2, 4, 6 solvers beside it, and of two such searches at once; the match holds meanwhile
S=/Users/me/Projects/victris/scratch; cd $S/load; N=$S/netmatch; K=$S/seven/kit/kit8; mkdir -p t
touch $N/stop; while kill -0 $(cat $N/pid) 2>/dev/null; do sleep 1; done
while ! grep -q '^exit' build.log; do sleep 1; done; sleep 2
export GPUSEARCH_AHEAD=12
sp() { ./speed $S/live/nets 150 0 1200000 20 2t8h128w2048n512 2>&1; }
free() { memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'; }
mine=$(pgrep -x grow3 | tr '\n' ' '); kill -STOP $mine
echo "== 0 solvers, $(free)% free"; sp > t/s0 & p=$!; sleep 3; ./cores 6; wait $p; cat t/s0
kill -CONT $mine; sleep 1
echo "== 2 solvers, $(free)% free"; sp > t/s2 & p=$!; sleep 3; ./cores 6; wait $p; cat t/s2
# (more of them only for the test: jobs of the first list again, their answers go nowhere)
x=(); for i in 1 2 3 4; do
  l=$(sed -n "$((i * 20))p" $K/jobs/round2.list); set -- $l; o=$1 m=$2; shift 3; printf '%s\n' "$@" | tr , ' ' > t/$i.t
  (cd $K; exec nice -n 19 ./grow3 --list $m.txt --ticks $S/load/t/$i.t --ticks-order 1 --maxdist 99 --max 7 --bound 1 --vs songbirdx_com --entries 4000000 --threads 1 --budget 200 --growth 4 --one-bits 22 --near-bits 22 --pairs 0 --out $S/load/t/$i.out > /dev/null 2>&1) & x+=($!)
  if [ $i -eq 2 ] || [ $i -eq 4 ]; then sleep 6; echo "== $((i + 2)) solvers, $(free)% free"; sp > t/s & p=$!; sleep 3; ./cores 6; wait $p; cat t/s; fi
  [ "$(free)" -lt 22 ] && { echo "no more: $(free)% free"; break; }
done
kill ${x[@]}; sleep 1
echo "== two searches at once, 2 solvers, $(free)% free"; export GPUSEARCH_FROM=$(( $(date +%s) + 12 )); sp > t/a & p=$!; sp > t/b & q=$!; sleep 13; ./cores 6; wait $p $q; cat t/a t/b
unset GPUSEARCH_FROM; rm -f $N/stop; echo "== end $(free)% free"

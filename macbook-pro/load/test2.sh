#!/bin/bash
# after the 12 games: lines a move of today's search at 150 ms with solvers beside it (none, two on the slow cores, those and 1, 2, 4 on the fast ones),
# and of two such searches at once; then the network match goes on
S=/Users/me/Projects/victris/scratch; cd $S/load; N=$S/netmatch; K=$S/seven/kit/kit8; mkdir -p t; x=()
say() { echo "$(date +%T) $*"; }
end() { [ ${#x[@]} -gt 0 ] && kill ${x[@]} 2>/dev/null; x=(); echo 9 > $S/seven/slow; pkill -CONT -x grow3; }
trap 'end; exit' TERM INT
while ! grep -q '12 games done' $S/play/joint/go.log; do sleep 2; done; sleep 2
export GPUSEARCH_AHEAD=12
free() { memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'; }
sp() { say "== $1, $(free)% free"; ./speed $S/live/nets 150 0 1200000 24 2t8h128w2048n512 > t/s 2>&1 & p=$!; sleep 5; ./cores 5; wait $p; tail -n +3 t/s | cut -c1-300; }
mine=$(pgrep -x grow3 | tr '\n' ' '); echo 0 > $S/seven/slow   # (the test's own solvers stay on the fast cores)
more() { # one solver more, on the fast cores
    local i=$((${#x[@]} + 1)) l; l=($(sed -n "$((i * 20))p" $K/jobs/round2.list)); printf '%s\n' "${l[@]:3}" | tr , ' ' > t/$i.t
    (cd $K; exec nice -n 19 ./grow3 --list ${l[1]}.txt --ticks $S/load/t/$i.t --ticks-order 1 --maxdist 99 --max 7 --bound 1 --vs songbirdx_com --entries 4000000 --threads 1 --budget 200 --growth 4 --one-bits 22 --near-bits 22 --pairs 0 --out $S/load/t/$i.out > /dev/null 2>&1) & x+=($!)
}
sp "2 solvers on the slow cores"
kill -STOP $mine; sleep 1; sp "no solver"; kill -CONT $mine
more; sleep 5; sp "2 slow, 1 fast"
more; sleep 5; sp "2 slow, 2 fast"
if [ "$(free)" -gt 30 ]; then more; more; sleep 5; sp "2 slow, 4 fast"; fi
kill ${x[@]}; x=(); sleep 1
sp "2 solvers on the slow cores, again"
say "== two searches at once, 2 solvers on the slow cores, $(free)% free"
export GPUSEARCH_FROM=$(( $(date +%s) + 12 )); for k in a b; do ./speed $S/live/nets 150 0 1200000 24 2t8h128w2048n512 > t/$k 2>&1 & done; sleep 14; ./cores 5; wait %1 %2 2>/dev/null; wait $(pgrep -x speed) 2>/dev/null; while pgrep -x speed > /dev/null; do sleep 1; done; for k in a b; do tail -n +3 t/$k | cut -c1-300; done
unset GPUSEARCH_FROM; end; rm -f $N/stop
sed -i '' 's/netmatch-1/netmatch-2/' $N/go.sh; (cd $N; nohup caffeinate -is ./go.sh 40 > /dev/null 2>&1 &)
say "end, $(free)% free"

#!/bin/bash
# after 24 games of the network match: 19cad79ad's `same` and `holds`, the tree check of 85e4607bc, then 12 games of the joint search of 85e4607bc
# against today's, then the network match goes on. The solving is frozen meanwhile (kill -STOP), so that nothing else of ours runs.
S=/Users/me/Projects/victris/scratch; R=/Users/me/Projects/victris/repo; N=$S/netmatch; J=$S/play/joint; cd $J
. $S/env.sh; export NETS=$S/live/nets JOINT_MODELS=$S/live/ane-air MODELS=$S/live/ane-air
say() { echo "$(date +%T) $*" >> $J/go.log; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }   # a program of ours with what it started
run() { # SECONDS OUT CMD...: ended after so long, under 20% free memory, or by the file `stop`
    local t=$(( $(date +%s) + $1 )) o=$2; shift 2; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 20 ] || [ -e $J/stop ] || [ $(date +%s) -gt $t ]; then say "ended $1 with $f% free"; all $p; fi
        sleep 2
    done
}
while [ "$(grep -c '^GAME' $N/g80-live.txt)" -lt 23 ] && kill -0 $(cat $N/pid) 2>/dev/null; do sleep 2; done
touch $N/stop; say "the match ends after the game under way"
while kill -0 $(cat $N/pid) 2>/dev/null; do sleep 1; done
say "$(grep -c '^GAME' $N/g80-live.txt) games of the network match"
pkill -STOP -x grow3; sleep 2
cd $S/waves/check7
run 400 same.out sh mini-check-7.sh $S/src-19ca same; say "19cad79ad same: $(grep 'test result' same.out | tr '\n' ' ')"
run 200 holds.out sh mini-check-7.sh $S/src-19ca holds; say "19cad79ad holds: $(grep 'wrong$' holds.out | tr '\n' ' ')"
cd $J
check() { for b in 0 2; do JOINT_CHECK=1 JOINT_BESIDE=$b ./joint-85e4607bc $NETS 150 50 10 16384; done; }
run 200 holds.out check; say "85e4607bc holds: $(grep 'wrong$' holds.out | tr '\n' ' ')"
if [ "$(grep -c '^0 wrong' holds.out)" -eq 2 ]; then
    for m in columns-21 pillars-21; do
        run 3000 $m.out sh joint-games.sh $R $m 700 3; say "$m: $(grep -c 'GAME' $m.out) games"
    done
fi
pkill -CONT -x grow3
rm -f $N/stop; (cd $N; nohup caffeinate -is ./go.sh 40 > /dev/null 2>&1 &)
say done

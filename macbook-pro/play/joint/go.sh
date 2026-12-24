#!/bin/bash
# after 24 games of the network match: the tree check of 85e4607bc, then 12 games of the joint search against today's, then the network match goes on.
# The solving is frozen meanwhile (kill -STOP), so that nothing else of ours runs.
S=/Users/me/Projects/victris/scratch; R=/Users/me/Projects/victris/repo; N=$S/netmatch; J=$S/play/joint; cd $J
. $S/env.sh; export NETS=$S/live/nets JOINT_MODELS=$S/live/ane-air
say() { echo "$(date +%T) $*" >> $J/go.log; }
while [ "$(grep -c '^GAME' $N/g80-live.txt)" -lt 23 ] && kill -0 $(cat $N/pid) 2>/dev/null; do sleep 2; done
touch $N/stop; say "the match ends after the game under way"
while kill -0 $(cat $N/pid) 2>/dev/null; do sleep 1; done
say "$(grep -c '^GAME' $N/g80-live.txt) games of the network match"
pkill -STOP -x grow3; sleep 2
for b in 0 2; do JOINT_CHECK=1 JOINT_BESIDE=$b ./joint-85e4607bc $NETS 150 50 10 16384 2>&1 | grep -v 'a batch took'; done > holds.out
say "tree check: $(grep 'wrong' holds.out | tr '\n' ' ')"
if [ "$(grep -c '^0 wrong' holds.out)" -eq 2 ]; then
  for m in columns-21 pillars-21; do
    [ -e stop ] && break
    sh joint-games.sh $R $m 700 3 > $m.out 2>&1 & P=$!
    while kill -0 $P 2>/dev/null; do
      F=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
      if [ "${F:-100}" -lt 20 ] || [ -e stop ]; then say "ended with $F% free"; pkill -P $P; kill $P; fi
      sleep 5
    done
    say "$m: $(grep -c ' *GAME' $m.out) games"
  done
fi
pkill -CONT -x grow3
rm -f $N/stop; (cd $N; nohup caffeinate -is ./go.sh 40 > /dev/null 2>&1 &)
say done

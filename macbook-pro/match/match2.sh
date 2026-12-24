#!/bin/bash
# after the speed test: the GPU step timer (45 s, alone on the GPU), then the two network matches on 4 threads (6 and 8 are only 4%
# and 2% faster, the GPU is full), with the solver's fill on the other 4 fast cores; then self-play with batchplay-4
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512; T=4
./guard.sh & g=$!; trap 'kill $g' EXIT
while ! grep -q '^exit' $S/live/build-steps.log; do sleep 1; done; tail -1 $S/live/build-steps.log
while ! grep -q '^exit' $S/selfplay/build4.log; do sleep 1; done; tail -1 $S/selfplay/build4.log
{ echo "70293fbbd, Apple M1 Max, $(date)"; $S/live/src16/field-marshal/target/release/examples/steps $S/live/nets columns-21; echo "exit $?"; } > $S/live/steps-70293fbbd-m1max.txt 2>&1
echo "$(date +%T) STEPS ENDED"
rm -f $S/open-map/stop; echo 4 > $S/open-map/threads; ( cd $S/open-map; nohup ./fill5.sh 60 >> fill5.out 2>&1 & )
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./matchgpu $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ]; then break; fi
    echo "$(date +%T) $4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  echo "$(date +%T) MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
play columns-21 columns-night-exact columns-start c1.jsonl 1000 20 $W $W
play pillars-21 pillars-round1-exact pillars-start p1.jsonl 1000 20 $W $W
echo "$(date +%T) NETWORK MATCHES ENDED"

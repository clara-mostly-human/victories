#!/bin/bash
# the whole queue: the columns match under way to its end (40 games); pillars 100 games; the next release's timing alone on the GPU
# (the solver's fill stopped for it); columns 100 games; the GPU solver at 5 ticks, 20 minutes; self-play, 4 hours
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512; T=4
./guard.sh & g=$!; trap 'kill $g' EXIT
say() { echo "$(date +%T) $*"; }
while pgrep -x matchgpu > /dev/null; do sleep 1; done
say "MATCH ENDED c1.jsonl: $(python3 -I matchsum.py c1.jsonl)"
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./matchgpu $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ]; then break; fi
    say "$4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  say "MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
play pillars-21 pillars-repaired-plain pillars-start p2.jsonl 1000 50 $W $W
until grep -q '^exit' $S/build-known.log; do sleep 2; done; say "builds: $(tail -1 $S/build-known.log)"
again=0; if pgrep -f '[.]/fill5[.]sh' > /dev/null; then again=1; touch $S/open-map/stop; while pgrep -f '[.]/fill5[.]sh' > /dev/null; do sleep 1; done; fi
say "timing starts"; $S/known.sh > $S/live/known-m1max.txt 2>&1; say "TIMING ENDED, code $?"
if [ $again = 1 ]; then rm -f $S/open-map/stop; ( cd $S/open-map; nohup ./fill5.sh 60 >> fill5.out 2>&1 & ); fi
play columns-21 columns-repaired-exact columns-night-exact c2.jsonl 1000 50 $W $W
say "NETWORK MATCHES ENDED"
if [ -f stop ]; then say "stop file: no solver, no self-play"; exit 0; fi
python3 -I $S/hard1.py 1200 8 > $S/gpu-solver/hard5-m1max.txt 2>&1; say "SOLVER ENDED, code $?"
if [ -f stop ]; then say "stop file: no self-play"; exit 0; fi
cd $S/selfplay/run4; say "self-play starts"
QUICK=800 MEM=12 ./batchplay lessons arena-21 nets/arena-start.json lessons-arena4 8 256 12800 64000000 4 > lessons-arena4.log 2>&1; say "SELF-PLAY ENDED, code $?"

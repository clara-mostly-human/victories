#!/bin/bash
# the whole queue: the running match stands still for the next release's timing (known19.sh, alone on the GPU), then goes on to its
# end (40 games of columns); pillars 100 games; columns 100 games; the GPU solver at 5 ticks, 20 minutes; self-play, 4 hours
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512; T=4
./guard.sh & g=$!; trap 'kill $g' EXIT
say() { echo "$(date +%T) $*"; }
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./matchgpu $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ] || [ -f ${4%.jsonl}.enough ]; then break; fi
    say "$4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  say "MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
m=$(pgrep -x matchgpu | head -1)
while pgrep -f 'known19[.]sh' > /dev/null; do sleep 1; done; say "TIMING ENDED"
until grep -q '^exit' $S/build-cuts.log; do sleep 1; done; say "net-cuts build: $(tail -1 $S/build-cuts.log)"
$S/net-cuts/net-cuts/run.sh $S/live/nets > $S/net-cuts/net-cuts-m1max.txt 2> $S/net-cuts/run-err.txt; say "NET-CUTS ENDED, code $?"
until grep -q '^exit' $S/build20.log; do sleep 1; done; say "build of e2beb5cab: $(tail -1 $S/build20.log)"
$S/known20.sh > $S/live/lists-m1max.txt 2>&1; say "E2BEB5CAB ENDED, code $?"
kill -CONT $m; while kill -0 $m 2> /dev/null; do sleep 1; done
play columns-21 columns-night-exact columns-start c1.jsonl 1000 20 $W $W
# (at 40 games, looked at once: is A ahead by more than the 95% margin? then the match ends there)
( until [ "$(cat p2.jsonl 2> /dev/null | wc -l)" -ge 40 ]; do sleep 2; done
  r=$(python3 -I matchsum.py p2.jsonl); say "pillars at 40: $r"
  if echo "$r" | python3 -I -c "import re,sys; m=re.search(r'pairs: ([0-9.]+)% \+- ([0-9.]+)', sys.stdin.read()); sys.exit(0 if float(m[1]) - float(m[2]) > 50 else 1)"; then
    touch p2.enough; say "clearly ahead: the pillars match ends here"; pkill -x matchgpu; fi ) &
play pillars-21 pillars-repaired-plain pillars-start p2.jsonl 1000 50 $W $W
play columns-21 columns-steps-plain columns-night-exact c2.jsonl 1000 50 $W $W
say "NETWORK MATCHES ENDED"
if [ -f stop ]; then say "stop file: no solver, no self-play"; exit 0; fi
python3 -I $S/hard1.py 1200 8 > $S/gpu-solver/hard5-m1max.txt 2>&1; say "SOLVER ENDED, code $?"
if [ -f stop ]; then say "stop file: no self-play"; exit 0; fi
cd $S/selfplay/run4; say "self-play starts"
QUICK=800 MEM=12 ./batchplay lessons arena-21 nets/arena-start.json lessons-arena4 8 256 12800 64000000 4 > lessons-arena4.log 2>&1; say "SELF-PLAY ENDED, code $?"

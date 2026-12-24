#!/bin/bash
# the columns match under way to its end (40 games), then 100 games pillars-repaired-plain v pillars-start and 100 games
# columns-repaired-exact v columns-night-exact, starts from 1000, 4 threads; the solver's fill beside them; then self-play (go.sh)
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512; T=4
./guard.sh & g=$!; trap 'kill $g' EXIT
while pgrep -x matchgpu > /dev/null; do sleep 1; done
echo "$(date +%T) MATCH ENDED c1.jsonl: $(python3 -I matchsum.py c1.jsonl)"
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./matchgpu $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ]; then break; fi
    echo "$(date +%T) $4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  echo "$(date +%T) MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
play pillars-21 pillars-repaired-plain pillars-start p2.jsonl 1000 50 $W $W
play columns-21 columns-repaired-exact columns-night-exact c2.jsonl 1000 50 $W $W
echo "$(date +%T) NETWORK MATCHES ENDED"

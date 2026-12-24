#!/bin/bash
# once 41538223f's games have ended (its queue would start the GPU solver next: that is put off): how fast the match program is on
# 2, 4, 6 and 8 threads, 60 s each, and with GPUSEARCH_SIDE=1 on the fastest; then columns-night-exact v columns-start and
# pillars-round1-exact v pillars-start, starts from 1000: 40 games of each first, then to 100, then to 200. The self-play stays paused, the solver's fill stopped.
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512
until grep -q 'PART ENDED: games pillars-21' $S/tests10.out; do sleep 0.5; done
pkill -9 -f '[.]/tests10[.]sh'; pkill -f '[.]/hard[.]sh h 1 8'; pkill -f 'target-gpu/release/grow3'; sleep 1
echo "$(date +%T) the bot's games have ended"
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
while ! grep -q '^exit' $S/live/build16.log; do sleep 1; done; tail -1 $S/live/build16.log
( cd $S/live/src16/field-marshal; echo "70293fbbd, Apple M1 Max, $(date)"; uptime
  GPUSEARCH_NETS=$S/live/nets cargo test --release -p victris-gpusearch --test metal -- --nocapture; echo "test exit $?"
  GPUSEARCH_SPENT=1 target/release/examples/speed $S/live/nets 450 100 500000 30 3,3j1,2w2048,2w2048j1; echo "speed exit $?" ) > $S/live/joined-70293fbbd-m1max.txt 2>&1
echo "$(date +%T) JOINED ENDED"
( cd $S/live/src17/field-marshal; echo "d918b4edb, Apple M1 Max, $(date)"
  GPUSEARCH_NETS=$S/live/nets cargo test --release -p victris-gpusearch --test metal -- --nocapture; echo "test exit $?" ) > $S/live/join-run/metal-d918b4edb.txt 2>&1
( cd $S/live/join-run; for a in v10 lost; do sh gpu-search/v10-check.sh $S/live/src17 $a; done )
echo "$(date +%T) JOINED RELEASE ENDED"
while ! grep -q '^exit' build2.log; do sleep 1; done; tail -1 build2.log; [ -x two/match-gpu/matchgpu ] || exit 1
cp two/match-gpu/matchgpu two/match-gpu/matchsum.py .
./guard.sh & g=$!; trap 'kill $g' EXIT
speed() { rm -f speed.jsonl; STOP_AFTER=60 ./matchgpu columns-21 nets/columns-night-exact.json nets/columns-night-exact.json 0 50 $1 $W $W speed.jsonl 2>&1 | tail -1; }
rate() { grep -o '[0-9]* lines a second' | cut -d' ' -f1; }
best=0; T=4
for t in 4 6 8; do
  r=$(speed $t); echo "$(date +%T) $t threads: $r"; n=$(echo "$r" | rate)
  if [ "${n:-0}" -gt $((best * 103 / 100)) ]; then best=$n; T=$t; fi
done
export GPUSEARCH_SIDE=1; r=$(speed $T); echo "$(date +%T) $T threads, side by side: $r"; n=$(echo "$r" | rate)
if [ "${n:-0}" -gt $((best * 103 / 100)) ]; then best=$n; else unset GPUSEARCH_SIDE; fi
echo "$(date +%T) SPEED ENDED: going on with $T threads, side ${GPUSEARCH_SIDE:-0}, $best lines a second"
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./matchgpu $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ]; then break; fi
    echo "$(date +%T) $4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  echo "$(date +%T) MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
J=${W}j1
play columns-21 columns-night-exact columns-start c1.jsonl 1000 20 $W $W
play pillars-21 pillars-round1-exact pillars-start p1.jsonl 1000 20 $W $W
# the search against itself: is the program fair to both sides?
play columns-21 columns-night-exact columns-night-exact self-columns.jsonl 0 10 $W $W
play columns-21 columns-night-exact columns-night-exact joined-columns.jsonl 0 20 $J $W
play pillars-21 pillars-round1-exact pillars-round1-exact joined-pillars.jsonl 0 20 $J $W
play arena-21 arena-start arena-start joined-arena.jsonl 0 20 $J $W
# then more of the two network matches, to 100 and to 200 games
for pairs in 50 100; do
  play columns-21 columns-night-exact columns-start c1.jsonl 1000 $pairs $W $W
  play pillars-21 pillars-round1-exact pillars-start p1.jsonl 1000 $pairs $W $W
done
echo "$(date +%T) ALL ENDED"

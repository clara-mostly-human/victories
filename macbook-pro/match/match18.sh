#!/bin/bash
# the wide pillars network, the strength test of lines that go down in groups, wide columns only if wide pillars wins
# (scripts put into between/ are run before the next step, alone on the GPU, and moved to done/)
# columns-new-plain v columns-night-exact, then the wide networks (1024x512) with 30% fewer lines: pillars-wide-plain v pillars-new-plain,
# columns-wide-plain v columns-steps-plain; 60 games each, on to 100 only if 50% is still within
# the 95% margin; then the sixth GPU solver (slot6.sh, 35 minutes); then self-play, 4 hours
S=/Users/me/Projects/victris/scratch; cd $S/match
W=142000:2w2048f512; T=4; P=matchgpu  # the program that plays
LESS=99400:2w2048f512  # 30% fewer lines, about what a 1024x512 network costs on the mini (it measured 20% to 40%)
./guard.sh & g=$!; trap 'kill $g' EXIT
say() { echo "$(date +%T) $*"; }
play() { # MAP A B OUT FIRST PAIRS A_SETTING B_SETTING
  while [ ! -f stop ]; do
    ./$P $1 nets/$2.json nets/$3.json $5 $6 $T $7 $8 $4 >> $4.log 2>&1; code=$?
    if [ $code -eq 0 ]; then break; fi
    say "$4 ended with code $code on $T threads"; if [ $T -gt 2 ]; then T=$((T - 2)); else break; fi; sleep 10
  done
  say "MATCH ENDED $4: $(python3 -I matchsum.py $4)"
}
clear() { python3 -I matchsum.py $1 | python3 -I -c "import re,sys; m=re.search(r'pairs: ([0-9.]+)% \+- ([0-9.]+)', sys.stdin.read()); sys.exit(0 if abs(float(m[1]) - 50) > float(m[2]) else 1)"; }
won() { python3 -I matchsum.py $1 | python3 -I -c "import re,sys; m=re.search(r'pairs: ([0-9.]+)%', sys.stdin.read()); sys.exit(0 if float(m[1]) > 50 else 1)"; }
between() { for f in between/*.sh; do if [ -f "$f" ]; then say "between: $f"; bash "$f"; say "BETWEEN ENDED $f, code $?"; mv "$f" done/; fi; done; }
both() { # MAP A B OUT A_SETTING: 60 games, then 40 more if it is not clear
  play $1 $2 $3 $4 1000 30 $5 $W
  if clear $4; then say "$4 is clear at 60 games"; else say "$4 is not clear at 60 games: on to 100"; play $1 $2 $3 $4 1000 50 $5 $W; fi
}
# the wide pillars match stands still while the quick check, the real-clock games and the strength test run
m=$(pgrep -x matchgpu | head -1); kill -STOP $m; trap 'kill $g; kill -CONT $m 2> /dev/null' EXIT; sleep 2; say "wide pillars ($m) stands still"
between
# the newest search against itself, the same network: up to 8 lines go down as one, with the 1.5 times as many lines it does in the
# same time on this Mac (25 moves: 1,076 v 710, 1,138 v 765, 1,021 v 685 thousand), against one by one
P=matchnew
play pillars-21 pillars-new-plain pillars-new-plain s1.jsonl 1000 30 213000:2k0w2048n512f512t8h128 142000:2k0w2048n512f512
P=matchgpu; T=4
cp timed2.sh between/c-timed2.sh
between
kill -CONT $m; say "wide pillars goes on"
while pgrep -x matchgpu > /dev/null; do sleep 1; done
both pillars-21 pillars-wide-plain pillars-new-plain p3.jsonl $LESS
between
if clear p3.jsonl && won p3.jsonl; then both columns-21 columns-wide-plain columns-steps-plain c3.jsonl $LESS; between; else say "no wide columns match: wide pillars did not win"; fi
say "NETWORK MATCHES ENDED"
between
if [ -f stop ]; then say "stop file: no solver, no self-play"; exit 0; fi
bash $S/slot6.sh > $S/gpu-solver/slot6-m1max.txt 2>&1; say "SOLVER ENDED, code $?"
between
if [ -f stop ]; then say "stop file: no self-play"; exit 0; fi
cd $S/selfplay/run4; say "self-play starts"
QUICK=800 MEM=12 ./batchplay lessons arena-21 nets/arena-start.json lessons-arena4 8 256 12800 64000000 4 > lessons-arena4.log 2>&1; say "SELF-PLAY ENDED, code $?"

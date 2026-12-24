#!/bin/bash
# when the first open-map lesson file is full (500 games): the self-play is paused (its games are kept) and the fill ends its run;
# then 41538223f is tested on the quiet Mac: gpu, lost, two columns games (new columns network on v10's side), two pillars games;
# then the GPU solver 6901bec55 on 8 hard positions at 5 ticks; then the self-play and the fill go on
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
L=$S/selfplay/run/lessons-arena
until [ -s $L/g68001.az ]; do sleep 5; done
echo "$(date +%T) FIRST FILE FULL"
p=$(pgrep -x batchplay | head -1)
back() { if [ -n "$p" ]; then kill -CONT $p; p=; echo "$(date +%T) self-play goes on"; fi
  if ! pgrep -f '[.]/fill5[.]sh' > /dev/null; then rm -f $S/open-map/stop; cd $S/open-map; nohup ./fill5.sh 60 >> fill5.out 2>&1 & fi; }
trap back EXIT
touch $S/open-map/stop
if [ -n "$p" ]; then kill -STOP $p; echo "$(date +%T) self-play ($p) paused"; fi
while pgrep -f '[.]/fill5[.]sh' > /dev/null; do sleep 1; done
while ! grep -q '^exit' $S/live/build10.log; do sleep 1; done; tail -1 $S/live/build10.log
grep -q '^exit 0' $S/live/build10.log || { echo "BUILD FAILED"; exit 1; }
sleep 2; cd $S/live/fix-run
for a in gpu lost "games columns-21" "games pillars-21"; do sh gpu-search/v10-check.sh $S/live/src10 $a; echo "PART ENDED: $a"; done
cd $S/gpu-solver/s4/gpu-solver-src-4/set; mkdir -p runs
echo "== h, 5 ticks, lines 1 to 8: $(date +%T)"; ./hard.sh h 1 8 2>&1
echo "== HARD ENDED $(date +%T)"

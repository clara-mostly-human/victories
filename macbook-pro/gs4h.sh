#!/bin/bash
# the fourth GPU solver (6901bec55): built on the slow cores once the pillars games have ended; when the first open-map lesson
# file is full (500 games), the self-play is paused (its games are kept), 8 hard positions go to 5 ticks, and it goes on
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
L=$S/selfplay/run/lessons-arena
while pgrep -f '[.]/all4[.]sh' > /dev/null; do sleep 2; done
cd $S/gpu-solver/s4/gpu-solver-src-4/field-marshal || exit 1
taskpolicy -b nice -n 19 cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3 -j 2 > $S/gpu-solver/s4/build.log 2>&1
code=$?; echo "$(date +%T) build ended, code $code"; if [ $code -ne 0 ]; then tail -5 $S/gpu-solver/s4/build.log; exit 1; fi
until [ -s $L/g68001.az ]; do sleep 5; done
echo "$(date +%T) FIRST FILE FULL"
p=$(pgrep -x batchplay | head -1)
if [ -n "$p" ]; then kill -STOP $p; echo "$(date +%T) self-play ($p) paused"; fi
trap 'if [ -n "$p" ]; then kill -CONT $p; echo "$(date +%T) self-play goes on"; fi' EXIT
cd $S/gpu-solver/s4/gpu-solver-src-4/set; mkdir -p runs
echo "== h, 5 ticks, lines 1 to 8: $(date +%T)"; ./hard.sh h 1 8 --mill-qos 25 2>&1
echo "== HARD ENDED $(date +%T)"

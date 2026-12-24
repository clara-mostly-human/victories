#!/bin/bash
# after the 24 games: the line-picking kit alone on the Mac, then the newer solver on the 40 known positions; if every worth
# is the same the fill goes on with it, and the GPU solver takes its hard positions beside it
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
while pgrep -f 'sets[.]sh' > /dev/null; do sleep 2; done
echo "$(date +%T) games ended; line-picking kit"
while pgrep -x cargo > /dev/null; do sleep 2; done
cd $S/pick/x/pick-ways && { date; uptime; ./run.sh; date; uptime; } > $S/pick/pick-ways-m1max.txt 2>&1
echo "$(date +%T) kit ended; solver check"
if [ ! -x $S/target-73ca/release/grow3 ]; then echo "no solver built"; exit 1; fi
$S/open-map/check-73ca/run.sh; cat $S/open-map/check-73ca/result.txt
cd $S/open-map
if [ "$(grep -c ' different 0 ' check-73ca/result.txt)" = 2 ] && grep -q '^new: code 0' check-73ca/result.txt; then
  rm -f stop; echo 7 > threads
  nohup ./fill4.sh 100 > fill4.out 2>&1 &
  echo "$(date +%T) fill going on"
else echo "$(date +%T) the worths differ or it failed: no fill"; fi
cd $S && nohup ./gs2h.sh > gs2h.out 2>&1 &
echo "$(date +%T) hard positions on the GPU"

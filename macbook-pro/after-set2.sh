#!/bin/bash
# after the second set of games: no more sets; the line-picking kit alone on the Mac, then solver df8eab5c7 on the 40 known
# positions; if every worth is the same, the fill with ties starts, and the GPU solver takes its hard positions beside it
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
while kill -0 20827 2> /dev/null; do sleep 0.2; done
pkill -f 'sets[.]sh'; pkill -x arena
echo "$(date +%T) second set ended; line-picking kit"
while pgrep -x cargo > /dev/null; do sleep 2; done
cd $S/pick/x/pick-ways && { date; uptime; ./run.sh; date; uptime; } > $S/pick/pick-ways-m1max.txt 2>&1
echo "$(date +%T) kit ended; solver check"
if [ ! -x $S/target-df8e/release/grow3 ]; then echo "no solver built"; exit 1; fi
$S/open-map/check-df8e/run.sh; cat $S/open-map/check-df8e/result.txt
cd $S/open-map
if [ "$(grep -c ' different 0 ' check-df8e/result.txt)" = 2 ] && grep -q '^new: code 0' check-df8e/result.txt; then
  rm -f stop; echo 4 > threads
  pkill -f 'watch4[.]sh'; (cd $S; nohup ./watch5.sh > watch5.out 2>&1 &)
  nohup ./fill5.sh 60 > fill5.out 2>&1 &
  echo "$(date +%T) fill with ties started"
else echo "$(date +%T) the worths differ or it failed: no fill"; fi
cd $S; nohup ./gs2h.sh > gs2h.out 2>&1 &
echo "$(date +%T) hard positions on the GPU"

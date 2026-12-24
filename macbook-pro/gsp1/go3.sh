#!/bin/bash
# go3.sh: once set A's game is over: the third package over the old one, build and check, watched for memory
S=/Users/me/Projects/victris/scratch; cd $S/gsp1; . $S/env.sh
while pgrep -f 'src-2bf7/field-marshal/target/release/examples/play' > /dev/null; do sleep 1; done
swap() { sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }
cp -R $S/gsp3/gsp/. gsp/; cd gsp; echo "$(date +%T) build"
./run.sh build > build3.print 2>&1; cat build3.print; [ -x field-marshal/target/release/ownleak ] || { echo "$(date +%T) no build: over"; exit 1; }
rm -f out/leak-* out/check.log; w=$(swap); low=100; echo "$(date +%T) check begins, $w MB swapped out"
./m1max.sh check > check3.print 2>&1 & p=$!
while kill -0 $p 2>/dev/null; do
  f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'); [ $f -lt $low ] && low=$f
  [ $f -lt 20 ] || [ $(swap) -gt $((w+1024)) ] && { echo "$(date +%T) ENDED for the memory: $f% free, $(swap) MB swapped out"; all $p; }
  sleep 1
done
cat check3.print; ls -l out/leak-*.own | awk '{print $5,$9}'; cmp out/leak-a.own out/leak-b.own && echo "leak files the same"; echo "$(date +%T) go3 over; least free memory $low%, $(swap) MB swapped out"

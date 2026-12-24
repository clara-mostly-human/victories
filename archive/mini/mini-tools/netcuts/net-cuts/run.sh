#!/bin/bash
# run.sh NETS_FOLDER [short]: microseconds of the GPU for the network's layers, for different ways of cutting up the work.
# NETS_FOLDER holds columns-21.json and arena-21.json (512x256). About 4 minutes on an idle GPU, `short` 1 minute.
cd "$(dirname "$0")"; N=$1; P=./steps
one() { # MAP CUT, the release's way when CUT is "release"
  if [ "$2" = release ]; then L=$(GPUSEARCH_ALONE_FIRST=1 CUT_ONLY=1 GPUSEARCH_CUT= $P $N $1 2>>err.txt | tail -1); printf '%-44s%s\n' "$2" "${L:44}"
  else CUT_ONLY=1 GPUSEARCH_CUT=$2 $P $N $1 2>>err.txt | tail -1; fi; }
H=SUM_IS_HALF=1; B=TWO_R=4,TWO_C=2,THREE_R=2
echo "$(sysctl -n machdep.cpu.brand_string), $(date), load $(sysctl -n vm.loadavg)"
echo "a line: positions at once: microseconds of layer 1, 2, 3 and = all three; every way twice, the second time in the other order"
if [ "$2" = short ]; then ALL="release $H $H,$B FIXED=1,$H,$B"; BIG="release $H,$B"; MAPS=columns-21
else ALL="release HOT=64 $H HOT=32,$H HOT=96,$H SIMDS=4,$H SIMDS=16,$H TWO_R=4,THREE_R=2 $B TWO_C=8 TWO_R=2,TWO_C=4,THREE_R=4 FIXED=1 FIXED=1,$H,$B"; BIG="release $H $H,$B $H,TWO_R=2,TWO_C=4 $H,TWO_R=8,THREE_R=2 FIXED=1,$H,$B"; MAPS="columns-21 arena-21"; fi
turned() { local r=""; for c in $1; do r="$c $r"; done; echo "$r"; }
for m in $MAPS; do echo "== $m, network 512x256"; for c in $ALL; do one $m $c; done; echo "-- again"; for c in $(turned "$ALL"); do one $m $c; done; ALL="release $H $H,$B"; done
export DOUBLE=1
echo "== columns-21, network 1024x512"; for c in $BIG; do one columns-21 $c; done; echo "-- again"; for c in $(turned "$BIG"); do one columns-21 $c; done

#!/bin/bash
# run.sh NETS_FOLDER [short]: microseconds of the GPU for the network's layers, for different ways of cutting up the work.
# NETS_FOLDER holds columns-21.json and arena-21.json (512x256). About 3 minutes on an idle GPU, `short` a bit over 1 minute.
cd "$(dirname "$0")"; N=$1; P=./steps
one() { # MAP CUT; a CUT that starts with "alone" has the release's first layer, each view by itself
  local k=$2 e=; case $k in alone*) k=${k#alone}; k=${k#,}; e=1;; esac
  if [ -n "$e" ]; then L=$(GPUSEARCH_ALONE_FIRST=1 CUT_ONLY=1 GPUSEARCH_CUT=$k $P $N $1 2>>err.txt | tail -1); else L=$(CUT_ONLY=1 GPUSEARCH_CUT=$k $P $N $1 2>>err.txt | tail -1); fi
  printf '%-34s%s\n' "$2" "${L#*|}"; }
H=SIMDS=16,SUM_IS_HALF=1
echo "$(sysctl -n machdep.cpu.brand_string), $(date), load $(sysctl -n vm.loadavg)"
echo "a line: positions at once: microseconds of layer 1, 2, 3 and = all three; every way twice, the second time in the other order. alone = the release"
if [ "$2" = short ]; then ALL="alone alone,AT_ONCE=4 alone,TWO_K=4,THREE_K=4 $H $H,TWO_K=2,THREE_K=2"; BIG="alone $H,THREE_K=4"; MAPS=columns-21
else ALL="alone alone,AT_ONCE=2 alone,AT_ONCE=4 alone,AT_ONCE=8 alone,TWO_K=2,THREE_K=2 alone,TWO_K=4,THREE_K=4 alone,TWO_K=8 $H SIMDS=8,SUM_IS_HALF=1 SIMDS=16,SUM_IS_HALF=1,HOT=32"; BIG="alone alone,AT_ONCE=4 $H,TWO_K=2,THREE_K=2 $H,TWO_K=4,THREE_K=4"; MAPS="columns-21 arena-21"; fi
turned() { local r=""; for c in $1; do r="$c $r"; done; echo "$r"; }
for m in $MAPS; do echo "== $m, network 512x256"; for c in $ALL; do one $m $c; done; echo "-- again"; for c in $(turned "$ALL"); do one $m $c; done; ALL="alone alone,AT_ONCE=4 $H"; done
export DOUBLE=1
echo "== columns-21, network 1024x512"; for c in $BIG; do one columns-21 $c; done; echo "-- again"; for c in $(turned "$BIG"); do one columns-21 $c; done

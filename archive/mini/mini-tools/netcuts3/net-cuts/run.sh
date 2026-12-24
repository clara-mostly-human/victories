#!/bin/bash
# run.sh NETS_FOLDER [short]: what small batches cost the network's layers, for different ways of cutting up the work, and
# whole searches with the release's way and with the new one. About 3 minutes on an idle GPU, `short` 1.5 minutes.
# NETS_FOLDER holds arena-21.json, columns-21.json and pillars-21.json (512x256).
cd "$(dirname "$0")"; N=$1
one() { # MAP CUT; a CUT that starts with "alone" has the release's first layer, each view by itself
  local k=$2 e=; case $k in alone*) k=${k#alone}; k=${k#,}; e=1;; esac
  if [ -n "$e" ]; then L=$(GPUSEARCH_ALONE_FIRST=1 CUT_ONLY=1 GPUSEARCH_CUT=$k ./steps $N $1 2>>err.txt | tail -1); else L=$(CUT_ONLY=1 GPUSEARCH_CUT=$k ./steps $N $1 2>>err.txt | tail -1); fi
  printf '%-60s%s\n' "$2" "${L#*|}"; }
H=SIMDS=16,SUM_IS_HALF=1; F=FEW1=9999,FEW2=9999,FEW3=9999
export SIZES=1,16,32,64,128,256,512
echo "$(sysctl -n machdep.cpu.brand_string), $(date), load $(sysctl -n vm.loadavg)"
echo "a line: positions at once: microseconds of layer 1, 2, 3 and = all three; every way twice, the second time in the other order. alone = the release"
if [ "$2" = short ]; then ALL="alone $H,AT_ONCE=4,$F $H"; R=1; else ALL="alone $H $H,AT_ONCE=1,$F $H,AT_ONCE=4,$F $H,AT_ONCE=8,$F"; R=2; fi
turned() { local r=""; for c in $1; do r="$c $r"; done; echo "$r"; }
echo "== columns-21, network 512x256"; for c in $ALL; do one columns-21 $c; done; echo "-- again"; for c in $(turned "$ALL"); do one columns-21 $c; done
unset SIZES
echo "== whole searches, 3 batches out and 512 thousand boards kept: the release's way, and the new one with its switches at 64, 64 and 9999 new positions"
search() { ./speed $N 450 100 1200000 6 3n512 2>>err.txt | grep "moves of" | sed "s/^/$1: /"; }
for r in $(seq $R); do
  GPUSEARCH_ALONE_FIRST=1 GPUSEARCH_CUT= search release
  GPUSEARCH_CUT=$H,AT_ONCE=4,FEW1=64,FEW2=64,FEW3=9999 search new
  GPUSEARCH_CUT=$H,AT_ONCE=4,FEW1=64,FEW2=64,FEW3=9999 search new
  GPUSEARCH_ALONE_FIRST=1 GPUSEARCH_CUT= search release
done

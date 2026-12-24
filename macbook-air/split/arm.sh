#!/bin/zsh
# arm.sh OUT MS MOVES ROUNDS WAY SETTING..: whole searches with GPUSEARCH_AHEAD at each SETTING by turns, in the background; ends by itself
cd /Users/me/Projects/victris/split; O=$1 MS=$2 N=$3 R=$4 W=$5; shift 5; B=${BIN:-bin-speed-arm}
for r in $(seq $R); do for h in $@; do
  echo "== $h $(date +%T) load $(sysctl -n vm.loadavg)"
  GPUSEARCH_AHEAD=$h perl -e 'alarm shift; exec @ARGV' ${LONG:-90} ./$B /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 $MS 100 ${ROOM:-1200000} $N $W 2>&1 | grep -v "^gpu search: ended"
done; done > out/$O.txt 2>&1
echo done >> out/$O.txt

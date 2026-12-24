#!/bin/zsh
# late.sh OUT ROUNDS COPIES MOVES MS SETTING..: COPIES of bin-late at once, all with the same GPUSEARCH_AHEAD, the settings by turns
R=/Users/me/Projects/victris/split; cd $R; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; O=$1 K=$2 C=$3 M=$4 T=$5; shift 5
for r in $(seq $K); do for h in $@; do
  echo "== ahead $h round $r $(date +%T) load $(sysctl -n vm.loadavg)"
  for c in $(seq $C); do GPUSEARCH_AHEAD=$h perl -e 'alarm shift; exec @ARGV' 150 ./bin-late $N $T $M 400000 2 2048 h$h-$c > out/$O-$c.tmp 2>&1 & done; wait
  for c in $(seq $C); do cat out/$O-$c.tmp; done
done; done > out/$O.txt 2>&1; echo done >> out/$O.txt

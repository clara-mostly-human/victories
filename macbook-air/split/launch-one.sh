#!/bin/zsh
# launch-one.sh TAG MOVES: two searches at once with bin-late-at-34d1, results in out/launch-TAG-1.tmp and -2.tmp; writes out/launch-TAG.end when both are through
R=/Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; cd $R
/private/tmp/claude-502/s/540789133633/scratchpad/prio/prio > out/launch-$1-prio.tmp 2>&1
for c in 1 2; do perl -e 'alarm shift; exec @ARGV' 150 ./bin-late-at-34d1 $N 200 $2 400000 2 2048 $1 > out/launch-$1-$c.tmp 2>&1 & done; wait
date +%T > out/launch-$1.end

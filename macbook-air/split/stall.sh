#!/bin/zsh
# from 8:48: one slow tidy-up of 150 ms in the first match, with the rule as it is and with the change; then the kit
R=/Users/me/Projects/victris/split; S=/private/tmp/claude-502/s/540789133633/scratchpad; N=$S/kit4/x/gpu-search-kit4; cd $R
while [ $(date +%H%M) -lt 0848 ]; do sleep 1; done
for i in 1 2; do
OLD=1 STALL=150 LATE_ALL=1 GPUSEARCH_AHEAD=12 perl -e 'alarm 40; exec @ARGV' ./bin-late-stall $N 200 40 300000 2 2048 as-it-is > out/stall-old-$i.txt 2>&1
STALL=150 LATE_ALL=1 GPUSEARCH_AHEAD=12 perl -e 'alarm 40; exec @ARGV' ./bin-late-stall $N 200 40 300000 2 2048 changed > out/stall-new-$i.txt 2>&1
done
echo done > out/stall-done.txt
mkdir -p $R/out/several; SEVERAL_BUILT=1 SPEED=$R/bin-speed-31ec SEVERAL_LEAD=60 bash $S/several/run.sh $S/at-31ec/field-marshal $N $R/out/several 20 600000

#!/bin/zsh
# the kit for one to three searches at once, 10 moves a case, twice over, so that hand-overs 0 and 12 take turns
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split
for i in 1 2; do SEVERAL_BUILT=1 SPEED=$R/bin-speed-31ec SEVERAL_LEAD=35 bash $S/several/run.sh $S/at-31ec/field-marshal $S/kit4/x/gpu-search-kit4 $R/out/several-$i 10 600000; done

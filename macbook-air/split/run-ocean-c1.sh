#!/bin/zsh
# the whole-game tests on the GPU with the mend, without and with the Neural Engine
cd /Users/me/Projects/victris/split; until [ ! -e gpu-in-use ] && [ ! -e ../race/gpu-long-run ]; do sleep 1; done
echo "split thread (tests of the live search), about 90 s" > gpu-in-use
N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; A=$PWD/models/ane; X=$PWD/metal-check/ocean-c1; ls $A | head > out/ocean-c1.txt
cd /private/tmp/claude-502/s/540789133633/scratchpad/waves/c1/field-marshal/crates/gpusearch
O=/Users/me/Projects/victris/split/out
perl -e 'alarm 58; exec @ARGV' $X --test-threads 1 >> $O/ocean-c1.txt 2>&1
GPUSEARCH_NETS=$N GPUSEARCH_NINE=${NINE} perl -e 'alarm 58; exec @ARGV' $X --test-threads 1 the_tree_holds >> $O/ocean-c1.txt 2>&1
cd $O/..; mv gpu-in-use out/gpu-in-use.last; echo "done $(date +%T)" >> $O/ocean-c1.txt

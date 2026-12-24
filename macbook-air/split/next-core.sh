#!/bin/zsh
# next-core.sh: builds e9e3c2814 and runs the core alone, groups of 1, 4, 8, 16 and 32 lines, by turns
R=/Users/me/Projects/victris/split; cd $R; ./build-next.sh || exit 1; B=$R/bin-core-next
python3 -I turns.py $R/out/turns-2.txt - /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 ${1:-700} t1=$B:6:1 t4=$B:6:4:128 t8=$B:6:8:128 t16=$B:6:16:64 t32=$B:6:32:32; date

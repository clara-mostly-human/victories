#!/bin/zsh
# record.sh BIN FOLDER SETTINGS: records the answers for the core benchmark, map by map, again when the GPU was too busy
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
for i in {1..12}; do [ -e $2/arena-21 -a -e $2/columns-21 -a -e $2/pillars-21 ] && break; ./$1 $N $2 250000 3 $3 2>&1 | grep -v "a batch took"; done; echo RECORDED

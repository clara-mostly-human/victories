#!/bin/zsh
# then-9399.sh: when 9399109 is built: the core by turns (v0, 1, 8), then whole searches with 1 and 8 lines
R=/Users/me/Projects/victris/split; cd $R; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; B=$R/bin-core-9399
until [ -s bin-speed-9399 ]; do sleep 2; done; sleep 1
python3 -I turns.py $R/out/turns-3.txt - $N 700 0 t1=$B:6:1 t8=$B:6:8:128
python3 -I turns-sum.py out/turns-3.txt; date
ROOM=700000 LONG=200 BIN=bin-speed-9399 ./arm.sh next-4 450 10 3 2k0w2048n512,2k0w2048n512t8h128 0 12
python3 -I whole-sum.py out/next-4.txt; date

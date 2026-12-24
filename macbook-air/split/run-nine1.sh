#!/bin/zsh
# GPU alone and GPU with the Neural Engine, on the same positions by turns
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
export ANE=$PWD/models/ane GPUSEARCH_SPLITS=32
perl -e 'alarm 100; exec @ARGV' metal-check/wavespeed-n $N 450 50 1000000 4 w4096a2,n4096a2h2:8:16:16384,w8192a2,n8192a2h2:8:16:16384 > out/nine1.txt 2> out/nine1.err
echo "done $(date +%T)" >> out/nine1.txt

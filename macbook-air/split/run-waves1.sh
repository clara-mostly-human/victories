#!/bin/zsh
S=/private/tmp/claude-502/s/540789133633/scratchpad/waves; O=/Users/me/Projects/victris/split/out; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
perl -e 'alarm 200; exec @ARGV' /Users/me/Projects/victris/split/metal-check/wavespeed-3dad $N 450 100 1000000 8 today,w4096a2,w8192a2,w2048a3 > $O/waves-speed1.txt 2>&1
echo "done $(date +%T)" >> $O/waves-speed1.txt

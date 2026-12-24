#!/bin/zsh
# 04afea780 with a wave handed over in parts: GPU alone; early start; early start and the next wave after the leaves, after grow
cd /Users/me/Projects/victris/split; export TOOL=metal-check/wavespeed-l04; B=2:8:16:16384:0
for w in 4096 8192; do SECS=50 MOVES=3 ./run-hold.sh parts$w w${w}a2,n${w}a2h$B:0:1,n${w}a2h$B:-1:1,n${w}a2h$B:-3:1 0:0; done

#!/bin/zsh
# the core beside it, with the early start and without hold, on 04afea780
cd /Users/me/Projects/victris/split; export TOOL=metal-check/wavespeed-j04
SECS=50 MOVES=3 ./run-hold.sh core4 w4096a2,n4096a2h2:8:16:16384:0:0:1,n4096a2h2:8:16:16384:64:0:1,n4096a2h0:8:16:16384:64:0:1 0:0

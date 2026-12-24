#!/bin/zsh
# on 04afea780, each way with its own hold and start: GPU alone, as before, 200 us, 300 us, when the boards are written
cd /Users/me/Projects/victris/split
export TOOL=metal-check/wavespeed-j04; B=2:8:16:16384:0
SECS=55 MOVES=3 ./run-hold.sh ways4 w4096a2,n4096a2h$B:0:0,n4096a2h$B:200:1,n4096a2h$B:300:1,n4096a2h$B:-1:1 0:0
SECS=55 MOVES=3 ./run-hold.sh ways8 w8192a2,n8192a2h$B:0:0,n8192a2h$B:200:1,n8192a2h$B:300:1,n8192a2h$B:-1:1 0:0

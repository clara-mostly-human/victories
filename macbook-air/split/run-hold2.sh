#!/bin/zsh
# all pieces in order: the four variants at 4,096, then 8,192, then with the core
cd /Users/me/Projects/victris/split
./run-hold.sh first w4096a2,n4096a2h2:8:16:16384:0,n4096a2h2:8:8:16384:0 0:0 100:1 100:0 0:1
SECS=45 ./run-hold.sh wide w8192a2,n8192a2h2:8:16:16384:0,n8192a2h2:8:16:16384:64 100:1 0:0
SECS=45 ./run-hold.sh core w4096a2,n4096a2h2:8:16:16384:64,n4096a2h2:8:8:16384:64 100:1 60:1

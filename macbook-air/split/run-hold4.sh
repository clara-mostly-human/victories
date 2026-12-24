#!/bin/zsh
cd /Users/me/Projects/victris/split
while pgrep -f wavespeed-g199 > /dev/null; do sleep 0.5; done; grep -q "^split thread" gpu-in-use 2>/dev/null && mv gpu-in-use out/gpu-in-use.last
W=w4096a2,n4096a2h2:8:16:16384:0,n4096a2h2:8:12:16384:0
./run-hold.sh next $W 200:1 0:1 300:1 0:0 250:1
./run-hold.sh wide w8192a2,n8192a2h2:8:16:16384:0,n8192a2h2:8:16:16384:64 250:1

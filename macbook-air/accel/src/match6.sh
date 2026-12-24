#!/bin/zsh
# about equal thinking time in a live move: 512x256 read on the Neural Engine (455k lines/s) against 128x64 as today (611k)
cd /Users/me/Projects/victris/accel
AT_ONCE=12 bin/match6 match arena-21 data/w512x256.s1.json data/w128x64.s1.json 100 6 4000 5370

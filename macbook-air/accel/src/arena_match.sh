#!/bin/zsh
cd /Users/me/Projects/victris/accel
while pgrep -f "match7 match pillars-21" >/dev/null; do sleep 1; done
nice -n 15 bin/match7 match arena-21 data/arena.w512x256.s1.json scout/wide/arena-21.json 250 10 400 > out/m-arena.txt 2>&1

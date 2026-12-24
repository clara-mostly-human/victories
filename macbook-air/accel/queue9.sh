#!/bin/zsh
# speed first, then the match
cd /Users/me/Projects/victris/accel
export LOOSE=1
while pgrep -f "^/bin/zsh ./queue8.sh" >/dev/null; do sleep 0.5; done
./polite.sh match5 ./src/match2.sh d512x256.s1.json w128x64.s1.json 250 400

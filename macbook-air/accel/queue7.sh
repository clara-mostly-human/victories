#!/bin/zsh
# better games or a bigger network
cd /Users/me/Projects/victris/accel
export LOOSE=1
set -e
while pgrep -f "^/bin/zsh ./queue6.sh" >/dev/null; do sleep 1; done
./polite.sh gen3 ./src/gen3.sh
./polite.sh dump3 ./src/dump3.sh
./polite.sh d1s ./src/deep.sh 128 64 1
./polite.sh d1b ./src/deep.sh 512 256 1
./polite.sh match4 ./src/match2.sh d128x64.s1.json w128x64.s1.json 250 400
./polite.sh match5 ./src/match2.sh d512x256.s1.json w128x64.s1.json 250 400

#!/bin/zsh
cd /Users/me/Projects/victris/accel
LOOSE=1 ./polite.sh gen ./src/gen.sh 300
./polite.sh cpunet ./src/cpunet.sh

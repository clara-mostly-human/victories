#!/bin/zsh
cd /Users/me/Projects/victris/accel
until grep -q done out/units.state 2>/dev/null; do sleep 0.5; done
./polite.sh ane ./src/ane.sh
./polite.sh train ./src/train.sh
./polite.sh raw2 ./src/raw.sh

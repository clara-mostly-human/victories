#!/bin/zsh
cd /Users/me/Projects/victris/accel
until grep -q done out/cpunet.state 2>/dev/null; do sleep 0.5; done
./polite.sh units ./bin/units

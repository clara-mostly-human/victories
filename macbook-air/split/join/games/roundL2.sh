# roundL2.sh: the new rule against the real v12, on the two maps where the solver works, after the weighing
cd /Users/me/Projects/victris/split/join/games
while [[ $(grep -c ended mini-1.log 2>/dev/null) != 1 ]]; do sleep 1; done
mv stop stop.$(date +%H%M%S)
export GUIDE_ROUND=1
export MAPS="columns-21 pillars-21"
zsh two5.sh arena-q 511 518 L2:live12:live12t >> liveL2.log 2>&1

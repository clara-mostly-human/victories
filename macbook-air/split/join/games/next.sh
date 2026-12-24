# next.sh: a pair of whole games of the real program with the new rule (memory, late moves), then eight more seeds of L2
cd /Users/me/Projects/victris/split/join/games
MAP_FROM=1 zsh relcheck2.sh marshal-q live12t 71 2
export GUIDE_ROUND=1
export MAPS="columns-21 pillars-21"
zsh two5.sh arena-q 519 526 L2:live12:live12t >> liveL2.log 2>&1

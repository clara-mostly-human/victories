#!/bin/zsh
# a fifth of the size: 4,000 lines a tick, 21 under way (as 107 in 20,000), against 20,000 more a tick; NAME FIRST_GAME GAMES SETTINGS...
cd /Users/me/Projects/victris/split; O=out/kept/$1.txt; shift; F=$1; G=$2; shift 2
echo "SETS $@" > $O; ./bin-kept3 arena-21 nets/w128x64.s1.json $G 1 20000 $F "$@" >> $O 2>&1; echo rc $? >> $O

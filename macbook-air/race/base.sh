#!/bin/zsh
cd /Users/me/Projects/victris/race
for k in 2 3 4; do ./mill.sh n$k 3 --mills $k --mill-qos 9; done

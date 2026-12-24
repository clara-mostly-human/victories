#!/bin/zsh
# base2.sh TAG: the GPU's solver fed by 1, 2, 3 and 4 slow cores
cd /Users/me/Projects/victris/race
for k in 4 3 2 1; do ./mill.sh $1$k 3 --mills $k --mill-qos 9; done

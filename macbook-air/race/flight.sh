#!/bin/zsh
# flight.sh: more positions in flight on one slow core
cd /Users/me/Projects/victris/race
for k in 8 32; do STEP=10 ./mill.sh f$k 3 --mills 1 --mill-qos 9 --mill-solves $k --mill-nodes $((k * 750)); done

#!/bin/bash
# after tests3.sh: the same number of new lines a move for both, however long they take
cd /Users/me/Projects/victris/scratch/play
while pgrep -f tests3.sh > /dev/null; do sleep 2; done
for m in columns-21 pillars-21; do [ -e stop ] && exit; echo "== $m 250000 lines each, w8192k2 v today's" >> tests3.txt; PLAY_SAY=0.3 ./play-13 $m ../live/nets/$m.json 1 1 150 w8192k2@250000l 2t8h128w2048n512@250000l >> tests3.txt 2>> tests3.log; done

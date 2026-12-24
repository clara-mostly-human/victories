#!/bin/bash
# go.sh: after the 30 games of bc8f2f163: today's search with 150, 300 and 600 ms on the 120 columns positions of the last grade, nothing else on the GPU or the fast cores
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade8; . $S/env.sh; export NETS=$S/live/nets GRADE_ROOM=2000000,1200000 WAYS="2k0t8h128w2048n512@150 2k0t8h128w2048n512@300 2k0t8h128w2048n512@600"
while ! grep -q done $S/play/joint7/go.log 2>/dev/null; do sleep 2; done
$S/seven/queue/yield.sh > yield.log 2>&1; sleep 5; echo "$(date +%T) begin" >> go.log
sh grade.sh $S/src-bc8f grade columns-21 5000 120 > grade.out 2>&1
echo "$(date +%T) $(grep -c '^POSITION' grade-columns-21.txt) positions, $(grep -c LOST grade-columns-21.txt) lost" >> go.log
$S/seven/queue/more.sh 5; echo "$(date +%T) done" >> go.log

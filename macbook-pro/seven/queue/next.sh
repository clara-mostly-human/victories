#!/bin/bash
# next.sh: files 34 to 40 in their order, after first.sh 28 29 30 has given the others back
cd /Users/me/Projects/victris/scratch/seven/queue
taken() { for i in "$@"; do grep '^# ' list/m1max-queue-$i.q; done | sed 's/^# //' | while read m; do [ -d claims/$m ] || echo $m; done | wc -l; }
while ! grep -q 'files 28 29 30 taken' first.log; do sleep 3; done
python3 -I cut.py list/m1max-queue-37.q list/m1max-queue-38.q list/m1max-queue-39.q list/m1max-queue-40.q   # (their names come after those of 34 and 35)
while [ $(taken 34 35) -gt 0 ]; do sleep 3; done
python3 -I cut.py list/m1max-queue-36.q   # (and these before 37 to 40)
echo "$(date +%T) all files in" >> first.log

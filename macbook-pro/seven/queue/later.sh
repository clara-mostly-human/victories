#!/bin/bash
# later.sh N: puts the jobs of list/m1max-queue-N.q behind all files that are waiting (into later/N, and N into stages.next, which stages3.sh goes through)
cd /Users/me/Projects/victris/scratch/seven/queue; mkdir -p later/$1 later/tmp
for j in $(grep '^# ' list/m1max-queue-$1.q | cut -c3-); do for d in in later/*; do [ -e $d/$j.q ] && { echo "$j is here already ($d)"; exit 1; }; done; done
INTO=later/$1 python3 -I cut.py list/m1max-queue-$1.q || exit 1
echo $1 >> stages.next; ls later/$1 | wc -l

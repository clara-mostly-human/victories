#!/bin/bash
# more.sh N: N workers on the fast cores at the lowest priority
cd /Users/me/Projects/victris/scratch/seven/queue
for i in $(seq 1 $1); do nohup ./work2.sh fast > /dev/null 2>&1 & done

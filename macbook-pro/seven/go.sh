#!/bin/bash
# go.sh: starts the 7-tick solving, or goes on with it (it skips what is done). pause.sh ends it for a timing.
S=/Users/me/Projects/victris/scratch/seven; cd $S/kit/kit8; rm -f jobs/stop
pgrep -f '[.]/fill[.]sh 0 1' > /dev/null && { echo "is running already"; exit 1; }
# (a job that was cut off by a pause is claimed for 25 minutes: free again those without an answer)
for c in jobs/claims/*; do [ -e "$c" ] && [ ! -s "out/${c##*/}" ] && rm "$c"; done
CORES=$(cat $S/cores) JOBS=$PWD/jobs OUT=$PWD/out nohup ./fill.sh 0 1 >> fill.log 2>&1 &
pgrep -f '[.]/guard7[.]sh' > /dev/null || { cd $S; nohup caffeinate -is ./guard7.sh > /dev/null 2>&1 & }

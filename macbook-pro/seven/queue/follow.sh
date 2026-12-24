#!/bin/bash
# follow.sh PID:fast|slow ...: as each old worker ends, a new one that looks for new jobs
for x in "$@"; do ( while kill -0 ${x%:*} 2>/dev/null; do sleep 3; done; exec /Users/me/Projects/victris/scratch/seven/queue/work2.sh ${x#*:} ) & done; wait

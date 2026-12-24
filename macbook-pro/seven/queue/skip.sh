#!/bin/bash
# skip.sh NAME..: jobs that somebody else does now leave the queue, unless one here has them already
cd /Users/me/Projects/victris/scratch/seven/queue; k=0
for n in "$@"; do if mkdir claims/$n 2>/dev/null; then mv in/$n.q aside/ && k=$((k+1)); else echo "taken or done here already: $n"; fi; done
echo "$k skipped, $(ls in | grep -c setfr) frost jobs left in all, $(ls out | grep -c setfr) of them done"

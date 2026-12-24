#!/bin/bash
# waves-01: the steps of a wave and the lines in 450 ms, beside today's search on the same positions, by turns
cd /Users/me/Projects/victris/scratch/waves; T=/Users/me/Projects/victris/repo/field-marshal/target/release/examples; N=../live/nets
echo "M1 Max, 24 GPU cores by system_profiler below; big 512x256 networks; commit $(git -C /Users/me/Projects/victris/repo/field-marshal rev-parse --short HEAD) plus the mended add_kid; $(date)"
system_profiler SPDisplaysDataType | grep -i 'total number of cores'
echo; echo "== the search in waves"; $T/waves $N 450 100 30 || echo "waves exit $?"
echo; echo "== today's search, room for 1.2 million positions, as it plays"; GPUSEARCH_BUSY=1 $T/speed $N 450 100 1200000 30 2t8h128w2048n512
echo; echo "== the search in waves again, the two widths in question"; WAVES_ONLY=moves $T/waves $N 450 100 30 2048,4096 || echo "waves exit $?"
echo; echo "== today's search, room for 4 million positions"; $T/speed $N 450 100 4000000 30 2t8h128w2048n512
uptime

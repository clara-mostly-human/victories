#!/bin/bash
# waves-08: "12:35 PM" of HANDOVER.md: one core's boards, then the GPU alone, with the core, with the Neural Engine, with both; patch 04
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets; A=../live/ane-air
M=$A/arena-21.whole.v512.mlmodelc,$A/columns-21.whole.v512.mlmodelc,$A/pillars-21.whole.v512.mlmodelc
echo "M1 Max, big 512x256 networks, room for 4 million positions, two hand-overs out; $(date)"
echo; echo "== one core"; bin/corenet || echo "exit $?"
export WAVES_ONLY=moves
for s in 1 2; do export WAVES_SET=several=$s
  echo; echo "== GPU alone, several=$s"; bin/waves-04 $N 450 100 10 4096,8192 || echo "exit $?"
  echo; echo "== with the core, several=$s"; GPUSEARCH_NINE=core bin/waves-04 $N 450 100 10 4096,8192 || echo "exit $?"
  echo; echo "== with the Neural Engine, several=$s"; GPUSEARCH_NINE=$M GPUSEARCH_NINE_HOW=2:8:16:16384:0 bin/waves-04 $N 450 100 10 4096,8192 || echo "exit $?"
  echo; echo "== all three, several=$s"; GPUSEARCH_NINE=$M GPUSEARCH_NINE_HOW=2:8:16:16384:64 bin/waves-04 $N 450 100 10 4096,8192 || echo "exit $?"
done
uptime

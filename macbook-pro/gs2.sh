#!/bin/bash
# the second GPU solver on the 108 positions to 4 ticks, with one feeding thread and then with two; at most 15 minutes each. The self-play pauses meanwhile.
S=/Users/me/Projects/victris/scratch
cd $S/gpu-solver/s2/gpu-solver-src-2/set
go_on() { pkill -CONT -x batchplay; echo "$(date '+%F %T') self-play goes on" >> $S/kit.state; }
trap go_on EXIT
echo "$(date '+%F %T') self-play paused for the second GPU solver" >> $S/kit.state
pkill -STOP -x batchplay; sleep 2
lim() { perl -e 'alarm shift; exec @ARGV' "$@"; }
echo "== four, 1 feeding thread, 16 at once: $(date +%T)"; ./run.sh four 2>&1
echo "== four-b, --mill-solves 32 --mills 2: $(date +%T)"; ./run.sh four-b --mill-solves 32 --mills 2 2>&1
echo "== ended $(date +%T)"

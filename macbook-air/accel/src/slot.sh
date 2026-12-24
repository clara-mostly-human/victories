#!/bin/zsh
# slot.sh SECONDS COMMAND...: takes the Air's GPU for about SECONDS: waits until neither race/gpu-long-run (the GPU solver's) nor split/gpu-in-use (shared) is there,
# puts the time it expects to end into split/gpu-in-use, runs COMMAND and takes the file away again
V=/Users/me/Projects/victris; n=$1; shift; setopt noclobber
while true; do
  while [ -e $V/race/gpu-long-run ] || [ -e $V/split/gpu-in-use ]; do sleep 1; done
  { echo "accel until about $(date -v+${n}S +%T)" > $V/split/gpu-in-use } 2>/dev/null && break
done
trap 'rm -f $V/split/gpu-in-use' EXIT INT TERM
$@
# (to stop a job: kill the PID of slot.sh's whole group, `kill -- -PGID`; killing only the solver lets a chain of commands go on to the next one with no note)

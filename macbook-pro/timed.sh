#!/bin/bash
# timed.sh LOG CMD...: ends the 7-tick solving, runs CMD alone (stopped under 20% free memory), then goes on with the solving
S=/Users/me/Projects/victris/scratch; log=$1; shift
$S/seven/pause.sh > /dev/null; sleep 2
"$@" > $log 2>&1 & p=$!
while kill -0 $p 2>/dev/null; do
  sleep 2; free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}')
  if [ "${free:-100}" -lt 20 ]; then echo "stopped: $free% free memory" >> $log; kill $p; fi
done
wait $p; echo "exit $?" >> $log
[ -e $S/seven/hold ] || $S/seven/go.sh > /dev/null

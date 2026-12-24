#!/bin/sh
V=/Volumes/Projects/victris/data/az/race-2313/v6
while [ ! -e $V/all.done ]; do sleep 5; done
mkdir -p $V/c-entries1500k; mv $V/c.* $V/c-entries1500k/ 2>/dev/null
ENT=750000 $V/race2.sh c /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-1a4e046a4 8 --gpu 1 --gpu-backlog 1000000000000
echo done > $V/after.done

#!/bin/sh
V=/Volumes/Projects/victris/data/az/race-2313/v6
$V/race.sh a /Volumes/Projects/victris/data/az/scratch-exact/grow3-bin/grow3-1a4e046a4 4
$V/race.sh b /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-1a4e046a4 4 --gpu 1 --gpu-backlog 1000000000000
$V/race.sh c /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-1a4e046a4 8 --gpu 1 --gpu-backlog 1000000000000 --entries 750000
echo done > $V/all.done

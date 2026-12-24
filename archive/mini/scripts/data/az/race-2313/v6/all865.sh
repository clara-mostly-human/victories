#!/bin/sh
V=/Volumes/Projects/victris/data/az/race-2313/v6
$V/race2.sh p865 /Volumes/Projects/victris/data/az/scratch-exact/grow3-bin/grow3-865056079 4
$V/race2.sh g865 /Volumes/Projects/victris/data/gpu-bin/grow3-gpu-865056079 4 --gpu 1
echo done > $V/all865.done

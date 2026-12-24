#!/bin/bash
# waves of 8,192 on columns and arena, where one run in two broke before add_kid was mended: ten times over
cd /Users/me/Projects/victris/scratch/waves
for i in 1 2 3 4 5; do echo "run $i $(date +%T)"; WAVES_ONLY=moves /Users/me/Projects/victris/repo/field-marshal/target/release/examples/waves ../live/nets 450 100 30 8192 4000000 columns-21,arena-21 || exit 1; done

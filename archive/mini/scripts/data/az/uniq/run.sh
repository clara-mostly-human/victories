#!/bin/sh
cd /Volumes/Projects/victris/data/az/uniq
for m in arena-21 columns-21 pillars-21; do
  echo "$m $(date -u +%H:%M:%SZ)" >> run.log
  taskpolicy -b nice -n 15 ./uniq $m.txt 3 $m 2> $m.err >> run.log
done
python3 merge.py >> run.log
echo "done $(date -u +%H:%M:%SZ)" >> run.log

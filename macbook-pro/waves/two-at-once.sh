#!/bin/bash
# two-at-once-check.sh from the shared folder, with the programs that are built already (audit-17, waves-17: 47c1ed19d with my play.rs)
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets
{ date
for m in columns pillars; do BOTH=1 ./bin/audit-17 $m-21 $N/$m-21.json 1 60 150ms w2048k1 400 | tail -4; done
for ms in 150 450; do for set in both=0,several=2 both=1,several=1 both=1,several=2 both=0,several=2; do
  echo "== $ms ms, $set"; WAVES_ONLY=moves WAVES_SET=$set ./bin/waves-17 $N $ms 100 6 1024,2048,4096 3000000 columns-21,arena-21
done; done
date; } > two-at-once.txt 2>&1

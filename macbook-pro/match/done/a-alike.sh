#!/bin/bash
# equal lines (142,000), the same positions: how often does the newest search in groups of up to 8 play another turn than one by one; and one by one against itself, for the chance part
cd /Users/me/Projects/victris/scratch/match; B=142000:2k0w2048n512f512
{ echo "939910931 with matchgpu.rs, pillars-new-plain, start 3000, 4 threads, $(date)"
  for w in f512 f512t8h128 f512t32h32; do echo "== 2k0w2048n512$w against 2k0w2048n512f512"; rm -f alike.jsonl; ALIKE=1 STOP_AFTER=100 ./matchnew pillars-21 nets/pillars-new-plain.json nets/pillars-new-plain.json 3000 30 4 $B 142000:2k0w2048n512$w alike.jsonl 2>&1 | grep -v 'a batch took\|ready after'; done; } > alike-939910931-m1max.txt 2>&1

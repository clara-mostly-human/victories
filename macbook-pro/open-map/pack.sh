#!/bin/bash
# packs the answers of lines 1 to 900 (files of 60 lines) for the shared folder and counts them
cd /Users/me/Projects/victris/scratch/open-map/ties
n=0; for g in costly5-0[0-8]*.jsonl.gz; do k=$(gunzip -c "$g" | wc -l); n=$((n + k)); done; echo "$n answers in $(ls costly5-0[0-8]*.jsonl.gz | wc -l) files"
rm -f ../up/open-map-ties-0001-0900.zip; zip -q -0 ../up/open-map-ties-0001-0900.zip costly5-0[0-8]*.jsonl.gz; ls -la ../up

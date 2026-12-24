#!/bin/bash
# the saved inside answers that were not sent yet, packed as stores of their own of at most 900,000 records: sent/m1max-inside-HHMM[-a..].store.log.gz
cd /Users/me/Projects/victris/scratch/seven/shotless; T=$(date +%H%M)
for i in 1 2 3; do nice ./newpart sent/m1max-inside-$T.store.log sent/keys fast/m1max-fast.store.* slow/m1max-slow.store.* && break; sleep 3; done || exit 1
mv sent/keys.new sent/keys; nice gzip -f sent/m1max-inside-$T.store.log
if [ $(stat -f %z sent/m1max-inside-$T.store.log.gz) -gt 18000000 ]; then nice python3 -I split.py sent/m1max-inside-$T.store.log.gz && mv sent/m1max-inside-$T.store.log.gz sent/whole-$T.gz; fi
ls -la sent/m1max-inside-$T*.gz | awk '{print $5, $9}'

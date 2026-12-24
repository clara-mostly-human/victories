#!/bin/bash
# go.sh: when the full grade of 2603c1aaa is through: build bc8f2f163, then look.sh on both maps, nothing else on the GPU or the fast cores
S=/Users/me/Projects/victris/scratch; cd $S/waves/look1; . $S/env.sh; export NETS=$S/live/nets
while ! grep -q done ../grade7/full.log 2>/dev/null; do sleep 1; done
[ -d $S/src-bc8f/field-marshal/target ] || mv $S/src-2603/field-marshal/target $S/src-bc8f/field-marshal/target
sh look.sh $S/src-bc8f build > build.log 2>&1; echo "$(date +%T) built: $?" >> look.log
for m in columns-21 pillars-21; do echo "bc8f2f163, M1 Max" >> look-$m.txt; sh look.sh $S/src-bc8f look $m > look-$m.out 2>&1; echo "$(date +%T) $m $(grep -c '^LOOK' look-$m.txt) judged, $(grep -c 'no answer\|LOST' look-$m.txt) silent" >> look.log; done
echo "$(date +%T) done" >> look.log

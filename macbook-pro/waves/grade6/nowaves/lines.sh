#!/bin/bash
# lines.sh: as ../lines.sh, with a third way whose waves are never called (u9999, in this Mac's copy of 6bdbe320f only)
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade6/nowaves; . $S/env.sh; export NETS=$S/live/nets LONG=0 GRADE_EVERY=20 WAYS="2k0t8h128w2048n512@150 j16384t8u9999@150 j16384t8@150"
for m in columns-21 pillars-21; do echo "6bdbe320f with a trial setting u9999: waves never called, M1 Max" >> grade-$m.txt; sh grade.sh $S/src-6bdb grade $m 2000 120 > lines-$m.out 2>&1; echo "$(date +%T) $m $?" >> lines.log; done; echo "$(date +%T) done" >> lines.log

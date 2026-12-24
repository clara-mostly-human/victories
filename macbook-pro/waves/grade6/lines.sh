#!/bin/bash
# lines.sh: the lines of three ways at every 20th position (2,000 and on), columns and pillars; nothing else on the GPU, two solvers on the slow cores as at the last grade
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade6; . $S/env.sh; export NETS=$S/live/nets LONG=0 GRADE_EVERY=20 WAYS="2k0t8h128w2048n512@150 j16384t8@150 j16384t8u0@150"
for m in columns-21 pillars-21; do echo "6bdbe320f, M1 Max" >> grade-$m.txt; sh grade.sh $S/src-6bdb grade $m 2000 120 > lines-$m.out 2>&1; echo "$(date +%T) $m $?" >> lines.log; done; echo "$(date +%T) done" >> lines.log

#!/bin/bash
# lines.sh: the lines of four ways at every 20th position (2,000 and on), columns and pillars; nothing else on the GPU, two solvers on the slow cores as at the grades before
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade7; . $S/env.sh; export NETS=$S/live/nets LONG=0 GRADE_EVERY=20 WAYS="2k0t8h128w2048n512@150 j16384t8@150 j16384t8K0@150 j16384t8u9999@150"
for m in columns-21 pillars-21; do echo "2603c1aaa, M1 Max" >> grade-$m.txt; sh grade.sh $S/src-2603 grade $m 2000 120 > lines-$m.out 2>&1; echo "$(date +%T) $m $?" >> lines.log; done; echo "$(date +%T) done" >> lines.log

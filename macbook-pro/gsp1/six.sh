#!/bin/bash
# six.sh: gsp5 -> gsp6: stop, unpack, build, check; starts gsp6 when all of the check is right, else gsp5 again
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/gsp1/gsp; say() { echo "$(date +%T) $*"; }
say stop; ./run.sh stop | tail -2; cp -R $S/gsp6/gsp/. ./; say build; ./run.sh build; rm -f out/leak-* out/check.log
say check; ./m1max.sh check > check6.print 2>&1; cat check6.print
if [ $(grep -c 'test result: ok' out/check.log) -ge 3 ] && ! grep -q 'FAILED\|panicked\|^error' out/check.log && grep -q '3 passed; 0 failed' out/check.log && cmp out/leak-a.own out/leak-b.own && [ -s out/leak-a.own ]; then say "all right: gsp6 starts"
else say "NOT right: back to gsp5"; tail -15 out/check.log; cp -R $S/gsp5/gsp/. ./; rm -f root/pillars-21/dodge_into; ./run.sh build; fi
cat root/pillars-21/steady.txt; ls root/pillars-21 | tr '\n' ' '; ./run.sh; (nohup ../mem.sh >> ../mem.log 2>&1 &); sleep 70; grep -v '^forest' run/game.log | cut -c1-200 | head -4; grep '^forest' run/game.log | cut -c1-330; tail -2 run/log; say "six.sh over"

#!/bin/zsh
# bw.sh NAME: builds and puts it to race/bin/fed/NAME
S=/private/tmp/claude-502/s/621602841417/scratchpad; rm -f $S/b.out; (sh $S/b2t.sh $S/b.out > /dev/null 2>&1 &)
for i in $(seq 1 300); do sleep 1; grep -q EXIT $S/b.out 2>/dev/null && break; done
grep -n "^error" -A8 $S/b.out | head -60; tail -1 $S/b.out
grep -q "EXIT 0" $S/b.out && cp ~/Projects/victris/race/bin/fed/grow3-trio ~/Projects/victris/race/bin/fed/$1 || { echo NOT BUILT; exit 1; }

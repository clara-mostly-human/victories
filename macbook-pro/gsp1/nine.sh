#!/bin/bash
# nine.sh: gsp6 -> gsp9 (built beforehand in scratch/gsp9): stop, lay the files and the two programs over, start, own watch beside; says how the first two minutes go
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/gsp1/gsp; say() { echo "$(date +%T) $*"; }
say stop; ./run.sh stop | tail -2
(cd $S/gsp9; tar cf - --exclude ./field-marshal/target --exclude ./run --exclude ./out --exclude ./in run.sh m1max.sh root field-marshal) | tar xf -
for b in ownplay ownleak; do cp $S/gsp9/field-marshal/target/release/$b field-marshal/target/release/$b.new && mv field-marshal/target/release/$b.new field-marshal/target/release/$b; done
for f in lines steady odds habit mix sum_aims; do echo "$f $(cat root/pillars-21/$f.txt)"; done; ls root/pillars-21 | tr '\n' ' '; echo
../netin.sh n0217 1798060088673-i8bpo2 | head -1; STORE=3 LIMIT=7 ./run.sh; (nohup ../mem.sh >> ../mem.log 2>&1 &); sleep 125
grep -v '^forest' run/game.log | cut -c1-220 | head -8; grep '^forest' run/game.log | cut -c1-420; tail -3 run/log; say "nine.sh over"

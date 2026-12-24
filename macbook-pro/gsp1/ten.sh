#!/bin/bash
# ten.sh: gsp6 -> gsp10. Builds in scratch/gsp10 while the training goes on; stops it; the check there on the free GPU; when all of it is right, lays the files and programs over gsp1/gsp, network 216 in, starts;
# when the check is not right, gsp6 goes on as it was. The solver is away during the check.
S=/Users/me/Projects/victris/scratch; . $S/env.sh; Q=$S/seven/queue; G=$S/gsp1/gsp; N=$S/gsp10; say() { echo "$(date +%T) $*"; }
net=/Users/me/.claude/projects/-Users-me-Projects-victris/cab1b27d-3c4b-4e07-bba3-bf3d1d228afc/tool-results/mcp-hearthbot-blob-1798060353958-1k3a6d.json
cd $N; say build; nice -n 10 ./run.sh build; [ -x field-marshal/target/release/ownplay ] && [ -x field-marshal/target/release/ownleak ] || { say "NOT built"; exit 1; }
(cd $Q; echo 0 > most; ./yield-some.sh 9); cd $G; say stop; ./run.sh stop | tail -2
cd $N; say check; ./m1max.sh check > check10.print 2>&1; cat check10.print; say "check over, $(memory_pressure -Q | sed -n 's/.*percentage: //p') free"; cd $G
(cd $N; ./m1max.sh steps > steps10.print 2>&1; echo "exit $?" >> steps10.print; tail -4 steps10.print | cut -c1-700); say "steps over"
if [ $(grep -c 'test result: ok' $N/out/check.log) -ge 3 ] && ! grep -q 'FAILED\|panicked\|^error' $N/out/check.log && grep -q 'tables' $N/out/check.log && cmp $N/out/leak-a.own $N/out/leak-b.own && [ -s $N/out/leak-a.own ]; then
  say "all right: gsp10 takes over"; (cd $N; tar cf - --exclude ./field-marshal/target run.sh m1max.sh root field-marshal) | tar xf -
  for b in ownplay ownleak; do cp $N/field-marshal/target/release/$b field-marshal/target/release/$b.new && mv field-marshal/target/release/$b.new field-marshal/target/release/$b; done
  python3 -I -c 'import json,sys; json.load(open(sys.argv[1]))' $net && cp $net in/pillars-21-n0216.json
else say "NOT right: gsp6 goes on"; tail -15 $N/out/check.log; fi
for f in lines steady odds habit mix sum_aims; do echo -n "$f $(cat root/pillars-21/$f.txt); "; done; ls root/pillars-21 | tr '\n' ' '; echo
./run.sh; (nohup ../mem.sh >> ../mem.log 2>&1 &); sleep 5; (cd $Q; echo 1 > most; ./more.sh 1); sleep 60
grep -v '^forest' run/game.log | cut -c1-220 | head -8; grep '^forest' run/game.log | cut -c1-420; tail -4 run/log; say "ten.sh over"

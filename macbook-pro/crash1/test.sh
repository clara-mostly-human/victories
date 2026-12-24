#!/bin/bash
# test.sh: every third move of the waves' store is not waited for, as if the GPU had fallen silent (SILENT=3, built in src-2bf7t), first with the recovery of 2bf7fa91f (OLD=1), then with the
# mend: what the joint search counts in the move after it. 75 s each at most
S=/Users/me/Projects/victris/scratch; cd $S/crash1; export PLAY_TURNS=1 PLAY_ROOM=2000000,1200000 SILENT=3
for w in old new; do
  [ $w = old ] && export OLD=1 || unset OLD
  $S/src-2bf7t/field-marshal/target/release/examples/play pillars-21 $S/live/nets-c220-p140/pillars-21.json 2 7900 75 j16384t8 2k1w2048n512 > $w.out 2>&1 & p=$!
  for i in $(seq 1 75); do kill -0 $p 2>/dev/null || break; sleep 1; done; kill $p 2>/dev/null; wait $p 2>/dev/null
done
python3 -I tell.py old.out new.out

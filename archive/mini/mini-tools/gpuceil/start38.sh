#!/bin/sh
# after the build: run q38 in gaps, then gather the output in one file
S=/private/tmp/claude-501/s/780094771699/scratchpad
until grep -q "^exit" $S/waves-kit2/build.log; do sleep 5; done
grep -q "^exit 0" $S/waves-kit2/build.log || { echo "build failed"; exit 1; }
cd $S/gpuceil && python3 -I gaps10.py q38.json >> gaps9.log 2>&1
O=$S/waves-kit2/mini-check-2.txt; echo "aacb6a9ce on the live mini, in gaps with both GPU bots idle; nets big-gpu-v11d; holds in two parts of 25 moves" > $O
for f in y-holds-1 y-holds-2; do echo "== $f"; cat $f.txt; done >> $O
for f in $(ls y-[12]-*.txt | grep -v cut); do echo "== $f"; cat $f; done >> $O
date -u +%T; ls y-*.txt | grep -vc cut; grep "stopping, left" gaps9.log | tail -1

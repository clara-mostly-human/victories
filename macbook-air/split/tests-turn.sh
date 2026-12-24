#!/bin/zsh
# tests-turn.sh OUT TEST..: the crate's test programs one after another (built before); 100 s each at most
R=/Users/me/Projects/victris/split; O=$R/out/$1; shift; mkdir -p $O; cd $R/gpu-new/repo/field-marshal/crates/gpusearch
for t in $@; do b=$(ls -t $R/target-repo-quick/release/build/victris-gpusearch/*/out/$t-* | grep -v "\.d$" | head -1); echo "$t: $(perl -e 'alarm 100; exec @ARGV' $b --nocapture --test-threads 1 > $O/$t.txt 2>&1; echo exit $?; grep -E 'test result|panicked|values off|MB|pause|after|differ|nothing to check' $O/$t.txt | cut -c1-230 | sed 's/^/   /')"; done > $O/all.txt 2>&1; echo done >> $O/all.txt

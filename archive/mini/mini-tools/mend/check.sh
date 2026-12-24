#!/bin/sh
# the mended program: values of both scouts' networks on the GPU, then its moves of 450 ms by turns with the running release's
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets; M=/Volumes/Projects/victris-mend/field-marshal; O=/Volumes/Projects/victris-waves/field-marshal
T=$M/$(grep -o "target/release/deps/metal-[0-9a-f]*" $S/mend/ex.log | tail -1); cd $M/crates/gpusearch
for n in isolation-c220-p200 isolation-c220-p140-mix; do python3 -I $S/quiet2.py; date -u +"%T values $n"; GPUSEARCH_NETS=$N/$n $T --nocapture 2>&1 | grep "values off\|test result\|panicked"; done
for i in 1 2 3; do for w in O M; do eval "X=\$$w"; python3 -I $S/quiet2.py >/dev/null; echo "$w $i $(date -u +%T)"; $X/target/release/examples/speed $N/isolation-c220-p200 450 100 800000 8 2k1w2048n512 2>&1 | grep "new lines a move" | sed 's/tree kept.*latest/latest/' | cut -c1-230; done; done
date -u +"%T done"

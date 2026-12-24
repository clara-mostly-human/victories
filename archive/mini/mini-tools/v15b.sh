#!/bin/sh
# quarter-master v15 (open map network 80 on the Neural Engine), checks only: values with v14's program, then two offline games on the open map, after spy-master v19's games and the check of main
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; P=$V/fleet/playbooks; K=$V/data/scout-nets/isolation-c220-p200-a80-ane; N=quarter-master.v15; G=$S/mend/$N-game.log
while pgrep -f "scratchpad/v14c.sh|scratchpad/v19b.sh|scratchpad/main-check.sh" >/dev/null; do sleep 10; done; sleep 30
R=$(grep "^release r" $S/release-v14c.log | awk '{print $2}'); [ -n "$R" ] || { echo "no release of v14"; exit 1; }
cd /Volumes/Projects/victris-ocean/field-marshal/crates/gpusearch; T=$(ls -t ../../target/release/deps/metal-* | grep -v "\.d$" | head -1); python3 -I $S/quiet2.py
GPUSEARCH_NETS=$K GPUSEARCH_MODELS=$K $T --nocapture 2>&1 | grep "side by side\|Neural Engine\|values off\|panicked\|test result" | cut -c1-240
python3 -I -c "import json;json.dump(json.load(open('$P/$N.json'))['default'],open('$S/mend/$N-flat.json','w'))"; python3 -I $S/quiet2.py
date -u +"%T $N offline with $R"; ARENA_THINK=1 ARENA_MAPS=arena-21 $V/data/releases/$R/arena --pairs 1 --threads 1 --a $S/mend/$N-flat.json > $G 2>&1 & A=$!; (sleep 540; kill $A 2>/dev/null) & W=$!; wait $A; X=$?; kill $W 2>/dev/null
date -u +"%T exit $X"; sed 's/[0-9][0-9.]*/N/g' $G | sort | uniq -c | sort -rn | head -8 | cut -c1-220; grep -o "ended [0-9]* ms after its time" $G | awk '{print $2}' | sort -n | tail -1; tail -12 $G | cut -c1-260

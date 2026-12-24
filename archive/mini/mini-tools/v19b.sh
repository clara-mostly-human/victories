#!/bin/sh
# spy-master v19: open map network 80 with its lesson settings, on v18's own release. After v14 is live two offline games on the open map; at 50 clean games of v18 it goes live if those games were fine. Way back: spy-master.v18-mix.json, same release
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; P=$V/fleet/playbooks; R=r87-48068d8; N=spy-master.v19; G=$S/mend/$N-game.log
while pgrep -f "scratchpad/v14c.sh" >/dev/null; do sleep 10; done; sleep 60
python3 -I -c "import json;json.dump(json.load(open('$P/$N.json'))['default'],open('$S/mend/$N-flat.json','w'))"; python3 -I $S/quiet2.py
date -u +"%T $N offline"; ARENA_THINK=1 ARENA_MAPS=arena-21 $V/data/releases/$R/arena --pairs 1 --threads 1 --a $S/mend/$N-flat.json > $G 2>&1 & A=$!; (sleep 540; kill $A 2>/dev/null) & W=$!; wait $A; X=$?; kill $W 2>/dev/null
date -u +"%T exit $X"; sed 's/[0-9][0-9.]*/N/g' $G | sort | uniq -c | sort -rn | head -8 | cut -c1-220; tail -12 $G | cut -c1-260

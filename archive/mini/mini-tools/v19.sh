#!/bin/sh
# open map network 80: after v14 is live, two offline games on the open map with each scout's own release and new playbook, one scout after the other
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; P=$V/fleet/playbooks
while pgrep -f "scratchpad/v14c.sh" >/dev/null; do sleep 10; done; sleep 60
play() { python3 -I -c "import json,sys;json.dump(json.load(open('$P/$1.json'))['default'],open('$S/mend/$1-flat.json','w'))"; python3 -I $S/quiet2.py
  date -u +"%T $1 offline"; ARENA_THINK=1 ARENA_MAPS=arena-21 $V/data/releases/$2/arena --pairs 1 --threads 1 --a $S/mend/$1-flat.json > $S/mend/$1-game.log 2>&1 & A=$!; (sleep 540; kill $A 2>/dev/null) & W=$!; wait $A; echo "exit $?"; kill $W 2>/dev/null
  sed 's/[0-9][0-9.]*/N/g' $S/mend/$1-game.log | sort | uniq -c | sort -rn | head -8 | cut -c1-220; tail -12 $S/mend/$1-game.log | cut -c1-260; }
play spy-master.v19 r87-48068d8; play shock-trooper.v24 r88-a137763; date -u +"%T checks done"

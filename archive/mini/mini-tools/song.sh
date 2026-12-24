#!/bin/sh
# song.sh TASK_OUTPUT: everything for one songbird report
cd /private/tmp/claude-501/s/780094771699/scratchpad
o=$(grep NEW_SONGBIRD "$1"); echo "$o"; python3 -I songsum.py "$o"; echo; python3 -I scoutlines.py | grep -E "v12 clean|spy-master v1[67]:|shock-trooper v2[0123]|quarter-master v1[35]:|spy-master v18:|spy-master v19:"
for m in $(echo "$o" | sed 's/v9_matches.*//' | grep -oE 'g[0-9]+_[0-9a-f]+'); do curl -sf -A "replay-collector/1.0" https://victrisarena.com/replays/$m.jsonl.gz | gunzip > zonecount-replays/$m.jsonl && zonecount/target/release/zonecount zonecount-replays/$m.jsonl | python3 -I -c "
import json,sys
for l in sys.stdin:
    x=json.loads(l); print('exact, ticks',x['ticks'],'winner',x['winner'])
    for b,s in zip(x['bots'],x['s']): print(' ',b,'taken',s['taken'],'zone',s['zone'],'healed',s['healed'],'pads h/p',s['hpads'],s['power'],'hp left',s['hp'],'longest stay',s['longest_stay'])"; done
date -u +%T

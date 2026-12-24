#!/bin/sh
# all about the songbird games in a watcher's output, and new bundles
S=/private/tmp/claude-501/s/780094771699/scratchpad; date -u +%T
sh $S/song.sh $1 | grep -v "clean: games 27\|^\[\|^columns\|spy-master v13:\|r v13 clean\|shock-trooper v18:\|v14\|spy-master v15:\|v16:\|v20:\|v21:\|master v12 clean: games 104"; python3 -I $S/frostone.py $1; python3 -I $S/gunone.py $1
sh $S/l100.sh | grep "^g\|out/\|    "; sh $S/p90.sh | grep "^g\|out/\|    "
for m in $(grep -o 'g[0-9]*_[0-9a-f]*' $1 | sort -u); do $S/zonecount/target/release/padtrace $S/zonecount-replays/$m.jsonl | python3 -I -c "
import json,sys
d=json.loads(sys.stdin.read()); print('  power pads',[(t,d['bots'][w]) for t,w,p in d['took']])"; done
for m in $(grep -o 'g[0-9]*_[0-9a-f]*' $1 | sort -u); do curl -s https://victrisarena.com/api/matches/$m | python3 -I -c "
import json,sys
d=json.load(sys.stdin); d=d.get('match',d); print('  versions on the ladder',[(b['name'],b['version'],b.get('rating_before')) for b in d['bots']])"; done

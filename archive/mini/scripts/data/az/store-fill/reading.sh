#!/bin/sh
cd /Volumes/Projects/victris; D=data/az/store-fill
date -u +%H:%M:%SZ; tail -3 $D/fill.log
MAP=$(tail -50 $D/fill.log | grep -oE "start [a-z]+5g?" | tail -1 | cut -d' ' -f2)
echo "map $MAP"; python3 /Volumes/Projects/victris-grow3/field-marshal/tools/grow3/fill_read.py $D/$MAP.*.jsonl 2>&1
echo "games in list $(wc -l < $D/${MAP%%5*}.txt)"
echo "store on disk: $(du -ch $D/songbird5.store* 2>/dev/null | tail -1)"
P=$(cat $D/grow3.pid); kill -0 $P 2>/dev/null && echo "grow3 $P footprint $(top -l 1 -pid $P -stats mem | tail -1)" || echo "grow3 not running"
sysctl vm.swapusage
grep -h "^{\"held" $D/$MAP.*.err
tail -2 $D/$MAP.*.err | grep -v '^$' | tail -3
echo "positions with other_worth > 0 or held_other > 0:"
python3 - $D/$MAP.*.jsonl <<'PY'
import json,sys
for f in sys.argv[1:]:
    for l in open(f):
        try: d=json.loads(l)
        except: continue
        s=[r['store'] for r in d.get('rows',[]) if isinstance(r,dict) and 'store' in r]
        if s and (s[0].get("other_worth",0)>0 or s[0].get("held_other",0)>0): print(json.dumps({k:d.get(k) for k in ('g','t','x','hp','dist')}), json.dumps(s[0]))
PY

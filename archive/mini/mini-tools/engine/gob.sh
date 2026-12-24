#!/bin/sh
# values and alone first; then the line-ups, as long as no live bot has a slow move or loses a turn
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd $S/engine; export NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p140-mix MODELS=$S/engine/models; R=/Volumes/Projects/victris-engine
slow() { python3 -I - $1 <<'PY'
import json,glob,sys
n=0;w=[]
for f in glob.glob('/Volumes/Projects/victris/logs/*/*-2026-12-23.jsonl'):
    for l in open(f):
        if '"t":"tick"' in l:
            d=json.loads(l)
            if d['ts']>int(sys.argv[1])*1000 and d['us']>800000: n+=1; w.append((d['bot'],d['tick'],d['us']//1000))
        elif '"t":"match"' in l:
            d=json.loads(l); 
print('slow moves since',n,w[:6]); sys.exit(n>2)
PY
}
part() { t=$(date +%s); echo "== $* from $(date -u +%T)"; echo "$(date +%s) $* background" >> parts.log; taskpolicy -b sh engine-check.sh $R "$@"; r=$?; echo "$(date +%s) end" >> parts.log; memory_pressure | tail -1; [ $r = 0 ] || { echo "part failed: $r"; exit 1; }; slow $t || { echo "live bots slow, stopped"; exit 1; }; }
part $@

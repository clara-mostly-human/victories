#!/bin/zsh
# qs.sh RUN...: a line for each run of the GPU's solver
cd /Users/me/Projects/victris/race
for k in $@; do grep -h '"mill"' runs/$k.err 2>/dev/null | python3 -c "
import json,sys
n=sum(1 for l in open('runs/$k.jsonl'))
for l in sys.stdin:
    m=json.loads(l)['mill']; w=m['wall']-m.get('start_ms',0)/1e3; print('$k', n, 'positions', round(w,1), 's', round(n*60/w),'a minute, gpu', round(100*m['gpu_busy']*m['wall']/w), '%', round(m['gpu_busy']*m['wall'],1), 's, feeders', round(m['threads_busy']*m['wall'],1), 's, trips', m['trips'])"; done

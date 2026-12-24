#!/bin/zsh
cd /Volumes/Projects/victris
since=$(( $(date +%s) * 1000 - 30000 ))
log=logs/shock-trooper/shock-trooper-$(date -u +%F).jsonl
for i in $(seq 1 180); do
  python3 - "$log" "$since" <<'P' && break
import json,sys
for l in open(sys.argv[1]):
    try: d=json.loads(l)
    except: continue
    if d.get('t')=='gateway_detach' and d.get('ts',0)>=int(sys.argv[2]): sys.exit(0)
sys.exit(1)
P
  sleep 5
done
echo "detached $(date -u +%H:%M:%SZ)"
data/bin/fleet resume shock-trooper
echo "resumed $(date -u +%H:%M:%SZ)"

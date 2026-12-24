#!/bin/sh
# waits for the end of foot-soldier's running match $1 (footer in its recording), then $2 seconds, then resumes the bot. Resumes in any case after 30 minutes
cd /Volumes/Projects/victris; F=$(ls data/fights/*/$1-foot-soldier.jsonl.gz | head -1); n=0
while [ $n -lt 180 ]; do
  gunzip -c "$F" 2>/dev/null | tail -1 | grep -q '"t":"footer"' && break; n=$((n+1)); sleep 10
done
date -u +"%T match over (waited $((n*10)) s)"; [ $n -lt 180 ] && sleep $2
data/bin/fleet resume foot-soldier; date -u +"%T resumed"; sleep 25
curl -s https://victrisarena.com/api/bots/foot-soldier | python3 -I -c "
import json,sys; d=json.load(sys.stdin); d=d.get('bot',d); print({k:d.get(k) for k in('name','online','online_version')})"

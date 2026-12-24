#!/bin/sh
# hold.sh RELEASE: spy-master out of matches, three offline games of the new build beside shock-trooper; spy-master stays out until I say what it plays
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; L=$V/logs/spy-master/spy-master-2026-12-22.jsonl
cd $V && data/bin/fleet stop spy-master --reason "short offline check of its next build (v12), about 10 minutes"
until tail -c 400000 $L | grep -E '"t":"(match|hello|tick)"' | tail -1 | grep -q '"t":"match"'; do sleep 1; done
date -u +"%T spy-master idle"
p=$(pgrep -f "gaps10.py q38.json"); while [ -n "$p" ] && pgrep -P $p >/dev/null; do sleep 0.5; done; [ -n "$p" ] && kill -STOP $p
rm -f $S/short12/logs/*; sh $S/short12/run.sh $1 3 7
[ -n "$p" ] && kill -CONT $p; date -u +"%T games done"

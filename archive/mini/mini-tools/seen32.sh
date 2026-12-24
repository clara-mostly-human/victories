#!/bin/sh
# waits until the ladder shows foot-soldier v32, then until it has played 4 games, then compares the lines
S=/private/tmp/claude-501/s/780094771699/scratchpad
while :; do v=$(curl -s https://victrisarena.com/api/bots/foot-soldier | python3 -I -c "
import json,sys;d=json.load(sys.stdin);d=d.get('bot',d);print(d['online'],d['online_version'])" 2>/dev/null); [ "$v" = "True v32" ] && break; sleep 10; done; date -u +"%T foot-soldier v32 online"
q() { python3 -I -c "import sqlite3;print(sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True).execute(\"select count(*) from matches where bot='foot-soldier' and version='v32' and result is not null\").fetchone()[0])"; }
while [ "$(q)" -lt $1 ]; do sleep 10; done; date -u +"%T it has played $1"

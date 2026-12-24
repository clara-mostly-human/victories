#!/bin/bash
# netin.sh nNNNN BLOB: a fetched network goes into in/ of the training, whole at once, if it is whole JSON
cd /Users/me/Projects/victris/scratch/gsp1/gsp; f=/Users/me/.claude/projects/-Users-me-Projects-victris/cab1b27d-3c4b-4e07-bba3-bf3d1d228afc/tool-results/mcp-hearthbot-blob-$2.json
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print("whole,", len(d), "entries")' "$f" && cp "$f" in/pillars-21-$1.json.part && mv in/pillars-21-$1.json.part in/pillars-21-$1.json
for i in $(seq 20); do [ -e in/pillars-21-$1.json ] || break; sleep 1; done; ls root/pillars-21/nets; tail -1 run/log
